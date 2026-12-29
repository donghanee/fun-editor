// Modified for Fun Editor. Original Fulgur license and notices apply.
mod scroll_sync;

use crate::fulgur::editor_tab::replace_editor_text;
use crate::fulgur::languages::supported_languages::SupportedLanguage;
use crate::fulgur::settings::MarkdownPreviewMode;
use crate::fulgur::shared_state::SharedAppState;
use crate::test_support::{open_rendered_window, open_test_window_with, setup_test_globals_with};
use core::prelude::v1::test;
use gpui_kit::base::text::TextView;
use gpui_kit::component::text::{FrontmatterPlugin, MarkdownExtensions, TextViewState};
use gpui_kit::http_client::{AsyncBody, FakeHttpClient, Response};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AppContext, BorrowAppContext, Render, TestAppContext, VisualTestContext, WindowOptions,
};
use gpui_kit::{Context, Entity, IntoElement, Window};
use std::sync::{Arc, Mutex};

/// Verify the real preview renderer blocks network requests until opted in.
///
/// ### Arguments
/// - `mode`: The preview presentation to exercise.
/// - `cx`: The test application context.
fn check_remote_image_permission(mode: &MarkdownPreviewMode, cx: &mut TestAppContext) {
    let urls = [
        "https://example.com/pixel.png",
        "http://127.0.0.1/local.png",
        "http://192.168.1.1/lan.png",
    ];
    let requests = Arc::new(Mutex::new(Vec::new()));
    let captured = requests.clone();
    cx.update(|cx| {
        cx.set_http_client(FakeHttpClient::create(move |req| {
            captured.lock().unwrap().push(req.uri().to_string());
            async {
                Ok(Response::builder()
                    .status(404)
                    .body(AsyncBody::default())
                    .unwrap())
            }
        }));
    });
    setup_test_globals_with(cx, |settings| {
        settings.editor_settings.markdown_settings.preview_mode = mode.clone();
    });
    let (fulgur, _, mut visual_cx) = open_rendered_window(cx);
    let source = format!(
        "![tracking]({0})\n\n![local]({1})\n\n![reference][ref]\n\n[ref]: {1}\n\n<img src=\"{2}\">",
        urls[0], urls[1], urls[2]
    );
    let content = visual_cx.update(|window, cx| {
        fulgur.update(cx, |this, cx| {
            this.update_active_editor_tab(cx, |editor, cx| {
                editor.language = SupportedLanguage::Markdown;
                editor.show_markdown_preview = true;
                editor.content.update(cx, |content, cx| {
                    replace_editor_text(content, &source, window, cx);
                });
            });
            let content = this
                .get_active_editor_tab(cx)
                .expect("source editor")
                .content
                .clone();
            if *mode == MarkdownPreviewMode::DedicatedTab {
                this.open_markdown_preview_tab(window, cx);
            }
            cx.notify();
            content
        })
    });
    visual_cx.run_until_parked();
    assert!(
        requests.lock().unwrap().is_empty(),
        "preview fetched a blocked image"
    );

    // Exercise the same global settings observer used by every window,
    // without persisting test settings to the user's configuration.
    visual_cx.update(|_window, cx| {
        cx.update_global::<SharedAppState, _>(|shared, _| {
            shared
                .settings
                .editor_settings
                .markdown_settings
                .load_remote_images = true;
        });
    });
    visual_cx.run_until_parked();
    {
        let fetched = requests.lock().unwrap();
        for url in urls {
            assert!(
                fetched.iter().any(|request| request == url),
                "missing opted-in request for {url}: {fetched:?}"
            );
        }
    }
    requests.lock().unwrap().clear();
    visual_cx.update(|_window, cx| {
        cx.update_global::<SharedAppState, _>(|shared, _| {
            shared
                .settings
                .editor_settings
                .markdown_settings
                .load_remote_images = false;
        });
    });
    visual_cx.run_until_parked();
    visual_cx.update(|window, cx| {
        content.update(cx, |content, cx| {
            replace_editor_text(content, &source.replace(".png", "-new.png"), window, cx);
        });
    });
    visual_cx.run_until_parked();
    assert!(
        requests.lock().unwrap().is_empty(),
        "preview fetched an image after permission was revoked"
    );
}

#[gpui_kit::test]
fn preview_tab_requires_remote_image_permission(cx: &mut TestAppContext) {
    check_remote_image_permission(&MarkdownPreviewMode::DedicatedTab, cx);
}

#[gpui_kit::test]
fn preview_panel_requires_remote_image_permission(cx: &mut TestAppContext) {
    check_remote_image_permission(&MarkdownPreviewMode::Panel, cx);
}

/// Verify that select-all in the real preview copies the Markdown source.
///
/// ### Arguments
/// - `mode`: The preview presentation to exercise.
/// - `cx`: The test application context.
fn check_select_all_copies_the_source(mode: &MarkdownPreviewMode, cx: &mut TestAppContext) {
    setup_test_globals_with(cx, |settings| {
        settings.editor_settings.markdown_settings.preview_mode = mode.clone();
    });
    let (fulgur, _, mut visual_cx) = open_rendered_window(cx);
    let source = "# Title\n\nSome **bold** and `code` text.\n";
    visual_cx.update(|window, cx| {
        fulgur.update(cx, |this, cx| {
            this.update_active_editor_tab(cx, |editor, cx| {
                editor.language = SupportedLanguage::Markdown;
                editor.show_markdown_preview = true;
                editor.content.update(cx, |content, cx| {
                    replace_editor_text(content, source, window, cx);
                });
            });
            if *mode == MarkdownPreviewMode::DedicatedTab {
                this.open_markdown_preview_tab(window, cx);
            }
            cx.notify();
        });
    });
    visual_cx.run_until_parked();

    let state = visual_cx.update(|_window, cx| {
        fulgur
            .read(cx)
            .active_markdown_preview_state(cx)
            .expect("expected a visible preview")
    });
    let copied = visual_cx.update(|_window, cx| {
        state.update(cx, |state, cx| {
            state.select_all(cx);
            state.selected_text()
        })
    });
    assert_eq!(copied, source, "copy flattened the Markdown");
}

#[gpui_kit::test]
fn preview_tab_select_all_copies_the_source(cx: &mut TestAppContext) {
    check_select_all_copies_the_source(&MarkdownPreviewMode::DedicatedTab, cx);
}

#[gpui_kit::test]
fn preview_panel_select_all_copies_the_source(cx: &mut TestAppContext) {
    check_select_all_copies_the_source(&MarkdownPreviewMode::Panel, cx);
}

/// A window root holding nothing but the preview under test.
struct PreviewView {
    state: Entity<TextViewState>,
    frontmatter: bool,
}

impl Render for PreviewView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        TextView::new(&self.state)
            .selectable(true)
            .when(self.frontmatter, |view| {
                view.markdown_extensions(
                    MarkdownExtensions::default()
                        .frontmatter()
                        .plugin(FrontmatterPlugin::new()),
                )
            })
    }
}

/// Draw `source` as a Markdown preview and return its rendered plain text.
///
/// ### Arguments
/// - `source`: The raw Markdown to render
/// - `frontmatter`: Whether to enable the frontmatter extension and plugin
/// - `cx`: The test application context
///
/// ### Returns
/// - `String`: The text the renderer produced for the parsed document
fn render_preview(source: &str, frontmatter: bool, cx: &mut TestAppContext) -> String {
    cx.update(gpui_kit::init);
    let source = source.to_string();
    let (window, state) = open_test_window_with(cx, WindowOptions::default(), move |_, cx| {
        let state = cx.new(|cx| TextViewState::markdown(&source, cx));
        let view = cx.new(|_| PreviewView {
            state: state.clone(),
            frontmatter,
        });
        (view, state)
    });
    let visual_cx = VisualTestContext::from_window(window.into(), cx);
    visual_cx.run_until_parked();
    state.update(cx, |state, cx| {
        state.select_all(cx);
    });
    cx.update(|cx| state.read(cx).selected_text())
}

#[gpui_kit::test]
fn renders_a_soft_wrapped_paragraph(cx: &mut TestAppContext) {
    let text = render_preview("line one\nline two\nline three\n", false, cx);
    assert!(
        text.contains("line one line two line three"),
        "got {text:?}"
    );
}

#[gpui_kit::test]
fn renders_inline_br_tags(cx: &mut TestAppContext) {
    let text = render_preview("a<br>b\n\na<br />b\n", false, cx);
    assert!(text.contains('a'), "got {text:?}");
}

#[gpui_kit::test]
fn renders_a_multiline_html_block(cx: &mut TestAppContext) {
    render_preview(
        "<details>\n<summary>Build</summary>\n\n### Steps\n",
        false,
        cx,
    );
}

#[gpui_kit::test]
fn renders_a_badge_block(cx: &mut TestAppContext) {
    render_preview("[![A](a)](x)\n[![B](b)](y)\n", false, cx);
}

#[gpui_kit::test]
fn renders_hard_breaks_nested_lists_and_fenced_code(cx: &mut TestAppContext) {
    let text = render_preview(
        "Owner: Jane  \nPersona: assistant\n\n- one\n  - nested\n\n```html\n<br>\n<div>\n```\n",
        false,
        cx,
    );
    assert!(text.contains("nested"), "got {text:?}");
}

#[gpui_kit::test]
fn renders_a_table(cx: &mut TestAppContext) {
    let text = render_preview("| a | b |\n|---|---|\n| 1 | 2 |\n", false, cx);
    assert!(text.contains('a'), "got {text:?}");
}

#[gpui_kit::test]
fn keeps_frontmatter_as_a_code_block_when_disabled(cx: &mut TestAppContext) {
    let text = render_preview("---\ntitle: Notes\n---\n\nBody\n", false, cx);
    assert!(text.contains("Body"), "got {text:?}");
}

#[gpui_kit::test]
fn renders_frontmatter_entries_when_enabled(cx: &mut TestAppContext) {
    let text = render_preview("---\ntitle: Notes\nowner: Jane\n---\n\nBody\n", true, cx);
    assert!(text.contains("title"), "got {text:?}");
    assert!(text.contains("Notes"), "got {text:?}");
}

/// Malformed and non-mapping frontmatter must fall back without aborting.
#[gpui_kit::test]
fn tolerates_non_mapping_frontmatter(cx: &mut TestAppContext) {
    render_preview("---\n- just\n- a list\n---\n\nBody\n", true, cx);
    render_preview("---\nnot: [closed\n", true, cx);
}

/// Exercise the same reader, split panel and detached preview used in the app.
#[gpui_kit::test]
fn flowchart_fences_follow_the_source_in_each_preview(cx: &mut TestAppContext) {
    use super::document_bar::Mode;
    use gpui_kit::px;

    setup_test_globals_with(cx, |settings| {
        settings
            .editor_settings
            .markdown_settings
            .load_remote_images = true;
    });
    cx.update(|cx| {
        cx.set_http_client(FakeHttpClient::create(|request| async move {
            panic!(
                "unexpected network request while rendering a flowchart: {}",
                request.uri()
            )
        }));
    });
    let (fulgur, _, mut view) = open_rendered_window(cx);
    let branch = "~~~mermaid\n%% 승인 절차\nflowchart TD\nA[접수] --> B{승인?}\nB -->|예| C[완료]\nB -->|아니오| A\n~~~";
    let (tab_id, content) = view.update(|window, cx| {
        fulgur.update(cx, |app, cx| {
            app.update_active_editor_tab(cx, |tab, cx| {
                tab.language = SupportedLanguage::Markdown;
                tab.content.update(cx, |editor, cx| {
                    replace_editor_text(editor, branch, window, cx);
                });
            });
            let tab = app.get_active_editor_tab(cx).unwrap();
            (tab.id, tab.content.clone())
        })
    });

    for mode in [Mode::Preview, Mode::Split] {
        view.update(|_, cx| {
            fulgur.update(cx, |app, cx| {
                app.markdown_modes.insert(tab_id, mode);
                cx.notify();
            });
        });
        view.run_until_parked();
        let diagram = check_inline_flowchart_layout(&mut view);
        assert!(diagram.width > px(50.) && diagram.height > px(50.));
        if mode == Mode::Split {
            check_narrow_split_flowchart(&mut view);
        }
    }

    view.update(|window, cx| {
        fulgur.update(cx, |app, cx| app.open_markdown_preview_tab(window, cx));
    });
    view.run_until_parked();
    check_inline_flowchart_layout(&mut view);

    check_flowchart_zoom(&mut view);

    let set_source = |source: &str, view: &mut VisualTestContext| {
        view.update(|window, cx| {
            content.update(cx, |editor, cx| {
                replace_editor_text(editor, source, window, cx);
            });
        });
        view.run_until_parked();
        view.background_executor
            .advance_clock(std::time::Duration::from_millis(60));
        view.run_until_parked();
    };
    let copy = view
        .debug_bounds("copy-code-block")
        .expect("source copy button");
    view.simulate_click(copy.center(), gpui_kit::Modifiers::default());
    assert_eq!(
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .as_deref(),
        branch
            .strip_prefix("~~~mermaid\n")
            .unwrap()
            .strip_suffix("\n~~~")
    );

    for (source, valid) in [
        ("~~~mermaid\ngraph LR; A --> B\n~~~", true),
        ("~~~mermaid\nflowchart LR\nA[unfinished\n~~~", false),
        (
            "~~~mermaid\n---\ntitle: Overview\n---\nflowchart RL\nA --> B\n~~~",
            true,
        ),
        (
            "~~~mermaid\nsequenceDiagram\n    participant App as Sample App\n    participant Site as Example Site\n    participant Dot as demo-assistant\n    Note over App: 음성 전사 확정\n    App->>Site: POST /sample/api/messages\n    par Dot 답변 생성\n        Site->>Dot: 질문 전송\n        Dot-->>Site: 답변 저장\n    and iPhone 답변 조회\n        loop 대기 중 약 5초마다\n            App->>Site: GET /sample/api/messages/{timestamp}/replies\n            Site-->>App: 저장된 답변\n        end\n    end\n~~~",
            true,
        ),
        ("~~~mermaid\nsequenceDiagram\n    App->>\n~~~", false),
        ("~~~mermaid\npie\n\"완료\" : 5\n\"진행 중\" : 2\n~~~", true),
        (branch, true),
    ] {
        set_source(source, &mut view);
        assert_eq!(
            view.debug_bounds("markdown-flowchart-image").is_some(),
            valid
        );
        assert_eq!(
            view.debug_bounds("markdown-flowchart-source").is_some(),
            !valid
        );
    }

    check_responsive_flowcharts(&mut view, set_source);

    // Image nodes are handled by the offline diagram renderer even when
    // ordinary Markdown images are permitted to use the network.
    set_source(
        "~~~mermaid\nflowchart LR\nA@{ img: \"https://example.com/logo.png\", label: \"Logo\" } --> B\n~~~",
        &mut view,
    );

    let oversized = format!(
        "~~~mermaid\nflowchart TD\nA[{}]\n~~~",
        "x".repeat(33 * 1024)
    );
    for other in [
        "~~~text\nflowchart TD\nA --> B\n~~~",
        "~~~mermaid\nunknownDiagram\nA --> B\n~~~",
        &oversized,
    ] {
        set_source(other, &mut view);
        assert!(view.debug_bounds("markdown-flowchart-image").is_none());
        assert!(view.debug_bounds("markdown-flowchart-source").is_none());
    }
}

fn check_responsive_flowcharts(
    view: &mut VisualTestContext,
    set_source: impl Fn(&str, &mut VisualTestContext),
) {
    use gpui_kit::px;

    // A diagram wider than the document should shrink with the text column on resize.
    set_source(
        "~~~mermaid\nflowchart LR\nA --> B --> C --> D --> E --> F --> G --> H\n~~~",
        view,
    );
    let wide = check_inline_flowchart_layout(view);
    view.simulate_resize(gpui_kit::size(px(720.), px(800.)));
    view.run_until_parked();
    let narrow = check_inline_flowchart_layout(view);
    assert!(narrow.width < wide.width);
    assert!((narrow.height - wide.height * (narrow.width / wide.width)).abs() <= px(1.));

    // Some Mermaid shapes are smaller than the controls beneath the diagram.
    set_source("~~~mermaid\nflowchart TD\nA@{ shape: sm-circ }\n~~~", view);
    let tiny = check_inline_flowchart_layout(view);
    let enlarge = view.debug_bounds("markdown-flowchart-enlarge").unwrap();
    let copy = view.debug_bounds("copy-code-block").unwrap();
    assert_eq!(enlarge.size.width, enlarge.size.height);
    assert!(enlarge.right() <= copy.left());
    assert!(tiny.width < copy.right() - enlarge.left());
}

fn check_narrow_split_flowchart(view: &mut VisualTestContext) {
    use gpui_kit::px;

    let window_size = view.update(|window, _| window.viewport_size());
    view.simulate_resize(gpui_kit::size(px(380.), window_size.height));
    view.run_until_parked();
    check_inline_flowchart_layout(view);
    let actions = view.debug_bounds("markdown-flowchart-actions").unwrap();
    assert!(
        actions.size.width <= px(90.),
        "expected a narrow action row, got {actions:?}"
    );
    let enlarge = view.debug_bounds("markdown-flowchart-enlarge").unwrap();
    view.simulate_click(enlarge.center(), gpui_kit::Modifiers::none());
    view.run_until_parked();
    assert!(view.debug_bounds("flowchart-detail-image").is_some());
    view.simulate_keystrokes("escape");
    view.background_executor
        .advance_clock(std::time::Duration::from_millis(350));
    view.simulate_resize(window_size);
    view.run_until_parked();
}

fn check_inline_flowchart_layout(view: &mut VisualTestContext) -> gpui_kit::Size<gpui_kit::Pixels> {
    use gpui_kit::px;

    let block = view.debug_bounds("markdown-flowchart-block").unwrap();
    let panel = view.debug_bounds("markdown-flowchart-panel").unwrap();
    let image = view.debug_bounds("markdown-flowchart-image").unwrap();
    let actions = view.debug_bounds("markdown-flowchart-actions").unwrap();
    let enlarge = view.debug_bounds("markdown-flowchart-enlarge").unwrap();
    let copy = view.debug_bounds("copy-code-block").unwrap();
    let padding = image.top() - panel.top();
    let controls_width = copy.right().max(enlarge.right()) - copy.left().min(enlarge.left());
    assert!(panel.size.width <= block.size.width + px(1.));
    assert!(panel.size.width <= image.size.width.max(controls_width) + padding * 2. + px(1.));
    assert!((image.center().x - panel.center().x).abs() <= px(1.));
    for button in [enlarge, copy] {
        assert!(
            button.left() >= actions.left() - px(1.) && button.right() <= actions.right() + px(1.),
            "button {button:?} extends outside the action row {actions:?}"
        );
    }
    assert!(actions.top() >= image.bottom());
    assert!((panel.bottom() - actions.bottom() - padding).abs() <= px(1.));
    assert!((block.bottom() - panel.bottom()).abs() <= px(1.));
    image.size
}

fn check_flowchart_zoom(view: &mut VisualTestContext) {
    use gpui_kit::{
        Modifiers, MouseButton, ScrollDelta, ScrollEvent, ScrollSource, TouchPhase, point, px,
    };

    let click = |view: &mut VisualTestContext, selector| {
        let bounds = view.debug_bounds(selector).unwrap();
        view.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
        view.run_until_parked();
    };
    let diagram = view.debug_bounds("markdown-flowchart-image").unwrap();
    click(view, "markdown-flowchart-image");
    let fitted = view
        .debug_bounds("flowchart-detail-image")
        .expect("viewer opens on diagram click");
    assert!(fitted.size.width > diagram.size.width);
    let viewport = view.debug_bounds("flowchart-viewport").unwrap();
    let center = viewport.center();
    let shift = point(px(32.), px(-24.));
    view.simulate_mouse_down(center, MouseButton::Left, Modifiers::none());
    view.simulate_mouse_move(center + shift, MouseButton::Left, Modifiers::none());
    view.run_until_parked();
    let panned = view.debug_bounds("flowchart-detail-image").unwrap();
    assert_eq!(panned.origin, fitted.origin + shift);
    assert_eq!(panned.size, fitted.size);
    let outside = point(center.x, viewport.top() - px(8.));
    view.simulate_mouse_move(outside, MouseButton::Left, Modifiers::none());
    view.simulate_mouse_up(outside, MouseButton::Left, Modifiers::none());
    view.run_until_parked();
    let released = view.debug_bounds("flowchart-detail-image").unwrap();
    assert!(released.origin.y < panned.origin.y);
    view.simulate_mouse_move(center, None, Modifiers::none());
    view.run_until_parked();
    assert_eq!(view.debug_bounds("flowchart-detail-image"), Some(released));
    click(view, "flowchart-fit");
    assert_eq!(view.debug_bounds("flowchart-detail-image"), Some(fitted));

    let anchor = fitted.center() + shift;
    for lines in [1., -1.] {
        let before = view.debug_bounds("flowchart-detail-image").unwrap();
        view.simulate_event(ScrollEvent {
            position: anchor,
            delta: ScrollDelta::Lines(point(0., lines)),
            ..Default::default()
        });
        view.run_until_parked();
        let after = view.debug_bounds("flowchart-detail-image").unwrap();
        assert_eq!(after.size.width > before.size.width, lines > 0.);
        let ratio = after.size.width / before.size.width;
        let expected = anchor - (anchor - before.origin) * ratio;
        assert!((after.origin - expected).magnitude() < 2.);
    }
    view.simulate_event(gpui_kit::PinchEvent {
        position: fitted.center(),
        delta: 0.25,
        phase: TouchPhase::Moved,
        ..Default::default()
    });
    view.run_until_parked();
    assert!(
        view.debug_bounds("flowchart-detail-image")
            .unwrap()
            .size
            .width
            > fitted.size.width
    );
    click(view, "flowchart-fit");
    click(view, "flowchart-zoom-out");
    let smaller = view.debug_bounds("flowchart-detail-image").unwrap();
    assert!(smaller.size.width < fitted.size.width);

    // Narrow the open window so this tall diagram overflows on both axes at 400%.
    view.simulate_resize(gpui_kit::size(px(920.), px(800.)));
    view.run_until_parked();
    for _ in 0..6 {
        click(view, "flowchart-zoom-in");
    }
    let enlarged = view.debug_bounds("flowchart-detail-image").unwrap();
    let viewport = view.debug_bounds("flowchart-viewport").unwrap();
    assert!(
        enlarged.size.width > viewport.size.width && enlarged.size.height > viewport.size.height,
        "diagram {diagram:?}, fitted {fitted:?}, enlarged {enlarged:?}, viewport {viewport:?}"
    );
    for delta in [-10000., 10000.] {
        view.simulate_event(ScrollEvent {
            position: viewport.center(),
            delta: ScrollDelta::Pixels(point(px(delta), px(delta))),
            modifiers: gpui_kit::Modifiers::default(),
            touch_phase: TouchPhase::Moved,
            source: ScrollSource::Pointer,
        });
        view.run_until_parked();
        let image = view.debug_bounds("flowchart-detail-image").unwrap();
        let edge = if delta < 0. {
            image.bottom_right()
        } else {
            image.origin
        };
        let expected = viewport.center();
        assert!(
            (edge.x - expected.x).abs() <= px(2.) && (edge.y - expected.y).abs() <= px(2.),
            "image edge {edge:?}, viewport edge {expected:?}"
        );
    }
    click(view, "flowchart-fit");
    assert_eq!(
        view.debug_bounds("flowchart-detail-image").unwrap().size,
        fitted.size
    );
    view.simulate_keystrokes("escape");
    view.background_executor
        .advance_clock(std::time::Duration::from_millis(350));
    view.run_until_parked();
    assert!(view.debug_bounds("flowchart-detail-image").is_none());
}

#[gpui_kit::test]
fn formulas_follow_edits_and_preserve_literal_dollars(cx: &mut TestAppContext) {
    use super::document_bar::Mode;

    setup_test_globals_with(cx, |_| {});
    cx.update(|cx| {
        cx.set_http_client(FakeHttpClient::create(|req| async move {
            panic!("unexpected network request in math preview: {}", req.uri())
        }));
    });
    let (fulgur, _, mut view) = open_rendered_window(cx);
    let (id, content) = view.update(|window, cx| {
        fulgur.update(cx, |app, cx| {
            app.update_active_editor_tab(cx, |tab, cx| {
                tab.language = SupportedLanguage::Markdown;
                tab.content.update(cx, |editor, cx| {
                    replace_editor_text(
                        editor,
                        "에너지 $E=mc^2$이다.\n\n$$\n\\frac{a}{b}\n$$",
                        window,
                        cx,
                    );
                });
            });
            let tab = app.get_active_editor_tab(cx).unwrap();
            (tab.id, tab.content.clone())
        })
    });
    for mode in [Mode::Preview, Mode::Split] {
        view.update(|_, cx| {
            fulgur.update(cx, |app, cx| {
                app.markdown_modes.insert(id, mode);
                cx.notify();
            });
        });
        view.run_until_parked();
        assert!(view.debug_bounds("markdown-inline-math").is_some());
        assert!(view.debug_bounds("markdown-display-math").is_some());
    }
    view.update(|window, cx| {
        fulgur.update(cx, |app, cx| app.open_markdown_preview_tab(window, cx));
    });
    view.run_until_parked();
    assert!(view.debug_bounds("markdown-inline-math").is_some());
    assert!(view.debug_bounds("markdown-display-math").is_some());

    let preview = cx.update(|cx| {
        fulgur
            .read(cx)
            .active_tab(cx)
            .unwrap()
            .as_markdown_preview()
            .unwrap()
            .preview
            .read(cx)
            .view_state()
    });
    let gathered = r"계산식
\[
\begin{gathered}
g_f = w_f \times \frac{c_f}{n_f},\quad f \in F\\
p = 100 \times \frac{\sum_{f \in F} g_f}{\sum_{f \in F} w_f}
\end{gathered}
\tag{식 4-1}
\]
다음 문단";
    for (source, inline, display, fallback) in [
        (gathered, false, true, false),
        (r"\[\frac{a}\]", false, false, true),
        (
            "가격 $5 또는 $10. 코드 `$x$`. 이스케이프 \\$y\\$.\n\n```tex\n$x$\n```",
            false,
            false,
            false,
        ),
        (
            "잘못된 식 $\\frac{a}$.\n\n$$\n\\frac{a}\n$$",
            false,
            false,
            true,
        ),
        ("미완성\n\n$$\nx+1", false, false, true),
        ("완성 $x_i$\n\n$$\\sum_{i=1}^n i$$", true, true, false),
    ] {
        view.update(|window, cx| {
            content.update(cx, |editor, cx| {
                replace_editor_text(editor, source, window, cx);
            });
        });
        view.background_executor
            .advance_clock(std::time::Duration::from_millis(80));
        view.run_until_parked();
        assert_eq!(
            view.debug_bounds("markdown-inline-math").is_some(),
            inline,
            "{source}"
        );
        assert_eq!(
            view.debug_bounds("markdown-display-math").is_some(),
            display,
            "{source}"
        );
        assert_eq!(
            view.debug_bounds("markdown-display-math-source").is_some(),
            fallback,
            "{source}"
        );
        let rendered = cx.update(|cx| preview.read(cx).rendered_text());
        if fallback || display {
            for paragraph in source.split("\n\n") {
                assert!(
                    rendered.as_str().contains(paragraph),
                    "{}",
                    rendered.as_str()
                );
            }
        } else {
            assert!(
                rendered
                    .as_str()
                    .contains("가격 $5 또는 $10. 코드 $x$. 이스케이프 $y$."),
                "{}",
                rendered.as_str()
            );
        }
    }
}

/// Measure the preview reading column against the pane it is laid out in.
///
/// ### Arguments
/// - `view`: The rendered window holding a Markdown preview.
///
/// ### Returns
/// - `(Bounds<Pixels>, Bounds<Pixels>)`: The pane and reading column bounds.
fn preview_column(
    view: &mut VisualTestContext,
) -> (
    gpui_kit::Bounds<gpui_kit::Pixels>,
    gpui_kit::Bounds<gpui_kit::Pixels>,
) {
    let area = view
        .debug_bounds("markdown-preview-area")
        .expect("preview area");
    let column = view
        .debug_bounds("markdown-preview-column")
        .expect("preview column");
    assert!(
        column.left() >= area.left() - gpui_kit::px(1.)
            && column.right() <= area.right() + gpui_kit::px(1.),
        "column {column:?} overflows its pane {area:?}"
    );
    (area, column)
}

/// Verify the reading column fills its pane, shrinks with it, and honours the
/// optional width cap in the reader, split panel and detached preview.
#[gpui_kit::test]
fn preview_column_fills_its_pane_unless_capped(cx: &mut TestAppContext) {
    use super::document_bar::Mode;
    use gpui_kit::px;

    const CAP: f32 = 800.;
    setup_test_globals_with(cx, |settings| {
        settings
            .editor_settings
            .markdown_settings
            .limit_preview_width = false;
    });
    let (fulgur, _, mut view) = open_rendered_window(cx);
    let tab_id = view.update(|window, cx| {
        fulgur.update(cx, |app, cx| {
            app.update_active_editor_tab(cx, |tab, cx| {
                tab.language = SupportedLanguage::Markdown;
                tab.content.update(cx, |editor, cx| {
                    let source = format!("# Width\n\n{}", "넓은 문단 wide paragraph ".repeat(80));
                    replace_editor_text(editor, &source, window, cx);
                });
            });
            app.get_active_editor_tab(cx).unwrap().id
        })
    });
    let set_cap = |enabled: bool, view: &mut VisualTestContext| {
        view.update(|_, cx| {
            cx.update_global::<SharedAppState, _>(|shared, _| {
                shared
                    .settings
                    .editor_settings
                    .markdown_settings
                    .limit_preview_width = enabled;
            });
        });
        view.run_until_parked();
    };
    let check_fill = |view: &mut VisualTestContext, wide: bool| {
        let (area, column) = preview_column(view);
        assert!((column.size.width - area.size.width).abs() <= px(1.));
        assert_eq!(area.size.width > px(CAP), wide, "pane {area:?}");
    };
    let check_cap = |view: &mut VisualTestContext| {
        let (area, column) = preview_column(view);
        let expected = area.size.width.min(px(CAP));
        assert!((column.size.width - expected).abs() <= px(1.));
        assert!((column.center().x - area.center().x).abs() <= px(1.));
    };
    let window_size = view.update(|window, _| window.viewport_size());

    for mode in [Mode::Preview, Mode::Split] {
        view.update(|_, cx| {
            fulgur.update(cx, |app, cx| {
                app.markdown_modes.insert(tab_id, mode);
                cx.notify();
            });
        });
        view.run_until_parked();
        // The reader spans past the 800 px cap; a split pane is narrower and
        // still filled edge to edge.
        check_fill(&mut view, mode == Mode::Preview);
        set_cap(true, &mut view);
        check_cap(&mut view);
        set_cap(false, &mut view);
        view.simulate_resize(gpui_kit::size(px(520.), window_size.height));
        view.run_until_parked();
        check_fill(&mut view, false);
        set_cap(true, &mut view);
        check_cap(&mut view);
        set_cap(false, &mut view);
        view.simulate_resize(window_size);
        view.run_until_parked();
    }

    view.update(|window, cx| {
        fulgur.update(cx, |app, cx| app.open_markdown_preview_tab(window, cx));
    });
    view.run_until_parked();
    check_fill(&mut view, true);
    set_cap(true, &mut view);
    check_cap(&mut view);
    let (_, capped) = preview_column(&mut view);
    assert!((capped.size.width - px(CAP)).abs() <= px(1.));
    set_cap(false, &mut view);
    view.simulate_resize(gpui_kit::size(px(520.), window_size.height));
    view.run_until_parked();
    check_fill(&mut view, false);
}
