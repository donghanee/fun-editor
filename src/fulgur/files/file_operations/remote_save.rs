// Modified for Funiz Editor. Original Fulgur license and notices apply.
use super::{
    remote_ssh_task::{SshTaskContext, SshWork, spawn_ssh_task},
    remote_types::{RemoteSaveRequest, RemoteSaveTaskParams, SSH_SAVE_TIMEOUT_LABEL},
};
use crate::fulgur::ui::tabs::tab::TabId;
use crate::fulgur::{
    Fulgur, editor_tab::TabLocation, sync::ssh, ui::notifications::progress::CancelCallback,
};
use gpui_kit::component::{WindowExt, notification::NotificationType};
use parking_lot::Mutex;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

enum SaveOutcome {
    Saved([u8; 32]),
    Conflict([u8; 32]),
}
type SaveResult = Result<SaveOutcome, String>;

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
        self.save_remote_with_version(window, cx, request, None);
    }

    fn save_remote_with_version(
        &mut self,
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::Context<Self>,
        request: RemoteSaveRequest,
        confirmed: Option<[u8; 32]>,
    ) {
        let RemoteSaveRequest {
            tab_id,
            spec,
            contents,
            bytes,
            on_saved,
        } = request;
        if spec.profile_read_only
            || self
                .editor_tab(tab_id, cx)
                .is_some_and(crate::fulgur::ui::tabs::editor_tab::EditorTab::blocks_user_edits)
        {
            return;
        }
        let Some(expected) = confirmed.or_else(|| {
            self.editor_tab(tab_id, cx)
                .and_then(|tab| tab.remote_version)
        }) else {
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
        };
        if self.latest_remote_save_request_by_tab.contains_key(&tab_id) {
            window.push_notification(
                (
                    NotificationType::Info,
                    gpui_kit::SharedString::from(crate::fulgur::i18n::text(
                        "A save is already in progress.",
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
                    expected,
                    tab_id,
                    request_id,
                    spec,
                    saved_content: Arc::clone(&saved_content),
                    saved_bytes: Arc::clone(&saved_bytes),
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
            expected,
            tab_id,
            request_id,
            spec,
            saved_content,
            saved_bytes,
            remote_save_permit,
            on_saved,
        } = params;
        let pending_save_result: Arc<Mutex<Option<SaveResult>>> = Arc::new(Mutex::new(None));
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
                match ssh::sftp::write_remote_file(
                    session,
                    &spec.path,
                    &content_for_thread,
                    &expected,
                    cancelled,
                ) {
                    Ok(()) => Ok(SaveOutcome::Saved(ssh::sftp::content_version(
                        &content_for_thread,
                    ))),
                    Err(ssh::error::SshError::VersionConflict(actual)) => {
                        Ok(SaveOutcome::Conflict(actual))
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
                    saved_content.as_str(),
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

    fn show_remote_conflict(
        &self,
        tab_id: TabId,
        actual: [u8; 32],
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        use crate::fulgur::i18n::tr;
        use gpui_kit::component::{button::Button, v_flex};
        use gpui_kit::{ParentElement, Styled};
        let Some(editor) = self.editor_tab(tab_id, cx) else {
            return;
        };
        let TabLocation::Remote(source) = &editor.location else {
            return;
        };
        let source_url = ssh::url::format_remote_url(source);
        let profile = source.profile_id.clone();
        let revision = editor.content_revision(cx);
        let view = cx.entity();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let mut choices = v_flex().gap_1();
            for (id, label) in [
                ("copy", tr("Save local copy…", "로컬 복사본 저장…")),
                (
                    "reload",
                    tr("Discard edits and reload", "편집 내용 버리고 다시 열기"),
                ),
                (
                    "overwrite",
                    tr("Overwrite server version", "서버 버전 덮어쓰기"),
                ),
            ] {
                let view = view.clone();
                let source_url = source_url.clone();
                let profile = profile.clone();
                choices = choices.child(Button::new(id).label(label).on_click(move |_, w, cx| {
                    w.close_dialog(cx);
                    view.update(cx, |this, cx| {
                        let Some(tab) = this.editor_tab(tab_id, cx) else {
                            return;
                        };
                        let TabLocation::Remote(spec) = &tab.location else {
                            return;
                        };
                        if ssh::url::format_remote_url(spec) != source_url
                            || spec.profile_id != profile
                            || tab.content_revision(cx) != revision
                        {
                            return;
                        }
                        let spec = spec.clone();
                        match id {
                            "reload" => {
                                this.open_remote_file_with_target(
                                    w,
                                    cx,
                                    spec,
                                    Some(tab_id),
                                    false,
                                    crate::fulgur::explorer::OpenRequest::default(),
                                );
                            }
                            "copy" => {
                                if let Some(index) = this.tab_index_of(tab_id, cx) {
                                    this.set_active_tab(index, w, cx);
                                    this.save_file_as(w, cx);
                                }
                            }
                            _ => {
                                let contents = tab.content.read(cx).text().to_string();
                                let super::EncodedContents::Encoded(bytes) =
                                    super::encode_for_save(&contents, &tab.encoding)
                                else {
                                    return;
                                };
                                this.save_remote_with_version(
                                    w,
                                    cx,
                                    RemoteSaveRequest {
                                        tab_id,
                                        spec,
                                        contents,
                                        bytes,
                                        on_saved: None,
                                    },
                                    Some(actual),
                                );
                            }
                        }
                    });
                }));
            }
            dialog
                .title(tr("Server file changed", "서버 파일이 변경되었습니다"))
                .child(choices)
        });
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
    pub(super) fn publish_remote_save_outcome<T>(
        save_finished: &AtomicBool,
        pending_save: &Mutex<Option<Result<T, String>>>,
        outcome: Result<T, String>,
    ) -> bool {
        if save_finished.swap(true, Ordering::AcqRel) {
            false
        } else {
            *pending_save.lock() = Some(outcome);
            true
        }
    }

    /// Apply a completed remote-save result on the UI thread.
    ///
    /// ### Arguments
    /// - `tab_id`: Stable editor-tab id associated with the save request
    /// - `request_id`: Monotonic save request token used to ignore stale completions
    /// - `saved_content`: Snapshot that was successfully sent to the remote host
    /// - `result`: Save outcome from the worker task
    /// - `window`: The window used to report a failure
    /// - `cx`: The application context
    ///
    /// ### Returns
    /// - `bool`: `true` when the save succeeded and the tab's baseline was updated
    fn handle_remote_save_result(
        &mut self,
        tab_id: TabId,
        request_id: u64,
        saved_content: &str,
        result: SaveResult,
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::Context<Self>,
    ) -> bool {
        if self.latest_remote_save_request_by_tab.get(&tab_id).copied() != Some(request_id) {
            return false;
        }
        self.latest_remote_save_request_by_tab.remove(&tab_id);

        match result {
            Ok(SaveOutcome::Conflict(actual)) => {
                self.show_remote_conflict(tab_id, actual, window, cx);
                false
            }
            Ok(SaveOutcome::Saved(version)) => {
                let updated = self
                    .update_editor_tab(tab_id, cx, |editor_tab, cx| {
                        // Keep async save semantics correct: if content changed after dispatch,
                        // this remains dirty because baseline is set to the persisted snapshot.
                        editor_tab.remote_version = Some(version);
                        editor_tab.set_original_content_from_str(saved_content);
                        editor_tab.modified = false;
                        editor_tab.modified = editor_tab.content_differs_from_original(cx);
                        editor_tab.record_file_metadata(
                            saved_content.len(),
                            Some(std::time::SystemTime::now()),
                        );
                        cx.notify();
                    })
                    .is_some();
                if updated {
                    self.invalidate_git_status();
                    self.inflight_remote_restore.remove(&tab_id);
                    cx.notify();
                    crate::fulgur::state::schedule_session_autosave(cx);
                }
                updated
            }
            Err(msg) => {
                window.push_notification(
                    (
                        NotificationType::Error,
                        gpui_kit::SharedString::from(format!("Failed to save: {msg}")),
                    ),
                    cx,
                );
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Fulgur;
    use parking_lot::Mutex;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn test_publish_remote_save_outcome_ignores_timeout_after_success() {
        let save_finished = AtomicBool::new(false);
        let pending_save = Mutex::new(None);

        let published_success =
            Fulgur::publish_remote_save_outcome(&save_finished, &pending_save, Ok([0; 32]));
        let published_timeout = Fulgur::publish_remote_save_outcome(
            &save_finished,
            &pending_save,
            Err("SSH save timed out (60 s)".to_string()),
        );

        assert!(published_success, "first save outcome should win");
        assert!(!published_timeout, "timeout must be ignored after success");
        let result = pending_save.lock();
        assert!(result.is_some(), "one save outcome should be queued");
        assert!(result.as_ref().is_some_and(Result::is_ok));
    }

    #[test]
    fn test_publish_remote_save_outcome_ignores_success_after_timeout() {
        let save_finished = AtomicBool::new(false);
        let pending_save = Mutex::new(None);

        let published_timeout = Fulgur::publish_remote_save_outcome(
            &save_finished,
            &pending_save,
            Err("SSH save timed out (60 s)".to_string()),
        );
        let published_success =
            Fulgur::publish_remote_save_outcome(&save_finished, &pending_save, Ok([0; 32]));

        assert!(published_timeout, "first save outcome should win");
        assert!(
            !published_success,
            "late success must be ignored after timeout"
        );
        let result = pending_save.lock();
        assert!(result.is_some(), "one save outcome should be queued");
        assert!(result.as_ref().is_some_and(Result::is_err));
    }
}
