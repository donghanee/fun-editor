//! Document zoom for fixed-aspect pictures in the Markdown preview.
use gpui_kit::component::{
    InteractiveElementExt,
    scroll::{ScrollableElement, ScrollbarAxis},
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, ElementId, InteractiveElement, IntoElement, ParentElement, Pixels, ScrollHandle,
    StatefulInteractiveElement, Styled, div, px, relative,
};

/// Room for the overlay scrollbar beneath a picture that can overflow.
const SCROLLBAR_ROOM: f32 = 10.;

/// How a picture's width at 100% follows the document zoom.
///
/// At 100% the picture fits the column, at most at its natural width. At any
/// other zoom it is that width times the zoom, so it grows and shrinks with the
/// text even in a column too narrow for it. A picture wider than the column
/// scrolls sideways on its own, from its first part, with a trackpad, Shift and
/// the wheel, or the scrollbar, while a vertical wheel or swipe keeps scrolling
/// the document. A dense picture also stops shrinking at its reading scale.
#[derive(Clone, Copy)]
pub(super) struct ZoomedBlock {
    natural: Pixels,
    zoom: f32,
    min_scale: Option<f32>,
}

impl ZoomedBlock {
    pub(super) fn new(natural: Pixels, zoom: f32) -> Self {
        let zoom = if zoom.is_finite() && zoom > 0. {
            zoom
        } else {
            1.
        };
        Self {
            natural,
            zoom,
            min_scale: None,
        }
    }

    /// The smallest fraction of the zoomed natural width the picture keeps.
    pub(super) fn min_scale(self, min_scale: Option<f32>) -> Self {
        Self { min_scale, ..self }
    }

    /// Wraps `picture`, whose height follows its width, in a sideways strip.
    ///
    /// The strip is as wide as the zoomed picture, or wider when zooming out,
    /// but never wider than the column; the picture takes `zoom` times that
    /// width, capped at its zoomed natural width, and is centered while it fits.
    pub(super) fn wrap(
        self,
        id: impl Into<ElementId>,
        selector: &'static str,
        picture: impl IntoElement + Styled,
        scroll: &ScrollHandle,
    ) -> AnyElement {
        let Self {
            natural,
            zoom,
            min_scale,
        } = self;
        let picture = picture
            .flex_none()
            // Auto margins center a picture that fits and collapse to zero
            // for one that overflows, so its first part stays reachable.
            .mx_auto()
            .w(relative(zoom))
            .max_w(natural * zoom)
            .when_some(min_scale, |picture, scale| {
                picture.min_w(natural * (scale * zoom))
            });
        let can_overflow = zoom > 1. || min_scale.is_some();
        div()
            .relative()
            .w(natural * zoom.max(1.))
            .min_w_0()
            .child(
                div()
                    .id(id)
                    .debug_selector(move || selector.into())
                    .w_full()
                    .flex()
                    .items_start()
                    .when(can_overflow, |strip| strip.pb(px(SCROLLBAR_ROOM)))
                    .overflow_x_scroll()
                    .lock_scroll_axis()
                    .track_scroll(scroll)
                    .child(picture),
            )
            .scrollbar(scroll, ScrollbarAxis::Horizontal)
            .into_any_element()
    }
}
