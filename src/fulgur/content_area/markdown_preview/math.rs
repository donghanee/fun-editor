//! Offline LaTeX typesetting for Markdown paragraphs and display equations.
use crate::fulgur::utils::markdown_math::{BRACKET_FENCE, bracket_body, is_inline_formula};
use gpui_kit::base::text::{InlineElement, InlineRenderContext, TextViewState};
use gpui_kit::component::text::{MarkdownNode, MarkdownParseContext, MarkdownPlugin};
use gpui_kit::{
    App, Context, Entity, Hsla, ImageSource, InteractiveElement, IntoElement, ParentElement,
    RenderImage, SharedString, Styled, SvgRenderer, SvgSize, WeakEntity, Window, div, img, px,
    size,
};
use markdown::mdast::Node;
use std::sync::Arc;

pub(super) enum MathPlugin {
    Inline(WeakEntity<TextViewState>),
    Display(WeakEntity<TextViewState>),
}

impl MarkdownPlugin for MathPlugin {
    fn name(&self) -> &'static str {
        self.id()
    }

    fn is_block(&self) -> bool {
        matches!(self, Self::Display(_))
    }

    fn parse(&self, node: &Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let mut original = cx.node_source(node)?;
        let tex: &str = match (self, node) {
            (Self::Display(_), Node::Code(code)) if code.lang.as_deref() == Some(BRACKET_FENCE) => {
                original = &code.value;
                bracket_body(original)?
            }
            (Self::Inline(_), Node::InlineMath(math)) if is_inline_formula(cx.source(), math) => {
                &math.value
            }
            (Self::Display(_), Node::Math(math)) => {
                // An unfinished fence can consume the rest of the paragraph during an edit.
                let fence_len = original.bytes().take_while(|&b| b == b'$').count();
                let closed = original.rsplit_once(['\n', '\r']).is_some_and(|(_, line)| {
                    let line = line.trim_start_matches([' ', '\t', '>']).trim_end();
                    line.len() >= fence_len && line.bytes().all(|b| b == b'$')
                });
                if closed { &math.value } else { "" }
            }
            (Self::Display(_), Node::Paragraph(paragraph)) => {
                let [Node::InlineMath(math)] = paragraph.children.as_slice() else {
                    return None;
                };
                // Markdown parses a one-line $$…$$ as inline math even on a line by itself.
                if !original.starts_with("$$") || !original.ends_with("$$") {
                    return None;
                }
                &math.value
            }
            _ => return None,
        };
        let original = SharedString::from(original.to_owned());
        Some(
            MarkdownNode::new(self.name(), SharedString::from(tex.to_owned()))
                .text(original.clone())
                .markdown(original),
        )
    }

    fn render_inline(
        &self,
        node: &MarkdownNode,
        context: &InlineRenderContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<InlineElement> {
        let state = self.picture(node, context.text_style().color, window, cx)?;
        let picture = state.read(cx).as_ref()?;
        let em = context.font_size();
        Some(
            InlineElement::new(
                img(ImageSource::Render(picture.image.clone()))
                    .debug_selector(|| "markdown-inline-math".into())
                    .w(em * picture.width)
                    .h(em * picture.height),
            )
            .with_baseline(em * picture.ascent),
        )
    }

    fn render(&self, node: &MarkdownNode, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let style = window.text_style();
        let em = style.font_size.to_pixels(window.rem_size());
        let state = self.picture(node, style.color, window, cx);
        let block = div().w_full().flex().justify_center().py_2();
        if let Some(picture) = state.as_ref().and_then(|state| state.read(cx).as_ref()) {
            block.child(
                div()
                    .debug_selector(|| "markdown-display-math".into())
                    .relative()
                    .w_full()
                    .max_w(em * picture.width)
                    .aspect_ratio(picture.width / picture.height)
                    .child(
                        img(ImageSource::Render(picture.image.clone()))
                            .absolute()
                            .size_full(),
                    ),
            )
        } else {
            block.child(
                div()
                    .debug_selector(|| "markdown-display-math-source".into())
                    .child(node.as_markdown().to_owned()),
            )
        }
    }
}

struct Picture {
    image: Arc<RenderImage>,
    width: f32,
    height: f32,
    ascent: f32,
}

impl MathPlugin {
    fn id(&self) -> &'static str {
        match self {
            Self::Inline(_) => "latex-inline",
            Self::Display(_) => "latex-display",
        }
    }

    fn picture(
        &self,
        node: &MarkdownNode,
        color: Hsla,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Entity<Option<Picture>>> {
        let tex = node.data::<SharedString>()?;
        if tex.is_empty() || tex.len() > 8192 {
            return None;
        }
        let ink = u32::from(color.to_rgb());
        let (Self::Inline(view) | Self::Display(view)) = self;
        let location = (self.id(), node.source_range().map_or(0, |r| r.start));
        Some(window.with_id(location, |window| {
            window.use_keyed_state((tex.clone(), ink as usize), cx, |_, cx| {
                Picture::load(tex.clone(), self.is_block(), ink, view.clone(), cx)
            })
        }))
    }
}

impl Picture {
    fn load(
        tex: SharedString,
        display: bool,
        ink: u32,
        view: WeakEntity<TextViewState>,
        cx: &mut Context<Option<Self>>,
    ) -> Option<Self> {
        cx.on_release(|state, cx| {
            if let Some(picture) = state {
                cx.drop_image(picture.image.clone(), None);
            }
        })
        .detach();
        let renderer = cx.svg_renderer();
        let worker = cx
            .background_executor()
            .spawn(async move { typeset(&tex, display, ink.to_be_bytes(), &renderer) });
        cx.spawn(async move |state, cx| {
            let picture = worker.await;
            _ = state.update(cx, |state, cx| {
                if picture.is_some() {
                    _ = view.update(cx, TextViewState::invalidate_inline_layout);
                }
                *state = picture;
                cx.notify();
            });
        })
        .detach();
        None
    }
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "bounded em metrics are converted to GPUI logical pixels"
)]
fn typeset(tex: &str, display: bool, ink: [u8; 4], renderer: &SvgRenderer) -> Option<Picture> {
    // Keep the bitmap independent of the logical font size so zoom and inline
    // typography can reuse it. Limit allocations for extreme TeX dimensions.
    const PIXELS_PER_EM: f64 = 48.;
    let math = leaf_math::typeset(tex, display, PIXELS_PER_EM, ink).ok()?;
    let width = math.px_width(PIXELS_PER_EM).ceil();
    let height = math.px_height(PIXELS_PER_EM).ceil();
    if !(1.0..=8192.).contains(&width)
        || !(1.0..=4096.).contains(&height)
        || width * height > 4_000_000.
    {
        return None;
    }
    let tree = renderer.parse_svg(math.svg.as_bytes()).ok()?;
    let pixels = size(px(width as f32), px(height as f32)).to_device_pixels(1.);
    Some(Picture {
        image: renderer
            .render_parsed(&tree, SvgSize::ExactSize(pixels))
            .ok()?,
        width: math.width as f32,
        height: (math.height + math.depth) as f32,
        ascent: math.height as f32,
    })
}
