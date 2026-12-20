//! A window-sized, zoomable view of the selected Mermaid diagram.
use super::{ChartState, Family};
use crate::fulgur::i18n::tr;
use gpui_kit::component::{
    Disableable, Sizable, WindowExt,
    button::Button,
    h_flex,
    scroll::{ScrollableElement, ScrollbarAxis},
};
use gpui_kit::{
    App, AppContext, Context, CursorStyle, Entity, ImageSource, InteractiveElement, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point,
    Render, RenderImage, ScrollDelta, ScrollEvent, ScrollHandle, Size, StatefulInteractiveElement,
    Styled, SvgSize, Window, canvas, div, img, px, size,
};
use std::sync::Arc;

// Percentages are relative to the size that fits the entire diagram in the window.
const MIN_ZOOM: f32 = 25.;
const FIT: f32 = 100.;
const MAX_ZOOM: f32 = 400.;
const STEPS: [f32; 9] = [MIN_ZOOM, 50., 75., FIT, 125., 150., 200., 300., MAX_ZOOM];
/// Long diagrams may zoom past `MAX_ZOOM` up to this multiple of their intrinsic size.
const MAX_INTRINSIC_SCALE: f32 = 2.;
/// Zoom steps above `MAX_ZOOM` multiply by this factor.
const LARGE_STEP: f32 = 1.5;

pub(super) fn open(chart: &Entity<ChartState>, family: Family, window: &mut Window, cx: &mut App) {
    let viewer = cx.new(|cx| Viewer::new(chart.clone(), family, window, cx));
    window.open_dialog(cx, move |dialog, window, _| {
        let viewer = viewer.clone();
        dialog
            .centered()
            .w(frame_size(window).width + px(26.))
            .p(px(12.))
            .title(family.title())
            .content(move |content, _, _| content.child(viewer.clone()))
    });
}

// Leave room for the dialog border, title, toolbar, and outer window margins.
fn frame_size(window: &Window) -> Size<Pixels> {
    let viewport = window.viewport_size();
    size(
        (viewport.width - px(76.)).max(px(1.)),
        (viewport.height - px(158.)).max(px(1.)),
    )
}

fn fit_scale(frame: Size<Pixels>, chart: Size<Pixels>) -> f32 {
    (frame.width / chart.width).min(frame.height / chart.height)
}

/// The largest zoom percentage for a diagram shown at `fit` scale.
fn max_zoom(fit: f32) -> f32 {
    MAX_ZOOM.max(FIT * MAX_INTRINSIC_SCALE / fit)
}

/// The zoom percentage at which labels are readable and one axis fills the window.
///
/// A tall sequence fills the width and scrolls down; a long schedule fills the
/// height and scrolls sideways. Neither grows past its intrinsic size, unless the
/// whole diagram already fits larger than that.
fn reading_zoom(frame: Size<Pixels>, chart: Size<Pixels>) -> f32 {
    let fit = fit_scale(frame, chart);
    let cover = (frame.width / chart.width).max(frame.height / chart.height);
    let scale = cover.min(fit.max(1.));
    (scale / fit * FIT).clamp(FIT, max_zoom(fit))
}

/// The scroll offset that shows a newly sized image.
///
/// The canvas pads the image by half a viewport on each side, so the offset is
/// the image origin relative to the viewport center. An axis that overflows
/// starts at the diagram's beginning when reading, where the first participant
/// or the earliest date is; otherwise the image is centered.
fn initial_offset(frame: Size<Pixels>, scaled: Size<Pixels>, from_start: bool) -> Point<Pixels> {
    let axis = |frame: Pixels, scaled: Pixels| {
        if from_start && scaled > frame {
            frame / -2.
        } else {
            scaled / -2.
        }
    };
    Point::new(
        axis(frame.width, scaled.width),
        axis(frame.height, scaled.height),
    )
}

/// A preset view applied on the next frame, once the window size is known.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Preset {
    /// The whole diagram, centered in the window.
    Fit,
    /// Readable labels from the diagram's beginning; see [`reading_zoom`].
    Reading,
}

struct Viewer {
    chart: Entity<ChartState>,
    detail: Option<Arc<RenderImage>>,
    zoom: f32,
    scroll: ScrollHandle,
    last_fit_scale: Option<f32>,
    preset: Option<Preset>,
    from_start: bool,
    drag_position: Option<Point<Pixels>>,
}

impl Viewer {
    fn new(
        chart: Entity<ChartState>,
        family: Family,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        if let ChartState::Ready(chart) = chart.read(cx) {
            let width = f32::from(chart.size.width);
            let height = f32::from(chart.size.height);
            // One bounded detail bitmap for this viewer. Zooming and panning reuse it.
            let fit = fit_scale(frame_size(window), chart.size);
            let scale = (8_000_000.0 / (width * height))
                .sqrt()
                .min(4096. / width.max(height))
                .min(fit * window.scale_factor() * max_zoom(fit) / FIT);
            let target = chart.size.to_device_pixels(scale);
            if target.width > chart.image.size(0).width {
                let tree = chart.tree.clone();
                let rasterizer = cx.svg_renderer();
                let render = cx.background_executor().spawn(async move {
                    rasterizer
                        .render_parsed(&tree, SvgSize::ExactSize(target))
                        .ok()
                });
                cx.spawn(async move |viewer, cx| {
                    let image = render.await;
                    _ = viewer.update(cx, |viewer: &mut Self, cx| {
                        viewer.detail = image;
                        cx.notify();
                    });
                })
                .detach();
            }
        }
        cx.on_release(|viewer: &mut Self, cx| {
            if let Some(detail) = viewer.detail.take() {
                cx.drop_image(detail, None);
            }
        })
        .detach();
        Self {
            chart,
            detail: None,
            zoom: FIT,
            scroll: ScrollHandle::new(),
            last_fit_scale: None,
            preset: Some(if family.opens_at_reading_size() {
                Preset::Reading
            } else {
                Preset::Fit
            }),
            from_start: false,
            drag_position: None,
        }
    }

    fn max_zoom(&self) -> f32 {
        self.last_fit_scale.map_or(MAX_ZOOM, max_zoom)
    }

    fn zoom_in_level(&self) -> Option<f32> {
        let max = self.max_zoom();
        STEPS
            .into_iter()
            .find(|step| *step > self.zoom)
            .or_else(|| (self.zoom < max).then(|| (self.zoom * LARGE_STEP).min(max)))
    }

    fn zoom_out_level(&self) -> Option<f32> {
        if self.zoom > MAX_ZOOM {
            return Some((self.zoom / LARGE_STEP).max(MAX_ZOOM));
        }
        STEPS.into_iter().rev().find(|step| *step < self.zoom)
    }

    fn apply_preset(&mut self, preset: Preset, cx: &mut Context<Self>) {
        self.preset = Some(preset);
        cx.notify();
    }

    fn zoom_to(&mut self, percent: f32, anchor: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        let percent = percent.clamp(MIN_ZOOM, self.max_zoom());
        let center = self.scroll.bounds().center();
        let anchor = anchor.unwrap_or(center) - center;
        let ratio = percent / self.zoom;
        self.scroll
            .set_offset(anchor + (self.scroll.offset() - anchor) * ratio);
        self.zoom = percent;
        cx.notify();
    }

    // Track the drag across the whole window, including releases outside the viewport.
    fn drag_events(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let dragging = self.drag_position.is_some();
        let moved = cx.listener(|viewer, event: &MouseMoveEvent, _, cx| {
            if let Some(previous) = viewer.drag_position.take() {
                if event.pressed_button == Some(MouseButton::Left) {
                    viewer
                        .scroll
                        .set_offset(viewer.scroll.offset() + (event.position - previous));
                    viewer.drag_position = Some(event.position);
                }
                cx.notify();
                cx.stop_propagation();
            }
        });
        let released = cx.listener(|viewer, event: &MouseUpEvent, _, cx| {
            if let Some(previous) = viewer.drag_position.take() {
                viewer
                    .scroll
                    .set_offset(viewer.scroll.offset() + (event.position - previous));
                cx.notify();
                cx.stop_propagation();
            }
        });
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                if dragging {
                    window.set_window_cursor_style(CursorStyle::ClosedHand);
                }
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase.capture()
                        && (dragging || event.pressed_button == Some(MouseButton::Left))
                    {
                        moved(event, window, cx);
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase.capture() && event.button == MouseButton::Left {
                        released(event, window, cx);
                    }
                });
            },
        )
        .absolute()
    }
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ChartState::Ready(chart) = self.chart.read(cx) else {
            return div();
        };
        let frame = frame_size(window);
        let fit = fit_scale(frame, chart.size);
        let reading = reading_zoom(frame, chart.size);
        if let Some(preset) = self.preset.take() {
            self.zoom = match preset {
                Preset::Fit => FIT,
                Preset::Reading => reading,
            };
            self.from_start = preset == Preset::Reading;
            self.last_fit_scale = None;
        }
        let scaled = chart.size.map(|extent| extent * fit * self.zoom / FIT);
        // The canvas has half a viewport of padding on each side. Its scroll offset
        // is therefore the image origin relative to the center of the viewport.
        let offset = match self.last_fit_scale.replace(fit) {
            Some(old) => self.scroll.offset() * (fit / old),
            None => initial_offset(frame, scaled, self.from_start),
        };
        self.scroll.set_offset(offset);
        let image = self.detail.as_ref().unwrap_or(&chart.image).clone();
        let zoom_button =
            |id: &'static str, label: &'static str, name: &'static str, level: Option<f32>| {
                Button::new(id)
                    .debug_selector(move || id.into())
                    .small()
                    .label(label)
                    .tooltip(name)
                    .accessibility_label(name)
                    .disabled(level.is_none())
                    .on_click(cx.listener(move |viewer, _, _, cx| {
                        if let Some(level) = level {
                            viewer.zoom_to(level, None, cx);
                        }
                    }))
            };
        // Zoom controls first, then the two preset views, wrapping as a group in
        // a narrow window.
        let toolbar = h_flex()
            .flex_wrap()
            .gap_2()
            .child(zoom_button(
                "flowchart-zoom-out",
                "−",
                tr("Zoom out", "축소"),
                self.zoom_out_level(),
            ))
            .child(
                div()
                    .w(px(46.))
                    .text_center()
                    .text_sm()
                    .child(format!("{:.0}%", self.zoom)),
            )
            .child(zoom_button(
                "flowchart-zoom-in",
                "+",
                tr("Zoom in", "확대"),
                self.zoom_in_level(),
            ))
            .child(
                Button::new("flowchart-fit")
                    .debug_selector(|| "flowchart-fit".into())
                    .small()
                    .label(tr("Fit to window", "창에 맞춤"))
                    .tooltip(tr("Show the whole diagram", "다이어그램 전체 보기"))
                    .on_click(cx.listener(|viewer, _, _, cx| {
                        viewer.apply_preset(Preset::Fit, cx);
                    })),
            )
            .child(
                Button::new("flowchart-reading-size")
                    .debug_selector(|| "flowchart-reading-size".into())
                    .small()
                    .label(tr("Reading size", "읽기 크기"))
                    .tooltip(tr(
                        "Show labels at a readable size from the start of the diagram",
                        "다이어그램 처음부터 글자를 읽기 좋은 크기로 보기",
                    ))
                    // Equal to fit when the whole diagram is already readable.
                    .disabled(reading <= FIT + 0.5)
                    .on_click(cx.listener(|viewer, _, _, cx| {
                        viewer.apply_preset(Preset::Reading, cx);
                    })),
            );
        let canvas = div()
            .w(frame.width + scaled.width)
            .h(frame.height + scaled.height)
            .flex()
            .items_center()
            .justify_center()
            .cursor(CursorStyle::OpenHand)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|viewer, event: &MouseDownEvent, _, cx| {
                    viewer.drag_position = Some(event.position);
                    cx.notify();
                    cx.stop_propagation();
                }),
            )
            .on_scroll(cx.listener(|viewer, event: &ScrollEvent, _, cx| {
                if let ScrollDelta::Lines(lines) = event.delta
                    && lines.y != 0.
                {
                    viewer.zoom_to(
                        viewer.zoom * 1.2_f32.powf(lines.y),
                        Some(event.position),
                        cx,
                    );
                    cx.stop_propagation();
                }
            }))
            .child(
                img(ImageSource::Render(image))
                    .debug_selector(|| "flowchart-detail-image".into())
                    .w(scaled.width)
                    .h(scaled.height)
                    .flex_none(),
            );
        let mut scroll_area = div()
            .id("flowchart-scroll")
            .debug_selector(|| "flowchart-viewport".into())
            .size_full()
            .overflow_scroll()
            .track_scroll(&self.scroll)
            .on_pinch(cx.listener(|viewer, event: &gpui_kit::PinchEvent, _, cx| {
                viewer.zoom_to(viewer.zoom * (1. + event.delta), Some(event.position), cx);
                cx.stop_propagation();
            }))
            .child(canvas);
        scroll_area.style().allow_concurrent_scroll = Some(true);
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(toolbar)
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(frame.height)
                    .overflow_hidden()
                    .child(scroll_area)
                    .child(self.drag_events(cx))
                    .scrollbar(&self.scroll, ScrollbarAxis::Both),
            )
    }
}
