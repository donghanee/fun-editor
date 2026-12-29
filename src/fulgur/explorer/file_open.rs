// Modified for Fun Editor. Original Fulgur license and notices apply.
use super::{Explorer, Fulgur, Location, format_remote_url, tr};
use crate::fulgur::editor_tab::TabLocation;
use crate::fulgur::sync::ssh::session::{prepare_ssh_config, ssh_config_path};
use gpui_kit::{Context, Window, component::WindowExt};
use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::{Arc, Weak};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::fulgur) enum OpenMode {
    Regular,
    Recent,
    Preview,
    Keep,
    Background,
}

impl OpenMode {
    pub(in crate::fulgur) fn is_explorer(self) -> bool {
        matches!(self, Self::Preview | Self::Keep | Self::Background)
    }
}

type Intent = Mutex<Option<OpenMode>>;

/// The Explorer only borrows the live read. A cancelled SSH prompt or failed read
/// releases its request, so clicking again always retries.
#[derive(Default)]
pub(super) struct PendingFile(Option<(Location, Weak<Intent>)>);

#[derive(Default, Clone)]
pub(in crate::fulgur) enum OpenRequest {
    #[default]
    Regular,
    Recent,
    Explorer(Arc<Intent>),
}

impl OpenRequest {
    #[cfg(all(test, feature = "gpui-test-support"))]
    pub(in crate::fulgur) fn explorer(mode: OpenMode) -> Self {
        Self::Explorer(Arc::new(Mutex::new(Some(mode))))
    }

    pub(in crate::fulgur) fn is_explorer(&self) -> bool {
        matches!(self, Self::Explorer(_))
    }

    pub(in crate::fulgur) fn is_pending(&self) -> bool {
        match self {
            Self::Explorer(intent) => intent.lock().is_some(),
            Self::Regular | Self::Recent => true,
        }
    }

    pub(in crate::fulgur) fn finish(&self) -> Option<OpenMode> {
        match self {
            Self::Regular => Some(OpenMode::Regular),
            Self::Recent => Some(OpenMode::Recent),
            Self::Explorer(intent) => intent.lock().take(),
        }
    }
}

impl Explorer {
    pub(in crate::fulgur) fn supersede_file_open(&mut self) {
        if let Some((_, pending)) = self.opening_file.0.take()
            && let Some(intent) = pending.upgrade()
        {
            let mut mode = intent.lock();
            *mode = (*mode == Some(OpenMode::Keep)).then_some(OpenMode::Background);
        }
    }

    pub(super) fn request_file(
        &mut self,
        location: &Location,
        mode: OpenMode,
    ) -> Option<OpenRequest> {
        if let Some((key, pending)) = &self.opening_file.0
            && key == location
            && let Some(intent) = pending.upgrade()
            && let Some(current) = intent.lock().as_mut()
        {
            if mode == OpenMode::Keep {
                *current = mode;
            }
            return None;
        }
        self.supersede_file_open();
        let intent = Arc::new(Mutex::new(Some(mode)));
        self.opening_file.0 = Some((location.clone(), Arc::downgrade(&intent)));
        Some(OpenRequest::Explorer(intent))
    }
}

impl Fulgur {
    pub(super) fn open_ssh_config(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match ssh_config_path() {
            Ok(path) => self.open_ssh_config_at(path, window, cx),
            Err(_) => Self::explorer_error(
                window,
                cx,
                tr(
                    "Could not locate ~/.ssh/config.",
                    "~/.ssh/config 경로를 찾을 수 없습니다.",
                ),
            ),
        }
    }

    fn open_ssh_config_at(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(request) = self
            .explorer
            .request_file(&Location::Local(path.clone()), OpenMode::Keep)
        else {
            return;
        };
        let read_only = Self::shared_state(cx).read_only_session;
        let task = cx
            .background_executor()
            .spawn(async move { prepare_ssh_config(&path, !read_only) });
        cx.spawn_in(window, async move |view, window| {
            let result = task.await;
            window.update(|window, cx| {
                view.update(cx, |app, cx| match result {
                    Ok(path) => app.open_local_file_with_request(window, cx, path, read_only, request),
                    Err(e) if read_only && e.kind() == std::io::ErrorKind::NotFound => {
                        Self::explorer_error(window, cx, tr(
                            "~/.ssh/config is missing. Open it in a writable session to create it.",
                            "~/.ssh/config 파일이 없습니다. 쓰기 가능한 세션에서 열면 새로 만듭니다.",
                        ));
                    }
                    Err(e) => Self::explorer_error(window, cx, format!("{} {e}", tr(
                        "Could not open ~/.ssh/config.",
                        "~/.ssh/config 파일을 열 수 없습니다.",
                    ))),
                })
            })
        })
        .detach();
    }

    /// Record the resolved file only after a successful, explicit open. A
    /// background open is a confirmed Explorer open that finished out of focus.
    pub(in crate::fulgur) fn record_opened_tab(
        &mut self,
        index: usize,
        mode: OpenMode,
        cx: &mut Context<Self>,
    ) {
        if matches!(mode, OpenMode::Preview | OpenMode::Recent) {
            return;
        }
        let Some(editor) = self
            .tabs
            .get(index)
            .and_then(|tab| tab.read(cx).as_editor())
        else {
            return;
        };
        let file = match &editor.location {
            TabLocation::Local(path) => path.clone(),
            TabLocation::Remote(spec) if !editor.awaiting_content => {
                PathBuf::from(format_remote_url(spec))
            }
            _ => return,
        };
        self.record_recent_file(file, cx);
    }

    pub(in crate::fulgur) fn keep_editor_tab(
        &self,
        index: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(tab) = self.tabs.get(index)
            && tab.read(cx).as_editor().is_some_and(|e| e.explorer_preview)
        {
            tab.update(cx, |tab, cx| {
                if let Some(editor) = tab.as_editor_mut() {
                    editor.explorer_preview = false;
                    cx.notify();
                }
            });
            self.save_state_async(cx, window);
            cx.notify();
        }
    }

    pub(in crate::fulgur) fn focus_open_editor(
        &mut self,
        index: usize,
        mode: OpenMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if mode != OpenMode::Preview {
            self.keep_editor_tab(index, window, cx);
        }
        self.record_opened_tab(index, mode, cx);
        if mode != OpenMode::Background {
            self.set_active_tab(index, window, cx);
            self.restore_explorer_focus(mode, window, cx);
        }
    }

    pub(in crate::fulgur) fn restore_explorer_focus(
        &self,
        mode: OpenMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if mode == OpenMode::Preview
            && !self.explorer.collapsed
            && !window.has_active_dialog(cx)
            && let Some(focus) = &self.explorer.focus
        {
            window.focus(focus, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_click_upgrades_the_live_read_and_a_new_selection_supersedes_only_previews() {
        let mut explorer = Explorer::default();
        let first = Location::Local("first".into());
        let second = Location::Local("second".into());
        let old = explorer.request_file(&first, OpenMode::Preview).unwrap();
        let keep = explorer.request_file(&second, OpenMode::Preview).unwrap();
        assert!(explorer.request_file(&second, OpenMode::Keep).is_none());
        let latest = explorer.request_file(&first, OpenMode::Preview).unwrap();
        assert_eq!(latest.finish(), Some(OpenMode::Preview));
        assert_eq!(keep.finish(), Some(OpenMode::Background));
        assert_eq!(old.finish(), None);

        let retry = explorer.request_file(&first, OpenMode::Preview).unwrap();
        assert!(explorer.request_file(&first, OpenMode::Keep).is_none());
        assert_eq!(retry.finish(), Some(OpenMode::Keep));
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod interaction_tests {
    use crate::test_support::setup_fulgur_with_root;
    use gpui_kit::{
        Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext, VisualTestContext,
    };

    fn draw(view: &mut VisualTestContext) {
        view.run_until_parked();
        view.update(|w, cx| w.draw(cx).clear(cx));
    }

    fn click(view: &mut VisualTestContext, row: &'static str, count: usize) {
        let position = view.debug_bounds(row).unwrap().center();
        view.simulate_event(MouseDownEvent {
            position,
            modifiers: Modifiers::none(),
            button: MouseButton::Left,
            click_count: count,
            first_mouse: false,
        });
        view.simulate_event(MouseUpEvent {
            position,
            modifiers: Modifiers::none(),
            button: MouseButton::Left,
            click_count: count,
        });
        draw(view);
    }

    #[gpui_kit::test]
    fn ssh_config_reopens_in_the_same_pinned_local_editor(cx: &mut TestAppContext) {
        let fixture = tempfile::tempdir().unwrap();
        let path = fixture.path().join("config");
        let contents = "Host fixture\n  User tester\n";
        std::fs::write(&path, contents).unwrap();
        let (app, mut view) = setup_fulgur_with_root(cx);
        let open = |view: &mut VisualTestContext| {
            view.update(|w, cx| {
                app.update(cx, |app, cx| app.open_ssh_config_at(path.clone(), w, cx));
            });
            draw(view);
        };
        open(&mut view);
        let id = view.update(|_, cx| {
            let app = app.read(cx);
            let editor = app.get_active_editor_tab(cx).unwrap();
            assert_eq!(
                app.find_tab_by_path(&path.canonicalize().unwrap(), cx),
                Some(0)
            );
            assert!(!editor.explorer_preview);
            editor.id
        });
        open(&mut view);
        view.update(|_, cx| {
            let app = app.read(cx);
            assert_eq!(app.active_tab_id, Some(id));
            assert_eq!(app.tabs.len(), 1);
        });
        assert_eq!(std::fs::read_to_string(path).unwrap(), contents);
    }

    #[gpui_kit::test]
    fn explorer_clicks_replace_and_keep_tabs(cx: &mut TestAppContext) {
        let fixture = tempfile::tempdir().unwrap();
        for name in ["a.txt", "b.txt", "c.txt"] {
            std::fs::write(fixture.path().join(name), name).unwrap();
        }
        let (app, mut view) = setup_fulgur_with_root(cx);
        view.update(|w, cx| {
            app.update(cx, |app, cx| {
                app.add_local_root(fixture.path().into(), w, cx);
            });
        });
        draw(&mut view);
        let first = "workspace-row-1";
        let second = "workspace-row-2";
        let third = "workspace-row-3";
        let b_path = fixture.path().join("b.txt").canonicalize().unwrap();
        let c_path = fixture.path().join("c.txt").canonicalize().unwrap();
        click(&mut view, first, 1);
        click(&mut view, second, 1);
        let b = view.update(|w, cx| {
            let app = app.read(cx);
            let tab = app.get_active_editor_tab(cx).unwrap();
            assert_eq!(app.tabs.len(), 1);
            assert_eq!(tab.title.as_ref(), "b.txt");
            assert!(tab.explorer_preview);
            assert_eq!(
                app.settings.get_recent_files(),
                Vec::<std::path::PathBuf>::new()
            );
            assert!(
                app.build_window_state(cx, w, crate::fulgur::state::SnapshotKind::Background)
                    .tabs
                    .is_empty()
            );
            tab.id
        });
        click(&mut view, second, 2);
        view.update(|w, cx| {
            let app = app.read(cx);
            assert_eq!(app.active_tab_id, Some(b));
            assert!(!app.get_active_editor_tab(cx).unwrap().explorer_preview);
            assert_eq!(
                app.settings.get_recent_files(),
                std::slice::from_ref(&b_path)
            );
            assert_eq!(
                app.build_window_state(cx, w, crate::fulgur::state::SnapshotKind::Background)
                    .tabs
                    .len(),
                1
            );
        });
        click(&mut view, first, 1);
        view.update(|window, cx| {
            let content = app
                .read(cx)
                .get_active_editor_tab(cx)
                .unwrap()
                .content
                .clone();
            content.update(cx, |state, cx| {
                crate::fulgur::editor_tab::replace_editor_text(state, "edited", window, cx);
            });
        });
        draw(&mut view);
        click(&mut view, third, 1);
        click(&mut view, first, 1);
        view.update(|w, cx| {
            let app = app.read(cx);
            let tab = app.get_active_editor_tab(cx).unwrap();
            assert_eq!(app.tabs.len(), 3);
            assert_eq!(tab.content.read(cx).text().to_string(), "edited");
            assert!(!tab.explorer_preview);
            assert!(tab.modified);
            assert_eq!(
                app.settings.get_recent_files(),
                std::slice::from_ref(&b_path)
            );
            assert_eq!(
                app.build_window_state(cx, w, crate::fulgur::state::SnapshotKind::Background)
                    .tabs
                    .len(),
                2
            );
        });
        click(&mut view, third, 1);
        view.simulate_keystrokes("enter");
        draw(&mut view);
        view.update(|_, cx| {
            assert_eq!(app.read(cx).settings.get_recent_files(), [c_path, b_path]);
        });
    }
}
