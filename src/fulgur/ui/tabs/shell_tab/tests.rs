// Modified for Fun Editor. Original Fulgur license and notices apply.
//! UI regressions for SSH shell tabs, driven by an in-memory PTY fixture.
mod scrollback;

use super::{DEFAULT_COLS, DEFAULT_ROWS, ShellState, ShellTab, ShellView};
use crate::fulgur::{
    Fulgur,
    sync::ssh::shell::{Command, ShellConnection, ShellEvent},
    tab::Tab,
};
use crate::test_support::setup_fulgur_with_root;
use async_channel::Receiver;
use futures::channel::mpsc::Sender;
use gpui_kit::{ClipboardItem, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext};

fn draw(view: &mut VisualTestContext) {
    view.run_until_parked();
    view.update(|window, cx| window.draw(cx).clear(cx));
    view.run_until_parked();
}

/// The fixture PTY: remote output goes in, input and resizes come out.
struct Pty {
    events: Sender<ShellEvent>,
    commands: Receiver<Command>,
}

impl Pty {
    fn output(&mut self, view: &mut VisualTestContext, bytes: &[u8]) {
        self.events
            .try_send(ShellEvent::Output(bytes.to_vec()))
            .unwrap();
        draw(view);
    }

    fn drain(&self) -> Vec<Command> {
        std::iter::from_fn(|| self.commands.try_recv().ok()).collect()
    }

    /// Input written to the PTY since the last call, one entry per write.
    fn sent(&self) -> Vec<Vec<u8>> {
        self.drain()
            .into_iter()
            .filter_map(|command| match command {
                Command::Input { bytes, .. } => Some(bytes),
                Command::Resize { .. } => None,
            })
            .collect()
    }

    fn resizes(&self) -> Vec<(u16, u16)> {
        self.drain()
            .into_iter()
            .filter_map(|command| match command {
                Command::Resize { rows, cols } => Some((rows, cols)),
                Command::Input { .. } => None,
            })
            .collect()
    }
}

/// Open a shell tab on a fixture PTY and focus it, as activation does.
fn open_shell(app: &Entity<Fulgur>, view: &mut VisualTestContext) -> (Entity<ShellView>, Pty) {
    let (connection, events, commands) = ShellConnection::fixture();
    let shell = view.update(|window, cx| {
        app.update(cx, |this, cx| {
            let id = this.allocate_tab_id();
            let tab = ShellTab::new(id, "fixture · Shell".into(), connection, 2000, cx);
            let shell = tab.view.clone();
            this.place_editor_tab_reusing_scratch(Tab::Shell(tab), window, cx);
            this.focus_active_tab(window, cx);
            shell
        })
    });
    draw(view);
    (shell, Pty { events, commands })
}

fn paste_chord() -> &'static str {
    if cfg!(target_os = "macos") {
        "cmd-v"
    } else {
        "ctrl-shift-v"
    }
}

#[gpui_kit::test]
fn dragged_shell_text_can_be_copied_and_pasted_from_the_context_menu(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt;
    let (app, mut view) = setup_fulgur_with_root(cx);
    let (shell, mut pty) = open_shell(&app, &mut view);
    pty.output(
        &mut view,
        "\x1b[?2004h$ \x1b[32m한글\x1b[0m\r\nok!".as_bytes(),
    );
    let origin = view.update(|_, cx| shell.read(cx).grid_bounds.expect("terminal grid").origin);
    let cell = view.debug_bounds("shell-cursor").unwrap().size;
    let at =
        |row: f32, col: f32| origin + gpui_kit::point(cell.width * col, cell.height * (row + 0.5));
    let start = at(1., 2.1);
    let end = at(0., 3.1); // inside 한, so the whole character is selected
    view.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    view.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::none());
    view.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
    draw(&mut view);
    assert_eq!(
        view.update(|_, cx| shell.read(cx).selected_text().map(str::to_owned)),
        Some("한글\nok".into())
    );
    let first_row = view.debug_bounds("shell-selection-0").unwrap();
    let second_row = view.debug_bounds("shell-selection-1").unwrap();
    assert!((first_row.left() - at(0., 2.).x).abs() <= gpui_kit::px(1.));
    assert!((second_row.size.width - cell.width * 2.).abs() <= gpui_kit::px(1.));
    let menu_point = at(2., 4.);
    let open_menu = |view: &mut VisualTestContext| {
        view.simulate_mouse_down(menu_point, MouseButton::Right, Modifiers::none());
        view.simulate_mouse_up(menu_point, MouseButton::Right, Modifiers::none());
        draw(view);
    };

    pty.drain();
    open_menu(&mut view);
    // Asynchronous output can change the selection while the menu is open.
    pty.output(&mut view, b"\x1b[2;1Hnew");
    view.update(|window, cx| window.within("popup-menu").click(0usize, cx)); // Copy
    draw(&mut view);
    assert_eq!(
        view.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()))
            .as_deref(),
        Some("한글\nok")
    );
    assert_eq!(pty.sent(), Vec::<Vec<u8>>::new());
    open_menu(&mut view);
    view.update(|window, cx| window.within("popup-menu").click(1usize, cx)); // Paste
    draw(&mut view);
    assert_eq!(pty.sent().concat(), "\x1b[200~한글\rok\x1b[201~".as_bytes());
    view.simulate_keystrokes("ctrl-c");
    assert_eq!(pty.sent(), [vec![3]]);
    pty.events.try_send(ShellEvent::Exited).unwrap();
    draw(&mut view);
    open_menu(&mut view);
    view.update(|window, cx| window.within("popup-menu").click(1usize, cx));
    assert_eq!(pty.sent(), Vec::<Vec<u8>>::new()); // Paste is disabled on the ended session.
    view.update(|window, cx| window.within("popup-menu").click(3usize, cx)); // Select visible text
    draw(&mut view);
    assert_eq!(
        view.update(|_, cx| shell.read(cx).selected_text().map(str::to_owned))
            .as_deref(),
        Some("$ 한글\nnew")
    );
}

#[gpui_kit::test]
fn shell_reports_remote_clicks_and_shift_keeps_local_selection_and_copy(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt;
    let (app, mut view) = setup_fulgur_with_root(cx);
    let (shell, mut pty) = open_shell(&app, &mut view);
    pty.output(&mut view, b"\x1b[?1000h\x1b[?1006hClick me");
    let origin = view.update(|_, cx| shell.read(cx).grid_bounds.expect("terminal grid").origin);
    let cell = view.debug_bounds("shell-cursor").unwrap().size;
    let at = |col: f32| origin + gpui_kit::point(cell.width * col, cell.height * 0.5);
    let button_position = at(2.8);
    let shift = Modifiers {
        shift: true,
        ..Modifiers::none()
    };

    for (button, code) in [
        (MouseButton::Left, 0),
        (MouseButton::Middle, 1),
        (MouseButton::Right, 2),
    ] {
        view.simulate_mouse_down(button_position, button, Modifiers::none());
        view.simulate_mouse_up(button_position, button, Modifiers::none());
        draw(&mut view);
        assert_eq!(
            pty.sent(),
            [
                format!("\x1b[<{code};3;1M").into_bytes(),
                format!("\x1b[<{code};3;1m").into_bytes(),
            ]
        );
        assert!(view.debug_bounds("popup-menu").is_none());
    }

    view.simulate_mouse_down(at(0.1), MouseButton::Left, shift);
    view.simulate_mouse_move(at(7.9), Some(MouseButton::Left), Modifiers::none());
    view.simulate_mouse_up(at(7.9), MouseButton::Left, Modifiers::none());
    draw(&mut view);
    assert_eq!(
        view.update(|_, cx| shell.read(cx).selected_text().map(str::to_owned)),
        Some("Click me".to_owned())
    );
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-c"
    } else {
        "ctrl-shift-c"
    });
    assert_eq!(
        view.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text())),
        Some("Click me".to_owned())
    );
    view.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("marker".to_owned())));

    view.simulate_mouse_down(button_position, MouseButton::Right, shift);
    view.simulate_mouse_up(button_position, MouseButton::Right, shift);
    draw(&mut view);
    view.update(|window, cx| window.within("popup-menu").click(0usize, cx));
    draw(&mut view);
    assert_eq!(
        view.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text())),
        Some("Click me".to_owned())
    );
    assert_eq!(pty.sent(), Vec::<Vec<u8>>::new());

    pty.output(&mut view, b"\x1b[?1000l");
    view.simulate_mouse_down(at(0.1), MouseButton::Left, Modifiers::none());
    view.simulate_mouse_up(at(4.9), MouseButton::Left, Modifiers::none());
    assert_eq!(
        view.update(|_, cx| shell.read(cx).selected_text().map(str::to_owned)),
        Some("Click".to_owned())
    );
    assert_eq!(pty.sent(), Vec::<Vec<u8>>::new());
}

#[gpui_kit::test]
fn shell_pairs_remote_releases_and_honors_press_only_mode(cx: &mut TestAppContext) {
    let (app, mut view) = setup_fulgur_with_root(cx);
    let (shell, mut pty) = open_shell(&app, &mut view);
    pty.output(&mut view, b"\x1b[?1000hClick me");
    let origin = view.update(|_, cx| shell.read(cx).grid_bounds.expect("terminal grid").origin);
    let cell = view.debug_bounds("shell-cursor").unwrap().size;
    let inside = origin + gpui_kit::point(cell.width * 2.5, cell.height * 0.5);
    let outside = origin - gpui_kit::point(gpui_kit::px(2.), gpui_kit::px(2.));

    view.simulate_mouse_down(outside, MouseButton::Left, Modifiers::none());
    view.simulate_mouse_up(inside, MouseButton::Left, Modifiers::none());
    assert_eq!(pty.sent(), Vec::<Vec<u8>>::new());

    view.simulate_mouse_down(inside, MouseButton::Left, Modifiers::none());
    view.simulate_mouse_up(outside, MouseButton::Left, Modifiers::none());
    assert_eq!(pty.sent(), [b"\x1b[M #!".to_vec(), b"\x1b[M##!".to_vec()]);

    pty.output(&mut view, b"\x1b[?1000l\x1b[?9h");
    let alt = Modifiers {
        alt: true,
        ..Modifiers::none()
    };
    view.simulate_mouse_down(inside, MouseButton::Left, alt);
    view.simulate_mouse_up(inside, MouseButton::Left, alt);
    assert_eq!(pty.sent(), [b"\x1b[M #!".to_vec()]);
}

#[gpui_kit::test]
fn selection_respects_wraps_scrollback_and_completed_shells(cx: &mut TestAppContext) {
    let (app, mut view) = setup_fulgur_with_root(cx);
    let (shell, _pty) = open_shell(&app, &mut view);
    view.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.resize_to(3, 5);
            shell.apply(
                vec![ShellEvent::Output(b"1234567\r\nabc\r\ndef".to_vec())],
                cx,
            );
            shell.scroll_lines(1, cx);
            shell.select_visible(cx);
            assert_eq!(shell.selected_text(), Some("1234567\nabc"));
            shell.scroll_lines(-1, cx);
            assert_eq!(shell.selected_text(), Some("1234567\nabc"));
            assert_eq!(shell.selection_columns(0), Some(0..5));
            assert_eq!(shell.selection_columns(1), Some(0..3));
            assert!(shell.selection_columns(2).is_none());
            shell.begin_selection(1, 0, cx);
            shell.extend_selection(1, 3, cx);
            shell.end_selection();
            assert_eq!(shell.selected_text(), Some("abc"));
            shell.apply(vec![ShellEvent::Output(b"\rxy".to_vec())], cx);
            assert_eq!(shell.selected_text(), Some("abc"));
            shell.apply(vec![ShellEvent::Output(b"\x1b[2;1Hz".to_vec())], cx);
            assert!(shell.selected_text().is_none());
            shell.apply(vec![ShellEvent::Exited], cx);
            shell.select_visible(cx);
            shell.copy_selection(cx);
            assert_eq!(
                cx.read_from_clipboard()
                    .and_then(|item| item.text())
                    .as_deref(),
                Some("67\nzbc\nxyf")
            );
        });
    });
}

#[gpui_kit::test]
fn shell_tab_shows_terminal_output_and_its_own_chrome(cx: &mut TestAppContext) {
    let (app, mut view) = setup_fulgur_with_root(cx);
    let (shell, mut pty) = open_shell(&app, &mut view);
    pty.output(&mut view, b"\x1b[31mhello\x1b[0m\r\n$ ");
    view.update(|window, cx| {
        let shell = shell.read(cx);
        assert!(shell.screen_text().starts_with("hello\n$"));
        assert_eq!(shell.parser.screen().cursor_position(), (1, 2));
        assert!(shell.focus.is_focused(window));
        let id = app.read(cx).active_tab_id.unwrap();
        assert!(matches!(app.read(cx).active_tab(cx), Some(Tab::Shell(tab)) if tab.id == id));
    });
    let id = view.update(|_, cx| app.read(cx).active_tab_id.unwrap());
    let icon: &'static str = format!("shell-tab-icon-{id}").leak();
    for selector in ["shell-view", "shell-cursor", "status-shell", icon] {
        assert!(view.debug_bounds(selector).is_some(), "{selector}");
    }
    // Editor-only status items do not apply to a shell.
    for selector in ["status-encoding", "status-jump-to-line", "status-language"] {
        assert!(view.debug_bounds(selector).is_none(), "{selector}");
    }
}

#[gpui_kit::test]
fn keys_text_and_paste_reach_the_pty(cx: &mut TestAppContext) {
    let (app, mut view) = setup_fulgur_with_root(cx);
    let (_shell, mut pty) = open_shell(&app, &mut view);
    pty.output(&mut view, b"$ ");
    pty.sent();
    view.simulate_keystrokes("l s enter ctrl-c up left ctrl-w tab backspace");
    assert_eq!(
        pty.sent(),
        [
            b"l".to_vec(),
            b"s".to_vec(),
            b"\r".to_vec(),
            vec![0x03],
            b"\x1b[A".to_vec(),
            b"\x1b[D".to_vec(),
            vec![0x17],
            b"\t".to_vec(),
            vec![0x7f],
        ]
    );
    // Application cursor mode changes the arrow encoding.
    pty.output(&mut view, b"\x1b[?1h");
    view.simulate_keystrokes("down");
    assert_eq!(pty.sent(), [b"\x1bOB".to_vec()]);
    view.simulate_input("한글");
    assert_eq!(pty.sent().concat(), "한글".as_bytes());

    view.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("echo a\necho b".into())));
    view.simulate_keystrokes(paste_chord());
    assert_eq!(pty.sent(), [b"echo a\recho b".to_vec()]);
    pty.output(&mut view, b"\x1b[?2004h");
    view.simulate_keystrokes(paste_chord());
    assert_eq!(pty.sent(), [b"\x1b[200~echo a\recho b\x1b[201~".to_vec()]);
}

#[gpui_kit::test]
fn unfocused_shell_leaves_keys_to_the_app(cx: &mut TestAppContext) {
    let (app, mut view) = setup_fulgur_with_root(cx);
    let (_shell, pty) = open_shell(&app, &mut view);
    pty.drain();
    view.update(|window, cx| window.focus(&app.read(cx).focus_handle.clone(), cx));
    draw(&mut view);
    view.simulate_keystrokes("a enter ctrl-c");
    assert_eq!(pty.sent(), Vec::<Vec<u8>>::new());
    // Clicking the terminal focuses it again.
    let center = view.debug_bounds("shell-view").unwrap().center();
    view.simulate_mouse_down(center, MouseButton::Left, Modifiers::none());
    view.simulate_mouse_up(center, MouseButton::Left, Modifiers::none());
    draw(&mut view);
    view.simulate_keystrokes("enter");
    assert_eq!(pty.sent(), [b"\r".to_vec()]);
}

#[gpui_kit::test]
fn viewport_size_drives_the_pty_size(cx: &mut TestAppContext) {
    let (app, mut view) = setup_fulgur_with_root(cx);
    let (shell, pty) = open_shell(&app, &mut view);
    let size = view.update(|_, cx| shell.read(cx).size());
    let resizes = pty.resizes();
    // The test window is far larger than the 24x80 default PTY.
    assert_ne!(size, (DEFAULT_ROWS, DEFAULT_COLS));
    assert!(size.0 > DEFAULT_ROWS && size.1 > DEFAULT_COLS, "{size:?}");
    assert_eq!(resizes.last(), Some(&size));
    // Redrawing at the same size does not resend the size.
    draw(&mut view);
    assert_eq!(pty.resizes(), []);
    let label = view.update(|_, cx| shell.read(cx).status_label());
    assert!(
        label.ends_with(&format!("{}×{}", size.1, size.0)),
        "{label}"
    );
}

#[gpui_kit::test]
fn status_queries_are_answered_without_leaving_scrollback(cx: &mut TestAppContext) {
    let (app, mut view) = setup_fulgur_with_root(cx);
    let (shell, mut pty) = open_shell(&app, &mut view);
    let lines = (0..200).fold(String::new(), |mut lines, i| {
        use std::fmt::Write as _;
        let _ = write!(lines, "line {i}\r\n");
        lines
    });
    pty.output(&mut view, lines.as_bytes());
    pty.sent();
    view.update(|_, cx| shell.update(cx, |shell, cx| shell.scroll_lines(5, cx)));
    pty.output(&mut view, b"ab\x1b[6n\x1b[5n\x1b[?6n");
    let row = view.update(|_, cx| {
        let screen = shell.read(cx).parser.screen();
        assert_eq!(screen.scrollback(), 5);
        screen.cursor_position().0 + 1
    });
    assert_eq!(
        pty.sent(),
        [format!("\x1b[{row};3R\x1b[0n\x1b[?{row};3R").into_bytes()]
    );
}

#[gpui_kit::test]
fn ended_sessions_explain_themselves_and_ignore_input(cx: &mut TestAppContext) {
    let (app, mut view) = setup_fulgur_with_root(cx);
    let (_shell, mut pty) = open_shell(&app, &mut view);
    pty.events.try_send(ShellEvent::Exited).unwrap();
    draw(&mut view);
    assert!(view.debug_bounds("shell-status-exited").is_some());
    assert!(view.debug_bounds("shell-cursor").is_none());
    view.simulate_keystrokes("enter");
    assert_eq!(pty.sent(), Vec::<Vec<u8>>::new());

    let (failed, mut pty) = open_shell(&app, &mut view);
    pty.events
        .try_send(ShellEvent::Failed("connection reset".into()))
        .unwrap();
    draw(&mut view);
    assert!(view.debug_bounds("shell-status-failed").is_some());
    view.update(|_, cx| {
        assert_eq!(
            failed.read(cx).state(),
            &ShellState::Failed("connection reset".into())
        );
    });

    // A transport that vanishes without a final event still ends the session.
    let (dropped, pty) = open_shell(&app, &mut view);
    drop(pty.events);
    draw(&mut view);
    view.update(|_, cx| assert_eq!(dropped.read(cx).state(), &ShellState::Exited));
}

#[gpui_kit::test]
fn replacing_a_connection_uses_the_same_shell_view_and_ignores_old_events(cx: &mut TestAppContext) {
    use gpui_kit::Focusable;

    let (app, mut view) = setup_fulgur_with_root(cx);
    let (shell, mut old_pty) = open_shell(&app, &mut view);
    old_pty.output(&mut view, b"old session");
    let size = view.update(|_, cx| shell.read(cx).size());
    let (connection, events, commands) = ShellConnection::fixture();
    let mut new_pty = Pty { events, commands };

    old_pty.events.try_send(ShellEvent::Exited).unwrap();
    view.update(|_, cx| {
        shell.update(cx, |shell, cx| shell.replace_connection(connection, 0, cx));
    });
    new_pty.output(&mut view, b"new session");

    view.update(|window, cx| {
        let shell = shell.read(cx);
        assert_eq!(shell.state(), &ShellState::Running);
        assert_eq!(shell.size(), size);
        assert!(shell.focus_handle(cx).is_focused(window));
        assert!(shell.screen_text().contains("new session"));
        assert!(!shell.screen_text().contains("old session"));
    });
    assert!(old_pty.commands.is_closed());
    view.simulate_keystrokes("enter");
    assert_eq!(new_pty.sent(), [b"\r".to_vec()]);
}

#[gpui_kit::test]
fn the_event_consumer_does_not_keep_a_closed_view_alive(cx: &mut TestAppContext) {
    let (_app, mut view) = setup_fulgur_with_root(cx);
    let (connection, events, _commands) = ShellConnection::fixture();
    let weak = view.update(|_, cx| {
        let tab = ShellTab::new(super::TabId(9_999), "fixture".into(), connection, 2000, cx);
        tab.view.downgrade()
    });
    view.run_until_parked();
    assert!(weak.upgrade().is_none());
    // Dropping the view dropped the event task and with it the receiver.
    assert!(events.is_closed());
}

#[gpui_kit::test]
fn local_shells_use_local_labels_while_ssh_stays_the_default(cx: &mut TestAppContext) {
    use super::ShellKind;

    let (app, mut view) = setup_fulgur_with_root(cx);
    let (ssh, _events, _commands) = ShellConnection::fixture();
    view.update(|_, cx| {
        let tab = ShellTab::new(super::TabId(9_998), "ssh".into(), ssh, 2000, cx);
        assert_eq!(tab.kind(cx), ShellKind::Ssh);
        assert!(tab.view.read(cx).status_label().starts_with("SSH shell"));
    });

    let (connection, mut events, _commands) = ShellConnection::fixture();
    let shell = view.update(|window, cx| {
        app.update(cx, |this, cx| {
            let id = this.allocate_tab_id();
            let tab = ShellTab::new_local(id, "zsh".into(), connection, 2000, cx);
            assert_eq!(tab.kind(cx), ShellKind::Local);
            let shell = tab.view.clone();
            this.place_editor_tab_reusing_scratch(Tab::Shell(tab), window, cx);
            this.focus_active_tab(window, cx);
            shell
        })
    });
    draw(&mut view);
    view.update(|_, cx| {
        let (rows, cols) = shell.read(cx).size();
        assert_eq!(
            shell.read(cx).status_label(),
            format!("Local shell · {cols}×{rows}")
        );
    });

    events
        .try_send(ShellEvent::Failed("spawn failed".into()))
        .unwrap();
    draw(&mut view);
    view.update(|_, cx| {
        assert!(
            shell
                .read(cx)
                .status_label()
                .starts_with("Local shell error")
        );
    });
    assert!(view.debug_bounds("shell-status-failed").is_some());
}

#[gpui_kit::test]
fn an_ended_local_shell_explains_itself_without_mentioning_ssh(cx: &mut TestAppContext) {
    use super::ShellKind;

    let (app, mut view) = setup_fulgur_with_root(cx);
    let (connection, mut events, _commands) = ShellConnection::fixture();
    let shell = view.update(|window, cx| {
        app.update(cx, |this, cx| {
            let id = this.allocate_tab_id();
            let tab = ShellTab::new_local(id, "zsh".into(), connection, 2000, cx);
            let shell = tab.view.clone();
            this.place_editor_tab_reusing_scratch(Tab::Shell(tab), window, cx);
            shell
        })
    });
    events.try_send(ShellEvent::Exited).unwrap();
    draw(&mut view);
    view.update(|_, cx| {
        assert_eq!(shell.read(cx).state(), &ShellState::Exited);
        assert!(
            shell
                .read(cx)
                .status_label()
                .starts_with("Local shell ended")
        );
    });
    assert!(view.debug_bounds("shell-status-exited").is_some());
    for message in [
        ShellKind::Local.ended_message(),
        ShellKind::Local.failed_message(),
        ShellKind::Local.close_running_message(),
        ShellKind::Local.close_ended_message(),
        ShellKind::Local.close_title(),
    ] {
        assert!(!message.contains("SSH"), "{message}");
    }
}
