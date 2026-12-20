// Modified for Funiz Editor. Original Fulgur license and notices apply.
use crate::fulgur::editor_tab::replace_editor_text;
use crate::fulgur::languages::supported_languages::SupportedLanguage;
use crate::fulgur::settings::{MarkdownPreviewMode, SettingsWriter};
use crate::fulgur::shared_state::SharedAppState;
use crate::test_support::{open_rendered_window, setup_test_globals_with};
use gpui_kit::component::{Theme, scroll::ScrollbarMode};
use gpui_kit::{
    BorrowAppContext, Modifiers, MouseButton, ScrollDelta, ScrollEvent, ScrollSource,
    TestAppContext, TouchPhase, VisualTestContext, point, px,
};

#[gpui_kit::test]
fn split_scroll_follows_either_pane_only_while_linked(cx: &mut TestAppContext) {
    setup_test_globals_with(cx, |settings| {
        settings.app_settings.scrollbar_show = Some(ScrollbarMode::Always);
        settings.editor_settings.markdown_settings.preview_mode = MarkdownPreviewMode::Panel;
        settings.editor_settings.soft_wrap = true;
        settings.editor_settings.markdown_settings.sync_scroll = true;
    });
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| {
        Theme::set_scrollbar_mode(ScrollbarMode::Always, cx);
        cx.update_global::<SharedAppState, _>(|shared, _| {
            shared.settings_writer = SettingsWriter::with_path(dir.path().join("settings.json"));
        });
    });
    let (app, _, mut view) = open_rendered_window(cx);
    let content = view.update(|window, cx| {
        app.update(cx, |app, cx| {
            let paragraph = "A long paragraph in a narrow split pane. ".repeat(6);
            let source = (0..64)
                .map(|i| format!("## Section {i}\n\n{paragraph}\n"))
                .collect::<Vec<_>>()
                .join("\n");
            let content = app
                .update_active_editor_tab(cx, |tab, cx| {
                    tab.show_markdown_preview = true;
                    tab.language = SupportedLanguage::Markdown;
                    tab.content.update(cx, |editor, cx| {
                        replace_editor_text(editor, &source, window, cx);
                    });
                    tab.content.clone()
                })
                .unwrap();
            cx.notify();
            content
        })
    });
    view.run_until_parked();
    let (editor_bounds, list) = cx.update(|cx| {
        let preview = app
            .read(cx)
            .markdown_panel_preview
            .as_ref()
            .unwrap()
            .read(cx);
        (
            content.read(cx).input_bounds(),
            preview.view_state().read(cx).list_state().clone(),
        )
    });
    let editor_center = editor_bounds.center();
    let preview_center = list.viewport_bounds().center();
    assert!(list.max_offset_for_scrollbar().y > px(0.));
    let pixels = |dy| ScrollDelta::Pixels(point(px(0.), px(dy)));
    let scroll = |view: &mut VisualTestContext, position, delta| {
        view.simulate_event(ScrollEvent {
            position,
            delta,
            modifiers: Modifiers::none(),
            touch_phase: TouchPhase::Moved,
            source: ScrollSource::Pointer,
        });
        view.run_until_parked();
    };
    let offsets = |view: &mut VisualTestContext| {
        view.update(|_, cx| {
            (
                content.read(cx).scroll_offset().y,
                list.scroll_px_offset_for_scrollbar().y,
            )
        })
    };
    let toggle = |view: &mut VisualTestContext| {
        let button = view.debug_bounds("markdown-sync-scroll").unwrap();
        view.simulate_click(button.center(), Modifiers::none());
        view.run_until_parked();
    };

    let drag_thumb = |view: &mut VisualTestContext, thumb| {
        let dragged = thumb + point(px(0.), px(90.));
        view.simulate_mouse_move(thumb, None, Modifiers::none());
        view.simulate_mouse_down(thumb, MouseButton::Left, Modifiers::none());
        view.simulate_mouse_move(dragged, MouseButton::Left, Modifiers::none());
        view.simulate_mouse_up(dragged, MouseButton::Left, Modifiers::none());
        view.run_until_parked();
    };
    // The preview scrollbar is in the horizontal padding outside the list viewport.
    let preview_bounds = list.viewport_bounds();
    drag_thumb(
        &mut view,
        point(
            preview_bounds.right() + px(3.),
            preview_bounds.top() + px(8.),
        ),
    );
    let after_drag = offsets(&mut view);
    assert!(
        after_drag.1 < px(-1.),
        "preview scrollbar did not move: {after_drag:?}"
    );
    assert!(
        after_drag.0 < px(-1.),
        "editor did not follow preview scrollbar: {after_drag:?}"
    );

    let start = offsets(&mut view);
    scroll(&mut view, editor_center, ScrollDelta::Lines(point(0., -3.)));
    let forward = offsets(&mut view);
    assert!(forward.0 < start.0, "editor did not scroll: {forward:?}");
    assert!(forward.1 < start.1, "preview did not follow: {forward:?}");
    scroll(&mut view, preview_center, pixels(-160.));
    let reverse = offsets(&mut view);
    assert!(
        reverse.1 < forward.1 && reverse.0 < forward.0,
        "editor did not follow: {forward:?} → {reverse:?}"
    );

    toggle(&mut view);
    let unlinked = offsets(&mut view);
    scroll(&mut view, editor_center, pixels(-400.));
    let independent = offsets(&mut view);
    assert!(independent.0 < unlinked.0);
    assert_eq!(independent.1, unlinked.1);
    scroll(&mut view, preview_center, pixels(100.));
    let preview_only = offsets(&mut view);
    assert_eq!(preview_only.0, independent.0);
    assert!(preview_only.1 > independent.1);

    toggle(&mut view);
    let relinked = offsets(&mut view);
    assert_eq!(relinked.0, preview_only.0);
    assert!(
        relinked.1 < preview_only.1,
        "enabling sync should align the preview to the editor"
    );

    scroll(&mut view, preview_center, pixels(-100_000.));
    let bottom = offsets(&mut view);
    assert!((bottom.1 + list.max_offset_for_scrollbar().y).abs() <= px(1.));
    let preview_at_editor_fraction = bottom.1 * (relinked.0 / bottom.0);
    assert!(
        (relinked.1 - preview_at_editor_fraction).abs() <= px(2.),
        "enabling sync should preserve relative progress through the wrapped document"
    );
    scroll(&mut view, editor_center, pixels(-100_000.));
    assert!(
        (offsets(&mut view).0 - bottom.0).abs() <= px(1.),
        "scrolling the preview to the end should also reach the end of the wrapped source"
    );
    scroll(&mut view, editor_center, pixels(100_000.));
    assert_eq!(offsets(&mut view), (px(0.), px(0.)));
    drag_thumb(
        &mut view,
        point(editor_bounds.right() - px(6.), editor_bounds.top() + px(8.)),
    );
    let after_drag = offsets(&mut view);
    assert!(
        after_drag.0 < px(-1.),
        "editor scrollbar did not move: {after_drag:?}"
    );
    assert!(
        after_drag.1 < px(-1.),
        "preview did not follow editor scrollbar: {after_drag:?}"
    );

    view.simulate_click(editor_center, Modifiers::none());
    let before_key = offsets(&mut view);
    view.simulate_keystrokes("pagedown");
    view.run_until_parked();
    let after_key = offsets(&mut view);
    assert!(
        after_key.0 < before_key.0 && after_key.1 < before_key.1,
        "preview did not follow Page Down: {before_key:?} → {after_key:?}"
    );

    let set_split = |view: &mut VisualTestContext, visible| {
        view.update(|_, cx| {
            app.update(cx, |app, cx| {
                app.update_active_editor_tab(cx, |tab, _| tab.show_markdown_preview = visible);
                cx.notify();
            });
        });
        view.run_until_parked();
    };
    set_split(&mut view, false);
    assert!(view.debug_bounds("markdown-sync-scroll").is_none());
    let hidden_offset = list.scroll_px_offset_for_scrollbar().y;
    let source_center = view.update(|_, cx| content.read(cx).input_bounds().center());
    scroll(&mut view, source_center, pixels(-160.));
    assert_eq!(list.scroll_px_offset_for_scrollbar().y, hidden_offset);
    set_split(&mut view, true);
    let reopened = cx.update(|cx| {
        let preview = app
            .read(cx)
            .markdown_panel_preview
            .as_ref()
            .unwrap()
            .read(cx);
        preview
            .view_state()
            .read(cx)
            .list_state()
            .scroll_px_offset_for_scrollbar()
            .y
    });
    assert!(
        reopened < px(-1.),
        "reopening split should follow the source"
    );
}
