//! Exercise the rendered grid with more output than fits in the window.
use super::{ShellEvent, ShellView, draw, open_shell, setup_fulgur_with_root};
use gpui_kit::{
    Entity, Modifiers, MouseButton, Pixels, Point, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext, point, px,
};
use std::time::Duration;

fn grid(
    view: &mut VisualTestContext,
    shell: &Entity<ShellView>,
) -> impl Fn(f32, f32) -> Point<Pixels> + use<> {
    let origin = view.update(|_, cx| shell.read(cx).grid_bounds.unwrap().origin);
    let cell = view.debug_bounds("shell-cursor").unwrap().size;
    move |row, col| origin + point(cell.width * col, cell.height * (row + 0.5))
}

fn wheel(view: &mut VisualTestContext, position: Point<Pixels>, lines: f32) {
    view.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Lines(point(0., lines)),
        ..Default::default()
    });
    draw(view);
}

fn copy(view: &mut VisualTestContext) -> String {
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-c"
    } else {
        "ctrl-shift-c"
    });
    view.update(|_, cx| {
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap()
    })
}

fn output(rows: u16) -> Vec<String> {
    (0..rows + 160).map(|i| format!("{i:04}:한글")).collect()
}

#[gpui_kit::test]
fn wheel_drags_across_pages_and_keeps_released_text_when_scrolling(cx: &mut TestAppContext) {
    let (app, mut view) = setup_fulgur_with_root(cx);
    let (shell, mut pty) = open_shell(&app, &mut view);
    let lines = output(view.update(|_, cx| shell.read(cx).size().0));
    pty.output(&mut view, lines.join("\r\n").as_bytes());
    let at = grid(&mut view, &shell);
    // No move event is required between pressing and rolling the wheel.
    view.simulate_mouse_down(at(8., 8.), MouseButton::Left, Modifiers::none());
    wheel(&mut view, at(2., 0.), 135.);
    let expected = lines[27..=168].join("\n");
    assert_eq!(copy(&mut view), expected);
    assert!(view.debug_bounds("shell-selection-1").is_none());
    assert!(view.debug_bounds("shell-selection-2").is_some());
    view.simulate_mouse_up(at(2., 0.), MouseButton::Left, Modifiers::none());
    wheel(&mut view, at(5., 0.), -500.);
    assert_eq!(copy(&mut view), expected);
    assert!(view.debug_bounds("shell-selection-8").is_some());
    assert!(view.debug_bounds("shell-selection-9").is_none());
    // Neither selecting nor copying sent a key to the shell.
    assert_eq!(pty.sent(), Vec::<Vec<u8>>::new());
}

#[gpui_kit::test]
fn click_then_shift_click_and_select_all_include_history(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt;
    let (app, mut view) = setup_fulgur_with_root(cx);
    let (shell, mut pty) = open_shell(&app, &mut view);
    let lines = output(view.update(|_, cx| shell.read(cx).size().0));
    pty.output(&mut view, lines.join("\r\n").as_bytes());
    let at = grid(&mut view, &shell);
    wheel(&mut view, at(2., 1.), 500.);
    view.simulate_click(at(4., 0.), Modifiers::none());
    wheel(&mut view, at(2., 1.), -140.);
    view.simulate_click(
        at(6., 9.),
        Modifiers {
            shift: true,
            ..Modifiers::none()
        },
    );
    assert_eq!(copy(&mut view), lines[4..=146].join("\n"));

    let select_all = if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-shift-a"
    };
    view.simulate_keystrokes(select_all);
    assert_eq!(copy(&mut view), lines.join("\n"));
    assert_eq!(
        view.update(|_, cx| shell.read(cx).parser.screen().scrollback()),
        20
    );
    view.simulate_click(at(1., 2.), Modifiers::none());
    view.simulate_mouse_down(at(1., 2.), MouseButton::Right, Modifiers::none());
    view.simulate_mouse_up(at(1., 2.), MouseButton::Right, Modifiers::none());
    draw(&mut view);
    view.update(|window, cx| window.within("popup-menu").click(4usize, cx));
    draw(&mut view);
    assert_eq!(
        view.update(|_, cx| shell.read(cx).selected_text().map(str::to_owned)),
        Some(lines.join("\n"))
    );
    assert_eq!(pty.sent(), Vec::<Vec<u8>>::new());
}

#[gpui_kit::test]
fn edge_drag_scrolls_while_stationary_then_stops_on_reentry_and_release(cx: &mut TestAppContext) {
    let (app, mut view) = setup_fulgur_with_root(cx);
    let (shell, mut pty) = open_shell(&app, &mut view);
    let rows = view.update(|_, cx| shell.read(cx).size().0);
    let lines = output(rows);
    pty.output(&mut view, lines.join("\r\n").as_bytes());
    let at = grid(&mut view, &shell);
    let tick = |view: &mut VisualTestContext| {
        view.background_executor
            .advance_clock(Duration::from_millis(65));
        draw(view);
        view.update(|_, cx| shell.read(cx).parser.screen().scrollback())
    };
    view.simulate_mouse_down(at(5., 9.), MouseButton::Left, Modifiers::none());
    view.simulate_mouse_move(at(-2., 4.), MouseButton::Left, Modifiers::none());
    let first = tick(&mut view);
    assert!(first > 0);
    let next = tick(&mut view);
    assert!(next > first);
    view.simulate_mouse_move(at(3., 0.), MouseButton::Left, Modifiers::none());
    assert_eq!(tick(&mut view), next);
    let bottom = at(f32::from(rows) + 1., 4.);
    view.simulate_mouse_move(bottom, MouseButton::Left, Modifiers::none());
    let returned = tick(&mut view);
    assert!(returned < next);
    view.simulate_mouse_up(bottom, MouseButton::Left, Modifiers::none());
    assert_eq!(tick(&mut view), returned);
    assert_eq!(
        copy(&mut view),
        format!("\n{}", lines[166..lines.len() - returned].join("\n"))
    );
    assert_eq!(pty.sent(), Vec::<Vec<u8>>::new());
}

#[gpui_kit::test]
fn edge_drag_can_reverse_after_reaching_either_limit(cx: &mut TestAppContext) {
    let (app, mut view) = setup_fulgur_with_root(cx);
    let (shell, mut pty) = open_shell(&app, &mut view);
    let rows = view.update(|_, cx| shell.read(cx).size().0);
    let lines = output(rows);
    pty.output(&mut view, lines.join("\r\n").as_bytes());
    let at = grid(&mut view, &shell);
    let above = at(-12., 0.);
    let below = at(f32::from(rows) + 12., 0.);
    let scroll_to = |view: &mut VisualTestContext, position| {
        view.simulate_mouse_move(position, MouseButton::Left, Modifiers::none());
        view.background_executor
            .advance_clock(Duration::from_secs(1));
        draw(view);
        view.update(|_, cx| shell.read(cx).parser.screen().scrollback())
    };
    view.simulate_mouse_down(at(0., 0.), MouseButton::Left, Modifiers::none());
    assert_eq!(scroll_to(&mut view, above), 160);
    assert_eq!(copy(&mut view), format!("{}\n", lines[..160].join("\n")));
    assert_eq!(scroll_to(&mut view, below), 0);
    view.simulate_mouse_up(below, MouseButton::Left, Modifiers::none());
    assert_eq!(copy(&mut view), lines[160..].join("\n"));
}

#[gpui_kit::test]
fn visible_and_all_text_differ_after_the_window_narrows(cx: &mut TestAppContext) {
    let (app, mut view) = setup_fulgur_with_root(cx);
    let (shell, _pty) = open_shell(&app, &mut view);
    view.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.resize_to(2, 10);
            shell.apply(
                vec![ShellEvent::Output(b"abcde\r\nfghij\r\nklm\r\nend".to_vec())],
                cx,
            );
            shell.resize_to(2, 3);
            shell.scroll_lines(2, cx);
            shell.select_visible(cx);
            assert_eq!(shell.selected_text(), Some("abc\nfgh"));
            shell.select_all(cx);
            assert_eq!(shell.selected_text(), Some("abcde\nfghij\nklm\nend"));
            assert_eq!(shell.parser.screen().scrollback(), 2);
        });
    });
}

#[gpui_kit::test]
fn precise_scroll_accumulates_during_drag_and_reverses_at_the_anchor(cx: &mut TestAppContext) {
    let (app, mut view) = setup_fulgur_with_root(cx);
    let (shell, mut pty) = open_shell(&app, &mut view);
    let lines = output(view.update(|_, cx| shell.read(cx).size().0));
    pty.output(&mut view, lines.join("\r\n").as_bytes());
    let at = grid(&mut view, &shell);
    let height = view.debug_bounds("shell-cursor").unwrap().size.height;
    wheel(&mut view, at(4., 0.), 80.);
    view.simulate_mouse_down(at(4., 0.), MouseButton::Left, Modifiers::none());
    for _ in 0..2 {
        view.simulate_event(ScrollEvent {
            position: at(4., 0.),
            delta: ScrollDelta::Pixels(point(px(0.), height * 0.5)),
            ..Default::default()
        });
    }
    assert_eq!(copy(&mut view), format!("{}\n", lines[83]));
    wheel(&mut view, at(4., 9.), -60.);
    view.simulate_mouse_up(at(4., 9.), MouseButton::Left, Modifiers::none());
    assert_eq!(copy(&mut view), lines[84..=143].join("\n"));
    assert_eq!(pty.sent(), Vec::<Vec<u8>>::new());
}

#[gpui_kit::test]
fn output_scroll_keeps_selected_rows_but_replacing_selected_cells_clears_them(
    cx: &mut TestAppContext,
) {
    let (app, mut view) = setup_fulgur_with_root(cx);
    let (shell, _pty) = open_shell(&app, &mut view);
    view.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.resize_to(3, 6);
            shell.apply(vec![ShellEvent::Output(b"ab\r\ncd\r\nef".to_vec())], cx);
            shell.begin_selection(0, 0, cx);
            shell.extend_selection(2, 2, cx);
            shell.apply(vec![ShellEvent::Output(b"\r\ngh".to_vec())], cx);
            assert_eq!(shell.parser.screen().scrollback(), 1);
            shell.end_selection();
            assert_eq!(shell.selected_text(), Some("ab\ncd\nef"));
            shell.apply(vec![ShellEvent::Output(b"\r\nij".to_vec())], cx);
            assert_eq!(shell.parser.screen().scrollback(), 2);
            assert_eq!(shell.selected_text(), Some("ab\ncd\nef"));
            shell.scroll_lines(-2, cx);
            assert_eq!(shell.selection_columns(0), Some(0..2));
            assert!(shell.selection_columns(1).is_none());
            shell.apply(vec![ShellEvent::Output(b"\x1b[1;1HX".to_vec())], cx);
            assert!(shell.selected_text().is_none());
        });
    });
}

#[gpui_kit::test]
fn drag_captures_wheel_beyond_the_grid_and_stops_when_focus_moves(cx: &mut TestAppContext) {
    let (app, mut view) = setup_fulgur_with_root(cx);
    // GPUI dispatches focus changes only for an active window.
    view.update(|window, _| window.activate_window());
    let (shell, mut pty) = open_shell(&app, &mut view);
    assert!(
        view.update(
            |window, cx| window.is_window_active() && shell.read(cx).focus.is_focused(window)
        )
    );
    let lines = output(view.update(|_, cx| shell.read(cx).size().0));
    pty.output(&mut view, lines.join("\r\n").as_bytes());
    let at = grid(&mut view, &shell);
    view.simulate_mouse_down(at(1., 9.), MouseButton::Left, Modifiers::none());
    let above = at(-1.5, 20.);
    wheel(&mut view, above, 75.);
    assert_eq!(
        view.update(|_, cx| shell.read(cx).parser.screen().scrollback()),
        75
    );
    view.simulate_mouse_move(above, MouseButton::Left, Modifiers::none());
    view.update(|window, cx| window.focus(&app.read(cx).focus_handle.clone(), cx));
    draw(&mut view);
    view.background_executor
        .advance_clock(Duration::from_millis(200));
    draw(&mut view);
    view.update(|_, cx| {
        let shell = shell.read(cx);
        assert!(!shell.is_selecting());
        assert_eq!(shell.selected_text().unwrap(), lines[85..=161].join("\n"));
        assert_eq!(shell.parser.screen().scrollback(), 75);
    });
    view.simulate_mouse_down(at(1., 9.), MouseButton::Left, Modifiers::none());
    view.simulate_mouse_move(above, MouseButton::Left, Modifiers::none());
    view.deactivate_window();
    draw(&mut view);
    assert!(!view.update(|_, cx| shell.read(cx).is_selecting()));
}

#[gpui_kit::test]
fn selecting_on_the_alternate_screen_never_exposes_normal_history(cx: &mut TestAppContext) {
    let (app, mut view) = setup_fulgur_with_root(cx);
    let (shell, _pty) = open_shell(&app, &mut view);
    view.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.resize_to(2, 10);
            shell.apply(
                vec![ShellEvent::Output(b"one\r\ntwo\r\nthree".to_vec())],
                cx,
            );
            shell.select_all(cx);
            shell.apply(
                vec![ShellEvent::Output(b"\x1b[?1049h\x1b[Hother".to_vec())],
                cx,
            );
            assert!(shell.selected_text().is_none());
            shell.scroll_lines(10, cx);
            shell.select_all(cx);
            assert_eq!(shell.selected_text(), Some("other"));
            shell.apply(vec![ShellEvent::Output(b"\x1b[?1049l".to_vec())], cx);
            assert!(shell.selected_text().is_none());
            shell.select_all(cx);
            assert_eq!(shell.selected_text(), Some("one\ntwo\nthree"));
        });
    });
}

#[gpui_kit::test]
fn long_wide_text_can_wrap_while_the_grid_is_minimized(cx: &mut TestAppContext) {
    let (app, mut view) = setup_fulgur_with_root(cx);
    let (shell, _pty) = open_shell(&app, &mut view);
    view.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.resize_to(1, 1);
            let text = "한글자동줄바꿈";
            shell.apply(vec![ShellEvent::Output(text.as_bytes().to_vec())], cx);
            shell.select_all(cx);
            assert_eq!(shell.selected_text(), Some(text));
        });
    });
}
