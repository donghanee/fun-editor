use super::remote_ssh_task::{SshTaskContext, SshWork, spawn_ssh_task};
use crate::fulgur::{
    Fulgur,
    i18n::tr,
    sync::ssh::{
        error::SshError,
        sftp::{
            RemoteDirectoryEntry, delete_remote_folder, list_remote_directory,
            list_remote_parent_directory,
        },
        shell::ShellConnection,
        url::RemoteSpec,
    },
};
use gpui_kit::{Context, Window};
use parking_lot::Mutex;
use std::sync::{Arc, atomic::Ordering};

#[derive(Clone, Copy)]
enum WorkspaceOperation {
    GitRead,
    GitWrite,
    List,
    Shell,
    Delete,
}

impl Fulgur {
    /// Shells share the profile authentication flow, but own a separate SSH transport.
    pub(in crate::fulgur) fn connect_shell(
        &mut self,
        spec: RemoteSpec,
        on_complete: impl Fn(
            &mut Self,
            Result<(ShellConnection, String), String>,
            &mut Window,
            &mut Context<Self>,
        ) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shell = self.settings.shell_settings;
        let keepalive_secs = if shell.keepalive_enabled {
            shell.keepalive_interval_secs
        } else {
            0
        };
        self.workspace_remote_task(
            spec,
            WorkspaceOperation::Shell,
            SshWork::Dedicated(Arc::new(move |transport, user| {
                Ok((
                    ShellConnection::start(transport, keepalive_secs)?,
                    user.to_owned(),
                ))
            })),
            on_complete,
            window,
            cx,
        );
    }

    pub(in crate::fulgur) fn run_remote_git(
        &mut self,
        spec: RemoteSpec,
        request: crate::fulgur::git::Request,
        on_complete: impl Fn(
            &mut Self,
            Result<crate::fulgur::git::Response, String>,
            &mut Window,
            &mut Context<Self>,
        ) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::fulgur::git::Response;
        let operation = if request.is_write() {
            WorkspaceOperation::GitWrite
        } else {
            WorkspaceOperation::GitRead
        };
        self.workspace_remote_task(
            spec,
            operation,
            SshWork::Pooled(Arc::new(move |session, spec, cancel| {
                let mut result = request
                    .remote(session, &spec.path, spec.profile_read_only, cancel)
                    .map_err(|e| SshError::IoError(format!("{e:#}")))?;
                if let Response::Status(s) = &mut result {
                    s.remote_user.clone_from(&spec.user);
                }
                Ok(result)
            })),
            on_complete,
            window,
            cx,
        );
    }

    pub(in crate::fulgur) fn list_workspace_remote(
        &mut self,
        spec: RemoteSpec,
        on_complete: impl Fn(&mut Self, Result<Vec<RemoteDirectoryEntry>, String>, &mut Context<Self>)
        + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.workspace_remote_task(
            spec,
            WorkspaceOperation::List,
            SshWork::Pooled(Arc::new(|session, spec, _| {
                list_remote_directory(session, &spec.path)
            })),
            move |this, result, _, cx| on_complete(this, result, cx),
            window,
            cx,
        );
    }

    pub(in crate::fulgur) fn list_workspace_remote_parent(
        &mut self,
        spec: RemoteSpec,
        on_complete: impl Fn(
            &mut Self,
            Result<(String, Vec<RemoteDirectoryEntry>), String>,
            &mut Window,
            &mut Context<Self>,
        ) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.workspace_remote_task(
            spec,
            WorkspaceOperation::List,
            SshWork::Pooled(Arc::new(|session, spec, _| {
                list_remote_parent_directory(session, &spec.path)
            })),
            on_complete,
            window,
            cx,
        );
    }

    pub(in crate::fulgur) fn delete_workspace_remote(
        &mut self,
        spec: RemoteSpec,
        root: String,
        on_complete: impl Fn(&mut Self, Result<(), String>, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.workspace_remote_task(
            spec,
            WorkspaceOperation::Delete,
            SshWork::Pooled(Arc::new(move |session, spec, cancelled| {
                delete_remote_folder(session, &root, spec, cancelled)
            })),
            on_complete,
            window,
            cx,
        );
    }

    fn workspace_remote_task<T: Send + 'static>(
        &mut self,
        spec: RemoteSpec,
        action: WorkspaceOperation,
        work: SshWork<T>,
        on_complete: impl Fn(&mut Self, Result<T, String>, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let callback = std::rc::Rc::new(on_complete);
        let cancel_user = callback.clone();
        self.resolve_remote_user_with_cancel(
            window,
            cx,
            spec,
            move |this, window, cx| {
                cancel_user(
                    this,
                    Err(tr("Cancelled", "취소되었습니다").into()),
                    window,
                    cx,
                );
            },
            move |_, spec, window, cx| {
                let result = Arc::new(Mutex::new(None));
                let output = Arc::clone(&result);
                let callback = callback.clone();
                let cancel = callback.clone();
                let owner = cx.weak_entity();
                let cancelled = std::rc::Rc::new(std::cell::Cell::new(false));
                let cancel_clicked = cancelled.clone();
                let (operation, progress_prefix, timeout_label) = match action {
                    WorkspaceOperation::GitRead => (
                        "git-read",
                        tr("Reading Git on ", "Git 조회 중 · "),
                        tr("Git timed out", "Git 응답 시간이 초과되었습니다"),
                    ),
                    WorkspaceOperation::GitWrite => (
                        "git-write",
                        tr("Running Git on ", "Git 실행 중 · "),
                        tr("Git timed out", "Git 응답 시간이 초과되었습니다"),
                    ),
                    WorkspaceOperation::Shell => (
                        "shell",
                        tr("Opening shell on ", "셸 연결 중 · "),
                        tr(
                            "SSH shell connection timed out",
                            "SSH 셸 연결 시간이 초과되었습니다",
                        ),
                    ),
                    WorkspaceOperation::List => (
                        "list",
                        tr("Connecting to ", "연결 중 · "),
                        tr(
                            "SSH listing timed out",
                            "SSH 폴더 목록 응답 시간이 초과되었습니다",
                        ),
                    ),
                    WorkspaceOperation::Delete => (
                        "delete",
                        tr("Deleting folder on ", "폴더 삭제 중 · "),
                        tr("SSH folder deletion timed out", "SSH 폴더 삭제 시간 초과"),
                    ),
                };
                spawn_ssh_task(
                    window,
                    cx,
                    SshTaskContext {
                        spec,
                        progress_prefix,
                        operation,
                        timeout_label,
                        cancel_callback: (!matches!(action, WorkspaceOperation::GitWrite)).then(
                            || {
                                Box::new(move |window: &mut Window, cx: &mut gpui_kit::App| {
                                    cancel_clicked.set(true);
                                    let _ = owner.update(cx, |this, cx| {
                                        cancel(
                                            this,
                                            Err(tr("Cancelled", "취소되었습니다").into()),
                                            window,
                                            cx,
                                        );
                                    });
                                })
                                    as crate::fulgur::ui::notifications::progress::CancelCallback
                            },
                        ),
                    },
                    work.clone(),
                    move |done, value| {
                        if done.swap(true, Ordering::AcqRel) {
                            false
                        } else {
                            *output.lock() = Some(value);
                            true
                        }
                    },
                    move |_| result.lock().take(),
                    move |this, result, window, cx| {
                        if !cancelled.get() {
                            callback(this, result, window, cx);
                        }
                    },
                );
            },
        );
    }
}
