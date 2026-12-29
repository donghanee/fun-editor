//! Offline LaTeX typesetting for Markdown paragraphs and display equations.
use super::zoomed_block::ZoomedBlock;
use crate::fulgur::utils::markdown_math::{BRACKET_FENCE, bracket_body, is_inline_formula};
use gpui_kit::base::text::{InlineElement, InlineRenderContext, TextViewState};
use gpui_kit::component::text::{MarkdownNode, MarkdownParseContext, MarkdownPlugin};
use gpui_kit::{
    App, Context, Entity, Hsla, ImageSource, InteractiveElement, IntoElement, ParentElement,
    Pixels, RenderImage, ScrollHandle, SharedString, Styled, SvgRenderer, SvgSize, WeakEntity,
    Window, div, img, px, size,
};
use markdown::mdast::Node;
use std::sync::Arc;

pub(super) enum MathPlugin {
    /// Formulas in running text, sized by the surrounding font.
    Inline(WeakEntity<TextViewState>),
    /// Equations on their own lines, sized from the root font and scaled by
    /// the document zoom relative to 100%.
    Display(WeakEntity<TextViewState>, f32),
}

impl MarkdownPlugin for MathPlugin {
    fn name(&self) -> &'static str {
        self.id()
    }

    fn is_block(&self) -> bool {
        matches!(self, Self::Display(..))
    }

    fn parse(&self, node: &Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let mut original = cx.node_source(node)?;
        let tex: &str = match (self, node) {
            (Self::Display(..), Node::Code(code))
                if code.lang.as_deref() == Some(BRACKET_FENCE) =>
            {
                original = &code.value;
                bracket_body(original)?
            }
            (Self::Inline(_), Node::InlineMath(math)) if is_inline_formula(cx.source(), math) => {
                &math.value
            }
            (Self::Display(..), Node::Math(math)) => {
                // An unfinished fence can consume the rest of the paragraph during an edit.
                let fence_len = original.bytes().take_while(|&b| b == b'$').count();
                let closed = original.rsplit_once(['\n', '\r']).is_some_and(|(_, line)| {
                    let line = line.trim_start_matches([' ', '\t', '>']).trim_end();
                    line.len() >= fence_len && line.bytes().all(|b| b == b'$')
                });
                if closed { &math.value } else { "" }
            }
            (Self::Display(..), Node::Paragraph(paragraph)) => {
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
        // GPUI rounds the image box to device pixels and rejects baselines
        // outside it. Snap both so a formula with no descenders stays typeset
        // even when the bottom of its box rounds down.
        let height = window.pixel_snap(em * picture.height);
        let baseline = window.pixel_snap(em * picture.ascent).clamp(px(0.), height);
        Some(
            InlineElement::new(
                img(picture.source(em, window))
                    .debug_selector(|| "markdown-inline-math".into())
                    .w(em * picture.width)
                    .h(height),
            )
            .with_baseline(baseline),
        )
    }

    fn render(&self, node: &MarkdownNode, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = window.text_style().color;
        // Fit the equation at 100% first. The strip applies zoom once.
        let em = window.rem_size();
        let zoom = match self {
            Self::Display(_, zoom) => *zoom,
            Self::Inline(_) => 1.,
        };
        let state = self.picture(node, color, window, cx);
        let start = node.source_range().map_or(0, |r| r.start);
        // Each equation keeps its own sideways position.
        let scroll = window
            .with_id((self.id(), start), |window| {
                window.use_keyed_state("display-math-scroll", cx, |_, _| ScrollHandle::new())
            })
            .read(cx)
            .clone();
        let block = div().w_full().flex().justify_center().py_2();
        if let Some(picture) = state.as_ref().and_then(|state| state.read(cx).as_ref()) {
            let image = div()
                .debug_selector(|| "markdown-display-math".into())
                .child(
                    div()
                        .relative()
                        .w_full()
                        .aspect_ratio(picture.width / picture.height)
                        .child(
                            img(picture.source(em * zoom, window))
                                .absolute()
                                .size_full(),
                        ),
                );
            block.child(ZoomedBlock::new(em * picture.width, zoom).wrap(
                ("display-math-scroll", start),
                "markdown-display-math-scroll",
                image,
                &scroll,
            ))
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
    small: Option<Arc<RenderImage>>,
    width: f32,
    height: f32,
    ascent: f32,
}

impl MathPlugin {
    fn id(&self) -> &'static str {
        match self {
            Self::Inline(_) => "latex-inline",
            Self::Display(..) => "latex-display",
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
        let (Self::Inline(view) | Self::Display(view, _)) = self;
        let location = (self.id(), node.source_range().map_or(0, |r| r.start));
        Some(window.with_id(location, |window| {
            window.use_keyed_state((tex.clone(), ink as usize), cx, |_, cx| {
                Picture::load(tex.clone(), self.is_block(), ink, view.clone(), cx)
            })
        }))
    }
}

impl Picture {
    // Sampling a 48 px/em texture at e.g. 16 px/em can lose thin strokes
    // such as the vertical bar of a plus sign. Reuse the smaller raster at
    // low display densities without re-typesetting on every zoom step.
    fn source(&self, em: Pixels, window: &Window) -> ImageSource {
        if em * window.scale_factor() <= px(24.)
            && let Some(small) = &self.small
        {
            return ImageSource::Render(small.clone());
        }
        ImageSource::Render(self.image.clone())
    }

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
                if let Some(small) = &picture.small {
                    cx.drop_image(small.clone(), None);
                }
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
    const MAX_PIXELS: f64 = 4_000_000.;
    let math = leaf_math::typeset(tex, display, PIXELS_PER_EM, ink).ok()?;
    let width = math.px_width(PIXELS_PER_EM).ceil();
    let height = math.px_height(PIXELS_PER_EM).ceil();
    if !(1.0..=8192.).contains(&width)
        || !(1.0..=4096.).contains(&height)
        || width * height > MAX_PIXELS
    {
        return None;
    }
    let tree = renderer.parse_svg(math.svg.as_bytes()).ok()?;
    let raster = |width: f64, height: f64| {
        let pixels = size(px(width as f32), px(height as f32)).to_device_pixels(1.);
        renderer
            .render_parsed(&tree, SvgSize::ExactSize(pixels))
            .ok()
    };
    let small_width = (width / 2.).ceil();
    let small_height = (height / 2.).ceil();
    Some(Picture {
        image: raster(width, height)?,
        small: if width * height + small_width * small_height <= MAX_PIXELS {
            raster(small_width, small_height)
        } else {
            None
        },
        width: math.width as f32,
        height: (math.height + math.depth) as f32,
        ascent: math.height as f32,
    })
}
