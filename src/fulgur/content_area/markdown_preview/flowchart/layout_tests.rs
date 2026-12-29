//! Inline reading-size layout and enlarged-view presets for dense diagrams.
use crate::fulgur::content_area::document_bar::Mode;
use crate::fulgur::editor_tab::replace_editor_text;
use crate::fulgur::languages::supported_languages::SupportedLanguage;
use crate::test_support::{open_rendered_window, setup_test_globals_with};
use gpui_kit::{
    Bounds, Modifiers, Pixels, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point,
    px, size,
};
use std::fmt::Write as _;

fn bounds(view: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    view.debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"))
}

fn click(view: &mut VisualTestContext, selector: &'static str) {
    let target = bounds(view, selector);
    view.simulate_click(target.center(), Modifiers::none());
    view.run_until_parked();
}

fn swipe(view: &mut VisualTestContext, at: Bounds<Pixels>, dx: f32, dy: f32) {
    view.simulate_event(ScrollEvent {
        position: at.center(),
        delta: ScrollDelta::Pixels(point(px(dx), px(dy))),
        ..Default::default()
    });
    view.run_until_parked();
}

fn sequence(participants: usize) -> String {
    let mut source = String::from("~~~mermaid\nsequenceDiagram\n");
    for i in 0..participants {
        _ = writeln!(source, "participant P{i} as 참가자 {i}");
    }
    for i in 1..participants {
        _ = writeln!(source, "P{}->>P{i}: 메시지 {i}", i - 1);
    }
    source.push_str("~~~");
    source
}

#[gpui_kit::test]
fn dense_diagrams_keep_reading_size_and_scroll_sideways(cx: &mut TestAppContext) {
    setup_test_globals_with(cx, |_| {});
    let (fulgur, _, mut view) = open_rendered_window(cx);
    let tab_id = view.update(|_, cx| {
        fulgur.update(cx, |app, cx| {
            app.update_active_editor_tab(cx, |tab, _| {
                tab.language = SupportedLanguage::Markdown;
            });
            app.get_active_editor_tab(cx).unwrap().id
        })
    });
    let show = |view: &mut VisualTestContext, source: &str, mode: Mode, width: f32| {
        view.update(|window, cx| {
            fulgur.update(cx, |app, cx| {
                app.update_active_editor_tab(cx, |tab, cx| {
                    tab.content.update(cx, |editor, cx| {
                        replace_editor_text(editor, source, window, cx);
                    });
                });
                app.markdown_modes.insert(tab_id, mode);
                cx.notify();
            });
        });
        view.simulate_resize(size(px(width), px(900.)));
        view.run_until_parked();
        view.background_executor
            .advance_clock(std::time::Duration::from_millis(60));
        view.run_until_parked();
    };

    // A compact sequence fits the full preview at its intrinsic size.
    let compact = sequence(2);
    show(&mut view, &compact, Mode::Preview, 1400.);
    let strip = bounds(&mut view, "markdown-flowchart-scroll");
    let intrinsic = bounds(&mut view, "markdown-flowchart-image");
    let panel = bounds(&mut view, "markdown-flowchart-panel");
    assert!(intrinsic.size.width <= strip.size.width + px(1.));
    assert!((intrinsic.center().x - panel.center().x).abs() <= px(1.));

    // In a narrow split column it stops shrinking at its reading scale and
    // keeps its aspect ratio instead of fitting the column.
    show(&mut view, &compact, Mode::Split, 500.);
    let strip = bounds(&mut view, "markdown-flowchart-scroll");
    let readable = bounds(&mut view, "markdown-flowchart-image");
    assert!(readable.size.width > strip.size.width);
    assert!((readable.size.width - intrinsic.size.width * 0.75).abs() <= px(1.));
    assert!(
        (readable.size.height - intrinsic.size.height * 0.75).abs() <= px(1.),
        "{readable:?} from {intrinsic:?}"
    );

    // The reading-size floor belongs to the 100% layout, so document zoom
    // must scale it too, even when the diagram already overflows.
    click(&mut view, "document-zoom-in");
    let enlarged = bounds(&mut view, "markdown-flowchart-image");
    assert!((enlarged.size.width - readable.size.width * 1.1).abs() <= px(1.));
    assert!((enlarged.size.height - readable.size.height * 1.1).abs() <= px(1.));
    click(&mut view, "document-zoom-reset");
    assert_eq!(
        bounds(&mut view, "markdown-flowchart-image").size,
        readable.size
    );

    // A sideways swipe scrolls the diagram; a vertical one leaves it for the page.
    let wide = sequence(9);
    show(&mut view, &wide, Mode::Split, 500.);
    let strip = bounds(&mut view, "markdown-flowchart-scroll");
    let start = bounds(&mut view, "markdown-flowchart-image");
    assert!(start.size.width > strip.size.width);
    assert!(start.left() >= strip.left() - px(1.));
    swipe(&mut view, strip, -120., 0.);
    let scrolled = bounds(&mut view, "markdown-flowchart-image");
    assert_eq!(scrolled.origin.x, start.origin.x - px(120.));
    swipe(&mut view, strip, 0., -120.);
    assert_eq!(
        bounds(&mut view, "markdown-flowchart-image").origin.x,
        scrolled.origin.x
    );

    // The enlarged view opens at reading size from the first participant, and
    // the fit and reading presets switch between the whole diagram and that.
    click(&mut view, "markdown-flowchart-enlarge");
    let viewport = bounds(&mut view, "flowchart-viewport");
    let reading = bounds(&mut view, "flowchart-detail-image");
    assert!(reading.size.width > viewport.size.width);
    assert!((reading.left() - viewport.left()).abs() <= px(1.));
    click(&mut view, "flowchart-fit");
    let fitted = bounds(&mut view, "flowchart-detail-image");
    assert!(fitted.size.width <= viewport.size.width + px(1.));
    assert!(fitted.size.height <= viewport.size.height + px(1.));
    assert!((fitted.center() - viewport.center()).magnitude() <= 2.);
    click(&mut view, "flowchart-reading-size");
    assert_eq!(bounds(&mut view, "flowchart-detail-image"), reading);
}
