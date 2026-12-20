//! Offline Mermaid diagrams for the native Markdown preview.
mod family;
#[cfg(test)]
mod layout_tests;
mod renderer;
mod viewer;

use crate::fulgur::Fulgur;
use family::Family;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme, Icon, InteractiveElementExt, Sizable,
    button::{Button, ButtonVariants},
    scroll::{ScrollableElement, ScrollbarAxis},
    text::{MarkdownNode, MarkdownParseContext, MarkdownPlugin},
};
use gpui_kit::{
    AnyElement, App, AssetSource as _, ClickEvent, Context, ImageSource, InteractiveElement,
    IntoElement, ParentElement, RenderOnce, ScrollHandle, SharedString, StatefulInteractiveElement,
    Styled, Window, div, img, px,
};
use markdown::mdast;
use merman::OperationControl;
use renderer::{Chart, detect_chart, render_chart};
use std::time::Duration;

// The application serves icons only from its own `assets/` folder, so the expand
// glyph is compiled in from GPUI Kit's bundled Lucide catalog instead.
gpui_kit::assets::icon_assets!(ExpandIconAsset, [Maximize2]);

/// The Lucide `maximize-2` glyph: two arrows pointing out to opposite corners.
fn expand_icon() -> Icon {
    let path = IconName::Maximize2.path();
    match ExpandIconAsset.load(&path) {
        Ok(Some(svg)) => Icon::default().data(&svg),
        _ => Icon::default().path(path),
    }
}

/// A Mermaid fence the offline renderer recognizes.
struct Diagram {
    source: SharedString,
    family: Family,
}

pub(super) struct FlowchartPlugin;

impl MarkdownPlugin for FlowchartPlugin {
    fn name(&self) -> &'static str {
        "mermaid-flowchart"
    }

    fn is_block(&self) -> bool {
        true
    }

    fn parse(&self, node: &mdast::Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let mdast::Node::Code(code) = node else {
            return None;
        };
        if !code.lang.as_deref()?.eq_ignore_ascii_case("mermaid") {
            return None;
        }
        let family = Family::new(detect_chart(&code.value)?);
        let source = SharedString::from(code.value.clone());
        Some(
            MarkdownNode::new(
                self.name(),
                Diagram {
                    source: source.clone(),
                    family,
                },
            )
            .accessibility_label(format!("{}\n{source}", family.title()))
            .text(source)
            .markdown(cx.node_source(node)?.to_owned()),
        )
    }

    fn render(&self, node: &MarkdownNode, _: &mut Window, _: &mut App) -> impl IntoElement {
        let diagram = node.data::<Diagram>().expect("Mermaid diagram");
        div()
            .id(("mermaid-block", node.source_range().map_or(0, |r| r.start)))
            .debug_selector(|| "markdown-flowchart-block".into())
            .flex()
            .justify_center()
            .items_start()
            .child(ChartPreview {
                source: diagram.source.clone(),
                family: diagram.family,
            })
    }
}

#[derive(IntoElement)]
struct ChartPreview {
    source: SharedString,
    family: Family,
}

enum ChartState {
    Loading,
    Ready(Chart),
    Failed,
}

impl ChartState {
    fn load(source: SharedString, dark: bool, cx: &mut Context<Self>) -> Self {
        let control = OperationControl::new();
        let cancel = control.clone();
        cx.on_release(move |state, cx| {
            cancel.cancel();
            if let Self::Ready(chart) = state {
                cx.drop_image(chart.image.clone(), None);
            }
        })
        .detach();
        let rasterizer = cx.svg_renderer();
        let worker = cx.background_executor().spawn(async move {
            render_chart(
                &source,
                dark,
                &control.with_deadline(Duration::from_secs(2)),
                &rasterizer,
            )
        });
        cx.spawn(async move |state, cx| {
            let chart = worker.await;
            _ = state.update(cx, |state, cx| {
                *state = chart.map_or(Self::Failed, Self::Ready);
                cx.notify();
            });
        })
        .detach();
        Self::Loading
    }
}

impl RenderOnce for ChartPreview {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { source, family } = self;
        let dark = cx.theme().is_dark();
        let state = window.use_keyed_state((source.clone(), usize::from(dark)), cx, |_, cx| {
            ChartState::load(source.clone(), dark, cx)
        });
        // Each block keeps its own sideways position, even beside an identical one.
        let strip = family.min_inline_scale().map(|scale| {
            let scroll =
                window.use_keyed_state("mermaid-inline-scroll", cx, |_, _| ScrollHandle::new());
            (scale, scroll.read(cx).clone())
        });
        let panel = div()
            .debug_selector(|| "markdown-flowchart-panel".into())
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .p_2()
            .rounded_md()
            .bg(cx.theme().background);
        let mut actions = div()
            .debug_selector(|| "markdown-flowchart-actions".into())
            .w_full()
            .flex()
            .flex_wrap()
            .justify_end()
            .items_center()
            .gap_1();
        let panel = match state.read(cx) {
            ChartState::Ready(chart) => {
                let selected = state.clone();
                let open = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    viewer::open(&selected, family, window, cx);
                };
                // An icon-only square that fits the narrowest column; the tooltip
                // and screen reader name say what it does.
                let enlarge = SharedString::from(family.enlarge());
                actions = actions.child(
                    Button::new("enlarge-flowchart")
                        .debug_selector(|| "markdown-flowchart-enlarge".into())
                        .small()
                        .ghost()
                        .icon(expand_icon())
                        .tooltip(enlarge.clone())
                        .accessibility_label(enlarge)
                        .on_click(open.clone()),
                );
                let image = div()
                    .id("flowchart-image")
                    .debug_selector(|| "markdown-flowchart-image".into())
                    .cursor_pointer()
                    .on_click(open)
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .aspect_ratio(chart.size.width / chart.size.height)
                            .child(
                                img(ImageSource::Render(chart.image.clone()))
                                    .absolute()
                                    .size_full(),
                            ),
                    );
                // The panel fits the larger of the diagram and its controls. The
                // width is clamped along a row so the aspect ratio sets the height
                // from the narrowed width instead of reserving the intrinsic one.
                let body = match strip {
                    Some((scale, scroll)) => readable_strip(image, chart, scale, &scroll),
                    None => image.w(chart.size.width).min_w_0().into_any_element(),
                };
                panel
                    .max_w_full()
                    .child(div().w_full().flex().justify_center().child(body))
            }
            ChartState::Failed => panel
                .debug_selector(|| "markdown-flowchart-source".into())
                .w_full()
                .child(
                    div()
                        .w_full()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(family.failed()),
                )
                .child(
                    div()
                        .w_full()
                        .font_family(cx.theme().mono_font_family.clone())
                        .child(source.clone()),
                ),
            ChartState::Loading => panel.w_full().child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(family.drawing()),
            ),
        };
        panel.child(
            actions.child(Fulgur::markdown_code_block_copy(source).tooltip(family.copy_source())),
        )
    }
}

/// Shrinks a dense diagram with the column only down to its reading scale.
///
/// A wider column shows the diagram whole, at most at its intrinsic size. A
/// narrower one keeps the labels at reading size and scrolls the diagram
/// sideways with a trackpad, Shift and the wheel, or the scrollbar, while a
/// vertical wheel or swipe keeps scrolling the document. The enlarged view
/// shows the rest at once.
fn readable_strip(
    image: gpui_kit::Stateful<gpui_kit::Div>,
    chart: &Chart,
    min_scale: f32,
    scroll: &ScrollHandle,
) -> AnyElement {
    div()
        .relative()
        .w(chart.size.width)
        .min_w_0()
        .child(
            div()
                .id("mermaid-inline-scroll")
                .debug_selector(|| "markdown-flowchart-scroll".into())
                .w_full()
                .flex()
                // Room for the overlay scrollbar beneath the diagram's last row.
                .pb(px(10.))
                .overflow_x_scroll()
                .lock_scroll_axis()
                .track_scroll(scroll)
                .child(
                    image
                        .flex_none()
                        .w_full()
                        .min_w(chart.size.width * min_scale),
                ),
        )
        .scrollbar(scroll, ScrollbarAxis::Horizontal)
        .into_any_element()
}
