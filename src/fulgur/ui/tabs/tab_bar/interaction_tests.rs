// Modified for Fun Editor. Original Fulgur license and notices apply.
//! Headless interaction tests for the tab bar.

use crate::fulgur::Fulgur;
use crate::fulgur::ui::tabs::tab::TabId;
use crate::fulgur::ui::tabs::tab_bar::TabBar;
use crate::fulgur::window_manager::WindowManager;
use crate::test_support::{
    open_fulgur_with_root, open_rendered_window, register_window_in_global_manager,
};
use gpui_kit::test::{ClickOptions, ScopedWindow, TestQueryExt, TestWindowExt};
use gpui_kit::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext};

/// Open `count` extra tabs and return every tab id in bar order.
///
/// ### Arguments
/// - `fulgur`: The Fulgur entity under test
/// - `visual_cx`: The visual test context driving the window
/// - `count`: How many tabs to add beyond the one the window starts with
///
/// ### Returns
/// - `Vec<TabId>`: The ids of all open tabs, left to right
fn open_tabs(
    fulgur: &Entity<Fulgur>,
    visual_cx: &mut VisualTestContext,
    count: usize,
) -> Vec<TabId> {
    let ids = visual_cx.update(|window, cx| {
        fulgur.update(cx, |this, cx| {
            for _ in 0..count {
                this.new_tab(window, cx);
            }
            this.tabs.iter().map(|tab| tab.read(cx).id()).collect()
        })
    });
    visual_cx.run_until_parked();
    ids
}

#[gpui_kit::test]
fn test_clicking_a_tab_activates_it(cx: &mut TestAppContext) {
    let (fulgur, _handle, mut visual_cx) = open_fulgur_with_root(cx);
    let tab_ids = open_tabs(&fulgur, &mut visual_cx, 2);
    let first = tab_ids[0];
    let last = *tab_ids.last().expect("expected at least one tab");

    let active = visual_cx.update(|_window, cx| fulgur.read(cx).active_tab_id);
    assert_eq!(active, Some(last), "a new tab becomes the active tab");

    visual_cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(("tab", first.0), cx);
    });
    visual_cx.run_until_parked();

    let active = visual_cx.update(|_window, cx| fulgur.read(cx).active_tab_id);
    assert_eq!(active, Some(first), "clicking a tab must activate it");
}

#[gpui_kit::test]
fn test_tab_reports_its_selected_state_to_accessibility(cx: &mut TestAppContext) {
    let (fulgur, _handle, mut visual_cx) = open_fulgur_with_root(cx);
    let tab_ids = open_tabs(&fulgur, &mut visual_cx, 1);
    let (first, second) = (tab_ids[0], tab_ids[1]);

    visual_cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(("tab", first.0)).selected(), Some(false));
        assert_eq!(window.find(("tab", second.0)).selected(), Some(true));
    });

    visual_cx.update(|window, cx| {
        window.click(("tab", first.0), cx);
    });
    visual_cx.run_until_parked();

    visual_cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find(("tab", first.0)).selected(),
            Some(true),
            "the clicked tab must report itself selected"
        );
        assert_eq!(window.find(("tab", second.0)).selected(), Some(false));
    });
}

#[gpui_kit::test]
fn test_clicking_the_close_button_closes_only_that_tab(cx: &mut TestAppContext) {
    let (fulgur, _handle, mut visual_cx) = open_fulgur_with_root(cx);
    let tab_ids = open_tabs(&fulgur, &mut visual_cx, 2);
    let middle = tab_ids[1];

    visual_cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(("close-tab", middle.0), cx);
    });
    visual_cx.run_until_parked();

    let remaining: Vec<TabId> = visual_cx.update(|_window, cx| {
        fulgur
            .read(cx)
            .tabs
            .iter()
            .map(|tab| tab.read(cx).id())
            .collect()
    });
    assert_eq!(remaining, vec![tab_ids[0], tab_ids[2]]);

    visual_cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find(("tab", middle.0)).is_none(),
            "the closed tab must leave the render tree"
        );
    });
}

#[gpui_kit::test]
fn test_dragging_a_tab_onto_another_reorders_the_bar(cx: &mut TestAppContext) {
    let (fulgur, _handle, mut visual_cx) = open_fulgur_with_root(cx);
    let tab_ids = open_tabs(&fulgur, &mut visual_cx, 2);
    let (first, last) = (tab_ids[0], tab_ids[2]);

    visual_cx.update(|window, cx| {
        window.render_frame(cx);
        window.drag_to(("tab", first.0), ("tab", last.0), cx);
    });
    visual_cx.run_until_parked();

    let order: Vec<TabId> = visual_cx.update(|_window, cx| {
        fulgur
            .read(cx)
            .tabs
            .iter()
            .map(|tab| tab.read(cx).id())
            .collect()
    });

    let moved_to = order
        .iter()
        .position(|id| *id == first)
        .expect("the dragged tab must still be open");
    assert!(
        moved_to > 0,
        "dragging the first tab towards the last must move it right, got {order:?}"
    );
    let mut sorted = order.clone();
    sorted.sort_unstable_by_key(|id| id.0);
    assert_eq!(
        sorted, tab_ids,
        "reordering must preserve exactly the tabs that were open"
    );
    assert!(
        order.contains(&last),
        "the drop target must survive the reorder"
    );
}

#[gpui_kit::test]
fn test_activating_a_tab_overrides_an_older_pending_scroll(cx: &mut TestAppContext) {
    let (fulgur, _handle, mut visual_cx) = open_fulgur_with_root(cx);
    let tab_ids = open_tabs(&fulgur, &mut visual_cx, 40);
    let first = tab_ids[0];
    let last_index = tab_ids.len() - 1;

    // As at startup: the restored tab's scroll is still pending when a file opened
    // from outside activates another tab.
    visual_cx.update(|window, cx| {
        fulgur.update(cx, |this, cx| {
            this.request_tab_scroll(first, cx);
            this.set_active_tab(last_index, window, cx);
        });
    });
    for _ in 0..3 {
        visual_cx.update(TestWindowExt::render_frame);
        visual_cx.run_until_parked();
    }

    let offset_x =
        visual_cx.update(|_window, cx| fulgur.read(cx).tab_bar.read(cx).scroll_handle.offset().x);
    assert!(
        offset_x < gpui_kit::px(0.),
        "the tab bar must scroll to the activated last tab, not the older pending one"
    );
}

/// Mark an open editor tab as an Explorer preview, as a single Explorer click does.
///
/// ### Arguments
/// - `fulgur`: The Fulgur entity under test
/// - `visual_cx`: The visual test context driving the window
/// - `id`: The editor tab to mark
fn mark_preview(fulgur: &Entity<Fulgur>, visual_cx: &mut VisualTestContext, id: TabId) {
    visual_cx.update(|_window, cx| {
        let tab = fulgur
            .read(cx)
            .tabs
            .iter()
            .find(|tab| tab.read(cx).id() == id)
            .cloned()
            .expect("the tab to mark must be open");
        tab.update(cx, |tab, cx| {
            tab.as_editor_mut()
                .expect("only editor tabs can be previews")
                .explorer_preview = true;
            cx.notify();
        });
    });
    visual_cx.run_until_parked();
}

/// Whether the tab is still an Explorer preview; `None` once it is closed.
///
/// ### Arguments
/// - `fulgur`: The Fulgur entity under test
/// - `visual_cx`: The visual test context driving the window
/// - `id`: The tab to inspect
///
/// ### Returns
/// - `Option<bool>`: The preview flag of the open editor tab
fn preview_state(
    fulgur: &Entity<Fulgur>,
    visual_cx: &mut VisualTestContext,
    id: TabId,
) -> Option<bool> {
    visual_cx.update(|_window, cx| {
        fulgur.read(cx).tabs.iter().find_map(|tab| {
            let tab = tab.read(cx);
            (tab.id() == id).then(|| tab.as_editor().is_some_and(|e| e.explorer_preview))
        })
    })
}

#[gpui_kit::test]
fn test_single_click_on_a_preview_tab_activates_it_and_keeps_it_temporary(cx: &mut TestAppContext) {
    let (fulgur, _handle, mut visual_cx) = open_fulgur_with_root(cx);
    let tab_ids = open_tabs(&fulgur, &mut visual_cx, 1);
    let (preview, regular) = (tab_ids[0], tab_ids[1]);
    mark_preview(&fulgur, &mut visual_cx, preview);

    visual_cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find(("tab", preview.0)).description(),
            Some(TabBar::preview_tab_description()),
            "assistive technology must hear that the tab is temporary and how to keep it"
        );
        assert_eq!(window.find(("tab", regular.0)).description(), None);
        window.click(("tab", preview.0), cx);
    });
    visual_cx.run_until_parked();

    let active = visual_cx.update(|_window, cx| fulgur.read(cx).active_tab_id);
    assert_eq!(
        active,
        Some(preview),
        "a single click activates the preview"
    );
    assert_eq!(
        preview_state(&fulgur, &mut visual_cx, preview),
        Some(true),
        "a single click must not keep the preview"
    );
}

#[gpui_kit::test]
fn test_double_clicking_a_preview_tab_header_keeps_it_open(cx: &mut TestAppContext) {
    let (fulgur, _handle, mut visual_cx) = open_fulgur_with_root(cx);
    let tab_ids = open_tabs(&fulgur, &mut visual_cx, 1);
    let (preview, regular) = (tab_ids[0], tab_ids[1]);
    mark_preview(&fulgur, &mut visual_cx, preview);

    // The preview starts in the background, so the double click must also activate it.
    visual_cx.update(|window, cx| {
        window.render_frame(cx);
        window.double_click(("tab", preview.0), cx);
    });
    visual_cx.run_until_parked();

    let active = visual_cx.update(|_window, cx| fulgur.read(cx).active_tab_id);
    assert_eq!(active, Some(preview));
    assert_eq!(preview_state(&fulgur, &mut visual_cx, preview), Some(false));
    assert_eq!(preview_state(&fulgur, &mut visual_cx, regular), Some(false));
    visual_cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find(("tab", preview.0)).description(),
            None,
            "a kept tab must stop announcing itself as temporary"
        );
        assert_eq!(window.find(("tab", preview.0)).selected(), Some(true));
    });
}

#[gpui_kit::test]
fn test_keep_open_menu_item_keeps_only_a_preview_tab(cx: &mut TestAppContext) {
    let (fulgur, _handle, mut visual_cx) = open_fulgur_with_root(cx);
    let tab_ids = open_tabs(&fulgur, &mut visual_cx, 1);
    let (preview, regular) = (tab_ids[0], tab_ids[1]);
    mark_preview(&fulgur, &mut visual_cx, preview);

    visual_cx.update(|window, cx| {
        window.right_click(("tab", regular.0), cx);
    });
    visual_cx.run_until_parked();
    visual_cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .try_find_by_label(TabBar::keep_open_label())
                .is_none(),
            "a regular tab has nothing to keep"
        );
    });
    visual_cx.simulate_keystrokes("escape");
    visual_cx.run_until_parked();

    visual_cx.update(|window, cx| {
        window.right_click(("tab", preview.0), cx);
    });
    visual_cx.run_until_parked();
    let item = visual_cx.update(|window, cx| {
        window.render_frame(cx);
        window.find_by_label(TabBar::keep_open_label())
    });
    visual_cx.simulate_click(item.bounds().center(), Modifiers::none());
    visual_cx.run_until_parked();

    assert_eq!(preview_state(&fulgur, &mut visual_cx, preview), Some(false));
    let active = visual_cx.update(|_window, cx| fulgur.read(cx).active_tab_id);
    assert_eq!(
        active,
        Some(regular),
        "keeping from the menu does not switch tabs"
    );
}

#[gpui_kit::test]
fn test_middle_click_and_close_button_close_preview_tabs(cx: &mut TestAppContext) {
    let (fulgur, _handle, mut visual_cx) = open_fulgur_with_root(cx);
    let tab_ids = open_tabs(&fulgur, &mut visual_cx, 2);
    let (first, middle, last) = (tab_ids[0], tab_ids[1], tab_ids[2]);
    mark_preview(&fulgur, &mut visual_cx, middle);

    visual_cx.update(|window, cx| {
        window.render_frame(cx);
        window.click_with_options(
            ("tab", middle.0),
            ClickOptions::new().with_button(MouseButton::Middle),
            cx,
        );
    });
    visual_cx.run_until_parked();
    assert_eq!(
        preview_state(&fulgur, &mut visual_cx, middle),
        None,
        "a middle click closes the preview tab"
    );

    mark_preview(&fulgur, &mut visual_cx, first);
    visual_cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(("close-tab", first.0), cx);
    });
    visual_cx.run_until_parked();

    let remaining: Vec<TabId> = visual_cx.update(|_window, cx| {
        fulgur
            .read(cx)
            .tabs
            .iter()
            .map(|tab| tab.read(cx).id())
            .collect()
    });
    assert_eq!(
        remaining,
        vec![last],
        "the close button closes only the preview tab"
    );
    assert_eq!(preview_state(&fulgur, &mut visual_cx, last), Some(false));
}

#[gpui_kit::test]
fn test_explorer_preview_is_kept_by_double_clicking_its_tab_header(cx: &mut TestAppContext) {
    let fixture = tempfile::tempdir().expect("failed to create the fixture folder");
    std::fs::write(fixture.path().join("notes.txt"), "notes").expect("failed to write fixture");
    let (fulgur, _handle, mut visual_cx) = open_fulgur_with_root(cx);
    visual_cx.update(|window, cx| {
        fulgur.update(cx, |this, cx| {
            this.add_local_root(fixture.path().to_owned(), window, cx);
        });
    });
    visual_cx.run_until_parked();
    visual_cx.update(|window, cx| window.draw(cx).clear(cx));

    let row = visual_cx
        .debug_bounds("workspace-row-1")
        .expect("the fixture file must be listed");
    visual_cx.simulate_click(row.center(), Modifiers::none());
    visual_cx.run_until_parked();

    let preview = visual_cx.update(|window, cx| {
        let app = fulgur.read(cx);
        let tab = app
            .get_active_editor_tab(cx)
            .expect("a single click previews the file");
        assert!(tab.explorer_preview);
        assert_eq!(
            app.settings.get_recent_files(),
            Vec::<std::path::PathBuf>::new()
        );
        assert!(
            app.build_window_state(cx, window, crate::fulgur::state::SnapshotKind::Background)
                .tabs
                .is_empty(),
            "a preview is not restored with the session"
        );
        tab.id
    });

    visual_cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find(("tab", preview.0)).description(),
            Some(TabBar::preview_tab_description())
        );
        window.double_click(("tab", preview.0), cx);
    });
    visual_cx.run_until_parked();

    assert_eq!(preview_state(&fulgur, &mut visual_cx, preview), Some(false));
    visual_cx.update(|window, cx| {
        assert_eq!(
            fulgur.read(cx).settings.get_recent_files(),
            [fixture.path().join("notes.txt").canonicalize().unwrap()]
        );
        assert_eq!(
            fulgur
                .read(cx)
                .build_window_state(cx, window, crate::fulgur::state::SnapshotKind::Background)
                .tabs
                .len(),
            1,
            "a kept tab is restored with the session"
        );
    });
}

#[gpui_kit::test]
fn test_new_shell_button_sits_beside_new_tab(cx: &mut TestAppContext) {
    let (_fulgur, _handle, mut visual_cx) = open_fulgur_with_root(cx);

    visual_cx.update(|window, cx| {
        window.render_frame(cx);
        let new_tab = window.find("new-tab");
        let new_shell = window.find_by_label(TabBar::new_shell_label());
        assert_eq!(new_shell.path(), window.find("new-shell").path());
        assert!(
            new_shell.bounds().left() >= new_tab.bounds().right() - gpui_kit::px(1.),
            "New Shell must follow the New Tab button"
        );
    });
}

#[gpui_kit::test]
fn test_local_shell_tab_is_labelled_local_and_offers_no_reconnect(cx: &mut TestAppContext) {
    use crate::fulgur::sync::ssh::shell::ShellConnection;
    use crate::fulgur::tab::Tab;
    use crate::fulgur::ui::tabs::shell_tab::{ShellKind, ShellTab};

    let (fulgur, _handle, mut visual_cx) = open_fulgur_with_root(cx);
    let (connection, _events, _commands) = ShellConnection::fixture();
    let tab_id = visual_cx.update(|window, cx| {
        fulgur.update(cx, |this, cx| {
            let id = this.allocate_tab_id();
            let tab = ShellTab::new_local(id, "zsh".into(), connection, 2000, cx);
            this.place_editor_tab_reusing_scratch(Tab::Shell(tab), window, cx);
            this.focus_active_tab(window, cx);
            id
        })
    });
    visual_cx.run_until_parked();

    visual_cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find(("tab", tab_id.0)).description(),
            Some(ShellKind::Local.tab_hint())
        );
    });

    for tab_header in [true, false] {
        visual_cx.update(TestWindowExt::render_frame);
        if tab_header {
            visual_cx.update(|window, cx| window.right_click(("tab", tab_id.0), cx));
        } else {
            let position = visual_cx.debug_bounds("shell-grid").unwrap().center();
            visual_cx.simulate_mouse_down(position, MouseButton::Right, Modifiers::none());
            visual_cx.simulate_mouse_up(position, MouseButton::Right, Modifiers::none());
        }
        visual_cx.run_until_parked();
        visual_cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(
                window
                    .try_find_by_label(TabBar::reconnect_label())
                    .is_none(),
                "a local shell has no server to reconnect to"
            );
        });
        visual_cx.simulate_keystrokes("escape");
        visual_cx.run_until_parked();
    }
}

/// Find the index of the menu item carrying `label` inside a scope.
///
/// ### Arguments
/// - `scope`: The scoped window holding exactly one open menu
/// - `label`: The accessibility label of the wanted item
///
/// ### Returns
/// - `usize`: The item's element id
fn menu_item_index(scope: &ScopedWindow<'_>, label: &str) -> usize {
    (0..MAX_MENU_ITEMS)
        .find(|index| {
            scope
                .try_find(*index)
                .is_some_and(|item| item.label() == Some(label))
        })
        .unwrap_or_else(|| panic!("no menu item labelled {label:?}"))
}

/// Upper bound on the items a context menu holds, used when scanning it by label.
const MAX_MENU_ITEMS: usize = 32;

#[gpui_kit::test]
fn test_send_to_moves_the_tab_into_the_other_window(cx: &mut TestAppContext) {
    let (source, source_handle, mut source_cx) = open_fulgur_with_root(cx);
    register_window_in_global_manager(cx, source_handle.window_id(), &source);
    let (target, target_handle, mut target_cx) = open_rendered_window(cx);
    register_window_in_global_manager(cx, target_handle.window_id(), &target);
    let target_name = cx.update(|cx| {
        cx.global::<WindowManager>()
            .get_window_name(target_handle.window_id())
            .expect("the target window must be named")
            .to_string()
    });

    let tab_ids = open_tabs(&source, &mut source_cx, 1);
    let sent = tab_ids[1];
    source_cx.update(|window, cx| {
        let content = source
            .read(cx)
            .get_active_editor_tab(cx)
            .expect("expected an active editor tab")
            .content
            .clone();
        content.update(cx, |content, cx| content.set_value("sent text", window, cx));
    });
    source_cx.run_until_parked();

    source_cx.update(|window, cx| {
        window.render_frame(cx);
        window.right_click(("tab", sent.0), cx);
    });
    source_cx.run_until_parked();
    source_cx.update(|window, cx| {
        window.render_frame(cx);
        let mut menu = window.within(("tab", sent.0));
        let send_to = menu_item_index(&menu, "Send to...");
        menu.hover(send_to, cx);
    });
    source_cx.run_until_parked();
    source_cx.update(|window, cx| {
        window.render_frame(cx);
        let mut submenu = window.within("submenu");
        let destination = menu_item_index(&submenu, &format!("Window {target_name}"));
        submenu.click(destination, cx);
    });
    source_cx.run_until_parked();
    target_cx.update(TestWindowExt::render_frame);
    source_cx.update(TestWindowExt::render_frame);
    target_cx.run_until_parked();
    source_cx.run_until_parked();

    let source_ids: Vec<TabId> = source_cx.update(|_window, cx| {
        source
            .read(cx)
            .tabs
            .iter()
            .map(|tab| tab.read(cx).id())
            .collect()
    });
    assert_eq!(
        source_ids,
        vec![tab_ids[0]],
        "the sent tab must leave the source window"
    );
    let received = target_cx.update(|_window, cx| {
        let target = target.read(cx);
        (
            target.tabs.len(),
            target
                .get_active_editor_tab(cx)
                .map(|tab| tab.content.read(cx).value().to_string()),
        )
    });
    assert_eq!(
        received,
        (2, Some("sent text".to_string())),
        "the target window must gain the tab, with its buffer, as its active tab"
    );
}
