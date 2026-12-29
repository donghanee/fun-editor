// Modified for Fun Editor. Original Fulgur license and notices apply.
use crate::fulgur::explorer::{OpenMode, OpenRequest};
use crate::fulgur::{Fulgur, sync::ssh::url::parse_remote_url};
use gpui_kit::component::{WindowExt, notification::NotificationType};
use gpui_kit::{Context, PathPromptOptions, SharedString, Window};
use std::path::{Path, PathBuf};

impl Fulgur {
    /// Open a file selected through the system file picker
    ///
    /// ### Arguments
    /// - `window`: The window to open the file in
    /// - `cx`: The application context
    pub fn open_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path_future = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |view, window| {
            let paths = path_future.await.ok()?.ok()??;
            let path = paths.first()?.clone();
            #[cfg(all(target_os = "macos", feature = "mac-app-store"))]
            crate::fulgur::utils::sandbox::remember(&path);

            window
                .update(|window, cx| {
                    view.update(cx, |this, cx| this.do_open_file(window, cx, path))
                        .ok()
                })
                .ok()?
        })
        .detach();
    }

    /// Open a file from a given path. First detects if the file is already open, and will focus on that tab if that's the case.
    ///
    /// ### Arguments
    /// - `window`: The window to open the file in
    /// - `cx`: The application context
    /// - `path`: The path to the file to open
    pub fn do_open_file(&mut self, window: &mut Window, cx: &mut Context<Self>, path: PathBuf) {
        self.open_local_file(window, cx, path, false);
    }

    /// Open a local file, focusing its tab when it is already open.
    ///
    /// An already open tab keeps its current mode: locking it could strand edits the
    /// user is making, so the user is told it stays editable instead.
    ///
    /// ### Arguments
    /// - `window`: The window to open the file in
    /// - `cx`: The application context
    /// - `path`: The path to the file to open
    /// - `read_only`: Whether the new tab must be read-only even if the session is not
    pub(crate) fn open_local_file(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        path: PathBuf,
        read_only: bool,
    ) {
        self.open_local_file_with_request(window, cx, path, read_only, OpenRequest::default());
    }

    pub(in crate::fulgur) fn open_local_file_with_request(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        path: PathBuf,
        read_only: bool,
        request: OpenRequest,
    ) {
        // Explorer has already resolved the path on its background executor.
        let path = if request.is_explorer() {
            path
        } else {
            self.explorer.supersede_file_open();
            #[cfg(all(target_os = "macos", feature = "mac-app-store"))]
            crate::fulgur::utils::sandbox::restore(&path);
            std::fs::canonicalize(&path).unwrap_or(path)
        };
        if self.redirect_open_to_existing_tab(&path, read_only, || request.finish(), window, cx) {
            return;
        }
        cx.spawn_in(window, async move |view, window| {
            Self::open_file_from_path(&view, window, &path, read_only, request).await
        })
        .detach();
    }

    /// Handle an open request for a local path that some tab already backs, so a
    /// path is never backed by two tabs.
    ///
    /// ### Arguments
    /// - `path`: The canonical path being opened
    /// - `read_only`: Whether the request asked for a read-only tab
    /// - `window`: The window the open was requested in
    /// - `cx`: The application context
    ///
    /// ### Returns
    /// - `true`: A tab already backs the path, and the request was handled
    /// - `false`: No tab backs the path, so the caller must open it
    pub(super) fn redirect_open_to_existing_tab(
        &mut self,
        path: &Path,
        read_only: bool,
        finish: impl FnOnce() -> Option<OpenMode>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(tab_index) = self.find_tab_by_path(path, cx) {
            log::debug!(
                "Tab already exists for {} at index {tab_index}, focusing existing tab",
                path.display()
            );
            if let Some(mode) = finish() {
                if mode.is_explorer() {
                    self.focus_open_editor(tab_index, mode, window, cx);
                } else {
                    self.keep_editor_tab(tab_index, window, cx);
                    self.focus_existing_local_tab_for_open(path, tab_index, window, cx);
                    self.record_opened_tab(tab_index, mode, cx);
                }
            }
            let stays_editable = read_only
                && self
                    .tabs
                    .get(tab_index)
                    .and_then(|tab| tab.read(cx).as_editor())
                    .is_some_and(|editor_tab| !editor_tab.read_only);
            if stays_editable {
                window.push_notification(
                    (
                        NotificationType::Info,
                        SharedString::from(crate::fulgur::i18n::text(
                            "This file is already open and stays editable",
                        )),
                    ),
                    cx,
                );
            }
            return true;
        }
        let window_manager = cx.global::<crate::fulgur::window_manager::WindowManager>();
        let Some(existing_window_id) =
            window_manager.find_window_with_file(path, self.window_id, cx)
        else {
            return false;
        };
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Unknown file");
        let message = crate::fulgur::i18n::format(
            format_args!("File '{file_name}' is already open in another window"),
            format_args!("‘{file_name}’ 파일은 다른 창에 열려 있습니다."),
        );
        window.push_notification((NotificationType::Info, SharedString::from(message)), cx);
        log::debug!(
            "File {} is already open in window {existing_window_id:?}",
            path.display()
        );
        true
    }

    /// Open a recent entry, dispatching to local or remote open logic.
    ///
    /// ### Arguments
    /// - `window`: The target window
    /// - `cx`: The application context
    /// - `path`: The recent entry payload
    pub fn do_open_recent_file(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        path: PathBuf,
    ) {
        let recent_value = path.to_string_lossy();
        if recent_value.starts_with("ssh://") || recent_value.starts_with("sftp://") {
            match parse_remote_url(recent_value.as_ref()) {
                Ok(spec) => {
                    self.explorer.supersede_file_open();
                    self.open_remote_file_in_new_tab(window, cx, spec, false, OpenRequest::Recent);
                }
                Err(error) => {
                    window.push_notification(
                        (
                            NotificationType::Error,
                            SharedString::from(format!(
                                "Failed to open remote recent file: {}",
                                error.user_message()
                            )),
                        ),
                        cx,
                    );
                }
            }
            return;
        }
        self.open_local_file_with_request(window, cx, path, false, OpenRequest::Recent);
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod tests;
