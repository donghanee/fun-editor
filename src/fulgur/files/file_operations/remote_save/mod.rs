// Modified for Fun Editor. Original Fulgur license and notices apply.
use super::{
    DiskChangePolicy,
    remote_ssh_task::{SshTaskContext, SshWork, spawn_ssh_task},
    remote_types::{RemoteSaveRequest, RemoteSaveTaskParams, SSH_SAVE_TIMEOUT_LABEL},
};
use crate::fulgur::{
    Fulgur,
    editor_tab::TabLocation,
    sync::ssh::{
        self,
        sftp::{RemoteBaseline, RemoteWriteOutcome},
    },
    ui::notifications::progress::CancelCallback,
};
use parking_lot::Mutex;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

mod result;

#[cfg(test)]
mod tests;

#[cfg(all(test, feature = "gpui-test-support"))]
mod conflict_tests;

/// Queued saves follow the previous write. Explicit confirmation is bound
/// to the bytes that triggered that particular conflict dialog.
fn expected_digest(policy: DiskChangePolicy, baseline: &RemoteBaseline) -> Option<[u8; 32]> {
    match policy {
        DiskChangePolicy::Prompt => baseline.get()?.digest,
        DiskChangePolicy::ReplaceRemote(digest) => Some(digest),
        DiskChangePolicy::Overwrite => None,
    }
}

impl Fulgur {
    /// Save a remote tab by resolving credentials then spawning an SSH/SFTP worker.
    ///
    /// ### Arguments
    /// - `window`: The window used to spawn dialog and monitoring tasks
    /// - `cx`: The application context
    /// - `request`: The tab, remote location, content snapshot and optional continuation
    pub(crate) fn save_remote_file(
        &mut self,
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::Context<Self>,
        request: RemoteSaveRequest,
    ) {
        let RemoteSaveRequest {
            tab_id,
            spec,
            contents,
            bytes,
            disk_change_policy,
            on_saved,
        } = request;
        if spec.profile_read_only
            || self
                .editor_tab(tab_id, cx)
                .is_none_or(crate::fulgur::editor_tab::EditorTab::blocks_user_edits)
        {
            return;
        }
        let baseline = self
            .tab_entity_of(tab_id, cx)
            .and_then(|tab| Some(tab.read(cx).as_editor()?.remote_baseline.clone()))
            .unwrap_or_default();
        if expected_digest(disk_change_policy, &baseline).is_none() {
            use gpui_kit::component::{WindowExt, notification::NotificationType};
            window.push_notification(
                (
                    NotificationType::Warning,
                    gpui_kit::SharedString::from(crate::fulgur::i18n::text(
                        "Unknown remote version. Reload or use Save As.",
                    )),
                ),
                cx,
            );
            return;
        }
        let remote_save_queue = Arc::clone(&Fulgur::shared_state(cx).remote_save_queue);
        let saved_content = Arc::new(contents);
        let saved_bytes = Arc::new(bytes);

        self.with_resolved_remote_user(window, cx, spec, move |fulgur, spec, window, cx| {
            if let Some(tab_entity) = fulgur.tab_entity_of(tab_id, cx) {
                tab_entity.update(cx, |tab, _| {
                    if let Some(editor_tab) = tab.as_editor_mut()
                        && let TabLocation::Remote(remote_spec) = &mut editor_tab.location
                        && remote_spec.user != spec.user
                    {
                        remote_spec.user.clone_from(&spec.user);
                    }
                });
            }
            let request_id = fulgur.next_remote_request_id;
            fulgur.next_remote_request_id = fulgur.next_remote_request_id.wrapping_add(1);
            fulgur
                .latest_remote_save_request_by_tab
                .insert(tab_id, request_id);
            let remote_save_permit = remote_save_queue.enqueue(&spec);
            Self::spawn_ssh_save_task(
                window,
                cx,
                RemoteSaveTaskParams {
                    tab_id,
                    request_id,
                    spec,
                    saved_content: Arc::clone(&saved_content),
                    saved_bytes: Arc::clone(&saved_bytes),
                    disk_change_policy,
                    baseline: baseline.clone(),
                    remote_save_permit,
                    on_saved: on_saved.clone(),
                },
            );
        });
    }

    /// Spawn a blocking SSH/SFTP save worker with host-key UI monitoring.
    ///
    /// ### Arguments
    /// - `window`: The window context used to spawn the async monitor task
    /// - `cx`: The application context
    /// - `params`: All data required to run the remote save operation
    fn spawn_ssh_save_task(
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::Context<Self>,
        params: RemoteSaveTaskParams,
    ) {
        let RemoteSaveTaskParams {
            tab_id,
            request_id,
            spec,
            saved_content,
            saved_bytes,
            disk_change_policy,
            baseline,
            remote_save_permit,
            on_saved,
        } = params;
        let pending_save_result: Arc<Mutex<Option<Result<RemoteWriteOutcome, String>>>> =
            Arc::new(Mutex::new(None));
        let pending_save_for_publish = Arc::clone(&pending_save_result);
        let content_for_thread = Arc::clone(&saved_bytes);

        let entity_weak = cx.entity().downgrade();
        let cancel_callback: Option<CancelCallback> = Some(Box::new(move |_window, cx| {
            if let Some(entity) = entity_weak.upgrade() {
                entity.update(cx, |fulgur, _cx| {
                    if fulgur
                        .latest_remote_save_request_by_tab
                        .get(&tab_id)
                        .copied()
                        == Some(request_id)
                    {
                        fulgur.latest_remote_save_request_by_tab.remove(&tab_id);
                    }
                });
            }
        }));
        spawn_ssh_task(
            window,
            cx,
            SshTaskContext {
                spec,
                progress_prefix: "Saving to ",
                operation: "save",
                timeout_label: SSH_SAVE_TIMEOUT_LABEL,
                cancel_callback,
            },
            SshWork::Pooled(Arc::new(move |session, spec, cancelled| {
                remote_save_permit.wait();
                // A save queued behind a slow one may have been cancelled while it waited.
                if cancelled.load(Ordering::Acquire) {
                    return Err(ssh::error::SshError::Cancelled);
                }
                let Some(expected) = expected_digest(disk_change_policy, &baseline) else {
                    return Ok(RemoteWriteOutcome::Refused(
                        ssh::sftp::RemoteConflict::UnknownBaseline,
                    ));
                };
                let data = content_for_thread.as_slice();
                match ssh::sftp::write_remote_file(session, &spec.path, data, &expected, cancelled)
                {
                    Ok(()) => {
                        let mut version =
                            ssh::sftp::RemoteFileVersion::after_write(None, data.len() as u64);
                        version.digest = Some(ssh::sftp::content_version(data));
                        baseline.set(Some(version));
                        Ok(RemoteWriteOutcome::Written(version))
                    }
                    Err(ssh::error::SshError::VersionConflict(actual)) => {
                        Ok(RemoteWriteOutcome::Refused(
                            ssh::sftp::RemoteConflict::Changed(Some(actual)),
                        ))
                    }
                    Err(error) => Err(error),
                }
            })),
            move |save_finished, outcome| {
                Self::publish_remote_save_outcome(save_finished, &pending_save_for_publish, outcome)
            },
            move |_save_finished| pending_save_result.lock().take(),
            move |fulgur, result, window, cx| {
                let saved = fulgur.handle_remote_save_result(
                    tab_id,
                    request_id,
                    &saved_content,
                    result,
                    window,
                    cx,
                );
                if saved && let Some(on_saved) = &on_saved {
                    on_saved(fulgur, window, cx);
                }
            },
        );
    }

    /// Publish a remote-save outcome exactly once for a single save operation.
    ///
    /// ### Arguments
    /// - `save_finished`: Per-operation completion flag shared by worker and monitor
    /// - `pending_save`: Shared slot consumed by the monitor task
    /// - `outcome`: Save result to publish
    ///
    /// ### Returns
    /// - `true`: The outcome was accepted and stored
    /// - `false`: Another outcome already won the race and this one was ignored
    pub(super) fn publish_remote_save_outcome<Outcome>(
        save_finished: &AtomicBool,
        pending_save: &Mutex<Option<Result<Outcome, String>>>,
        outcome: Result<Outcome, String>,
    ) -> bool {
        if save_finished.swap(true, Ordering::AcqRel) {
            false
        } else {
            *pending_save.lock() = Some(outcome);
            true
        }
    }
}
