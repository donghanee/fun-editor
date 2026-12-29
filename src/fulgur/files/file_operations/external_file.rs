// Modified for Fun Editor. Original Fulgur license and notices apply.
use crate::fulgur::i18n::tr;
use gpui_kit::component::{WindowExt, notification::NotificationType};
use gpui_kit::{App, Global, SharedString, Window};
use std::{
    io,
    path::{Path, PathBuf},
};
use tempfile::TempDir;

pub(super) enum ExternalFile {
    Local(PathBuf),
    Remote { name: String, bytes: Vec<u8> },
}

#[derive(Default)]
struct ExternalCopies(Vec<TempDir>);
impl Global for ExternalCopies {}

#[cfg(all(test, feature = "gpui-test-support"))]
#[derive(Default, Clone)]
struct TestLauncher(std::sync::Arc<parking_lot::Mutex<Vec<PathBuf>>>);
#[cfg(all(test, feature = "gpui-test-support"))]
impl Global for TestLauncher {}

impl ExternalFile {
    fn open_with(
        self,
        launch: impl FnOnce(&Path) -> io::Result<()>,
    ) -> io::Result<Option<TempDir>> {
        match self {
            Self::Local(path) => {
                launch(&path)?;
                Ok(None)
            }
            Self::Remote { name, bytes } => {
                let mut builder = tempfile::Builder::new();
                builder.prefix("fun-editor-");
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    builder.permissions(std::fs::Permissions::from_mode(0o700));
                }
                let dir = builder.tempdir()?;
                let name = Path::new(&name)
                    .file_name()
                    .ok_or_else(|| io::Error::other("Invalid file name"))?;
                let path = dir.path().join(name);
                std::fs::write(&path, bytes)?;
                let mut perms = path.metadata()?.permissions();
                perms.set_readonly(true);
                std::fs::set_permissions(&path, perms)?;
                launch(&path)?;
                Ok(Some(dir))
            }
        }
    }

    pub(super) fn launch(self, window: &mut Window, cx: &mut App) {
        #[cfg(all(test, feature = "gpui-test-support"))]
        let test_launcher = cx.try_global::<TestLauncher>().cloned();
        let task = cx.background_executor().spawn(async move {
            self.open_with(|path| {
                #[cfg(all(test, feature = "gpui-test-support"))]
                if let Some(launcher) = test_launcher {
                    launcher.0.lock().push(path.to_owned());
                    return Ok(());
                }
                open::that(path)
            })
        });
        let handle = window.window_handle();
        cx.spawn(async move |cx| {
            let notice = match task.await {
                Ok(Some(dir)) => {
                    cx.update(|cx| cx.default_global::<ExternalCopies>().0.push(dir));
                    (
                        NotificationType::Info,
                        SharedString::from(tr(
                            "Opened a read-only local copy",
                            "읽기 전용 로컬 복사본을 열었습니다",
                        )),
                    )
                }
                Ok(None) => return,
                Err(error) => (
                    NotificationType::Error,
                    SharedString::from(format!(
                        "{} · {error}",
                        tr(
                            "Could not open the file in its default app",
                            "기본 앱에서 파일을 열 수 없습니다"
                        )
                    )),
                ),
            };
            let _ = handle.update(cx, |_, window, cx| window.push_notification(notice, cx));
        })
        .detach();
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod tests {
    use super::*;
    use crate::test_support::setup_fulgur_with_root;
    use gpui_kit::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext};

    #[gpui_kit::test]
    fn binary_click_only_launches_the_default_app_on_the_second_click(cx: &mut TestAppContext) {
        let fixture = tempfile::tempdir().unwrap();
        let path = fixture.path().join("보고서.pdf");
        std::fs::write(&path, b"%PDF-1.7\n1 0 obj\n").unwrap();
        let (app, mut view) = setup_fulgur_with_root(cx);
        let launcher = TestLauncher::default();
        view.update(|w, cx| {
            cx.set_global(launcher.clone());
            app.update(cx, |this, cx| {
                this.add_local_root(fixture.path().into(), w, cx);
            });
        });
        view.run_until_parked();
        view.update(|w, cx| w.draw(cx).clear(cx));
        let position = view.debug_bounds("workspace-row-1").unwrap().center();
        view.simulate_click(position, Modifiers::none());
        view.run_until_parked();
        assert!(launcher.0.lock().is_empty());
        view.simulate_event(MouseDownEvent {
            position,
            modifiers: Modifiers::none(),
            button: MouseButton::Left,
            click_count: 2,
            first_mouse: false,
        });
        view.simulate_event(MouseUpEvent {
            position,
            modifiers: Modifiers::none(),
            button: MouseButton::Left,
            click_count: 2,
        });
        view.run_until_parked();
        assert_eq!(
            launcher.0.lock().as_slice(),
            &[path.canonicalize().unwrap()]
        );
        view.update(|_, cx| {
            assert!(
                app.read(cx)
                    .get_active_editor_tab(cx)
                    .unwrap()
                    .location
                    .is_untitled()
            );
        });
    }

    #[test]
    fn remote_binary_uses_a_read_only_copy_with_its_own_lifetime() {
        let bytes = b"\0disposable binary";
        let file = ExternalFile::Remote {
            name: "/fixture/diagram.png".into(),
            bytes: bytes.to_vec(),
        };
        let dir = file
            .open_with(|path| {
                assert_eq!(std::fs::read(path)?, bytes);
                assert!(path.metadata()?.permissions().readonly());
                Ok(())
            })
            .unwrap()
            .unwrap();
        let path = dir.path().join("diagram.png");
        assert!(path.is_file());
        drop(dir);
        assert!(!path.exists());
    }

    #[gpui_kit::test]
    fn ssh_open_results_follow_the_same_preview_and_external_rules(cx: &mut TestAppContext) {
        use crate::fulgur::{
            Fulgur,
            explorer::{OpenMode, OpenRequest},
            files::file_operations::PendingRemoteOpenOutcome,
            sync::ssh::url::parse_remote_url,
        };

        let launcher = TestLauncher::default();
        let (app, mut view) = setup_fulgur_with_root(cx);
        view.update(|_, cx| cx.set_global(launcher.clone()));
        let deliver = |view: &mut gpui_kit::VisualTestContext, url, bytes: &[u8], mode| {
            let mut spec = parse_remote_url(url).unwrap();
            spec.profile_read_only = true;
            let result = Fulgur::remote_file_open_result(
                &spec,
                bytes.to_vec(),
                crate::fulgur::sync::ssh::sftp::RemoteFileVersion::after_write(
                    None,
                    bytes.len() as u64,
                ),
            );
            view.update(|w, cx| {
                app.update(cx, |this, cx| {
                    this.pending_remote_open
                        .lock()
                        .push(PendingRemoteOpenOutcome {
                            request: OpenRequest::explorer(mode),
                            target_tab_id: None,
                            target_request_id: None,
                            target_reload_guard: None,
                            history_url: None,
                            result: Ok(result),
                        });
                    this.process_pending_remote_files(w, cx);
                });
            });
            view.run_until_parked();
        };
        deliver(
            &mut view,
            "ssh://tester@localhost/a",
            b"text",
            OpenMode::Preview,
        );
        view.update(|_, cx| {
            assert_eq!(
                app.read(cx).settings.get_recent_files(),
                Vec::<PathBuf>::new()
            );
        });
        deliver(
            &mut view,
            "ssh://tester@localhost/b",
            b"new text",
            OpenMode::Keep,
        );
        view.update(|_, cx| {
            let app = app.read(cx);
            assert_eq!(app.tabs.len(), 1);
            assert_eq!(
                app.settings.get_recent_files(),
                [PathBuf::from("ssh://tester@localhost:22/b")]
            );
            let tab = app.get_active_editor_tab(cx).unwrap();
            assert_eq!(tab.content.read(cx).text().to_string(), "new text");
            assert!(!tab.explorer_preview);
            assert!(tab.read_only);
        });
        let url = "ssh://tester@localhost/image.png";
        let image = b"\x89PNG\r\n\x1a\n\0";
        deliver(&mut view, url, image, OpenMode::Preview);
        assert!(launcher.0.lock().is_empty());
        deliver(&mut view, url, image, OpenMode::Keep);
        let paths = launcher.0.lock();
        assert_eq!(paths.len(), 1);
        assert_eq!(paths[0].file_name().unwrap(), "image.png");
        assert_eq!(std::fs::read(&paths[0]).unwrap(), image);
        view.update(|_, cx| assert_eq!(app.read(cx).tabs.len(), 1));
    }
}
