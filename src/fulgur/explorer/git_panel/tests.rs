use super::*;
use crate::test_support::setup_fulgur_with_root;
use gpui_kit::TestAppContext;
use std::{fs, process::Command};

#[gpui_kit::test]
fn active_file_takes_precedence_over_the_selected_folder(cx: &mut TestAppContext) {
    let fixture = tempfile::tempdir().unwrap();
    let base = fixture.path().canonicalize().unwrap();
    let first = base.join("first");
    let second = base.join("second");
    for root in [&first, &second] {
        fs::create_dir(root).unwrap();
        assert!(
            Command::new("git")
                .args(["init", "--quiet"])
                .arg(root)
                .status()
                .unwrap()
                .success()
        );
        fs::write(root.join("file.txt"), "saved\n").unwrap();
    }
    let (app, mut view) = setup_fulgur_with_root(cx);
    view.update(|w, cx| {
        app.update(cx, |this, cx| {
            this.add_local_root(first.clone(), w, cx);
            this.explorer.set_pane(ExplorerPane::Git);
            this.sync_git_context(w, cx);
        });
    });
    view.run_until_parked();
    view.update(|w, cx| {
        app.update(cx, |this, cx| {
            assert_eq!(this.explorer.git.snapshot.as_ref().unwrap().root, first);
            this.do_open_file(w, cx, second.join("file.txt"));
        });
    });
    view.run_until_parked();
    view.update(|w, cx| app.update(cx, |this, cx| this.sync_git_context(w, cx)));
    view.run_until_parked();
    view.update(|w, cx| {
        app.update(cx, |this, cx| {
            assert_eq!(this.explorer.git.snapshot.as_ref().unwrap().root, second);
            for (key, value) in [
                ("user.name", "Fixture"),
                ("user.email", "fixture@example.invalid"),
                ("commit.gpgSign", "false"),
                ("core.hooksPath", "/dev/null"),
            ] {
                assert!(
                    Command::new("git")
                        .current_dir(&second)
                        .args(["config", key, value])
                        .status()
                        .unwrap()
                        .success()
                );
            }
            this.explorer
                .git
                .message
                .as_ref()
                .unwrap()
                .update(cx, |state, cx| state.set_value("From Git panel", w, cx));
        });
    });
    view.run_until_parked();
    view.update(|w, cx| w.draw(cx).clear(cx));
    let commit = view.debug_bounds("git-commit-all-ready").unwrap().center();
    view.simulate_click(commit, gpui_kit::Modifiers::none());
    view.run_until_parked();
    view.update(|w, cx| {
        app.update(cx, |this, cx| {
            assert_eq!(
                this.explorer
                    .git
                    .message
                    .as_ref()
                    .unwrap()
                    .read(cx)
                    .value()
                    .as_ref(),
                ""
            );
            let log = Command::new("git")
                .current_dir(&second)
                .args(["log", "-1", "--format=%s"])
                .output()
                .unwrap();
            assert_eq!(log.stdout, b"From Git panel\n");
            let outside = base.join("outside.txt");
            fs::write(&outside, "outside").unwrap();
            this.do_open_file(w, cx, outside);
        });
    });
    view.run_until_parked();
    view.update(|w, cx| app.update(cx, |this, cx| this.sync_git_context(w, cx)));
    view.run_until_parked();
    view.update(|_, cx| {
        let git = &app.read(cx).explorer.git;
        assert!(git.snapshot.is_none());
        assert!(git.notice.is_some());
        assert!(!git.busy);
    });
}
