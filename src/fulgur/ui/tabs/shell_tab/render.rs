// Modified for Fun Editor. Original Fulgur license and notices apply.
//! Paint the VT100 screen on a fixed cell grid and route text input to the PTY.
mod mouse;
mod reconnect;

use super::{ShellKind, ShellState, ShellView, palette};
use gpui_kit::component::menu::ContextMenuExt;
use gpui_kit::component::{ActiveTheme, h_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, Bounds, Context, ElementInputHandler, EntityInputHandler, FontWeight, Hsla,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, Pixels, Point,
    Render, Role, ScrollEvent, SharedString, Size, StatefulInteractiveElement, Styled,
    UTF16Selection, Window, canvas, div, font, point, px, size,
};
use std::ops::Range;

/// Space between the terminal grid and the tab edges.
const PADDING: f32 = 6.;
/// Line height relative to the font size.
const LINE_HEIGHT: f32 = 1.35;

/// A run of neighbouring cells drawn with one style.
struct Run {
    col: u16,
    width: u16,
    text: String,
    fg: Option<Hsla>,
    bg: Option<Hsla>,
    bold: bool,
    dim: bool,
    italic: bool,
    underline: bool,
}

/// Default colors resolved from the theme.
#[derive(Clone, Copy)]
struct Colors {
    fg: Hsla,
    bg: Hsla,
}

/// Whole number of cells that fit in `length`, at least one.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is clamped to the u16 range first"
)]
fn cells_in(length: Pixels, cell: Pixels) -> u16 {
    let count = (f32::from(length) / f32::from(cell).max(1.)).floor();
    if count.is_finite() {
        count.clamp(1., f32::from(u16::MAX)) as u16
    } else {
        1
    }
}

impl ShellView {
    /// Cell size of the monospace grid.
    fn cell_size(window: &Window, family: SharedString, font_size: Pixels) -> Size<Pixels> {
        let text_system = window.text_system();
        let font_id = text_system.resolve_font(&font(family));
        let width = text_system
            .advance(font_id, font_size, 'm')
            .map(|advance| advance.width)
            .ok()
            .filter(|width| f32::from(*width) > 0.)
            .unwrap_or(font_size * 0.6);
        size(width, (font_size * LINE_HEIGHT).round())
    }

    /// Group a screen row into styled runs. Wide glyphs get their own run so
    /// every run starts on its exact column.
    fn row_runs(screen: &vt100::Screen, row: u16, colors: Colors) -> Vec<Run> {
        let (_, cols) = screen.size();
        let mut runs: Vec<Run> = Vec::new();
        for col in 0..cols {
            let Some(cell) = screen.cell(row, col) else {
                continue;
            };
            if cell.is_wide_continuation() {
                continue;
            }
            let (mut fg, mut bg) = (
                palette::color(cell.fgcolor()),
                palette::color(cell.bgcolor()),
            );
            if cell.inverse() {
                (fg, bg) = (Some(bg.unwrap_or(colors.bg)), Some(fg.unwrap_or(colors.fg)));
            }
            let text = if cell.has_contents() {
                cell.contents()
            } else {
                " "
            };
            let wide = cell.is_wide();
            let style = (
                fg,
                bg,
                cell.bold(),
                cell.dim(),
                cell.italic(),
                cell.underline(),
            );
            if !wide
                && let Some(last) = runs.last_mut()
                && last.col + last.width == col
                && !last.text.is_empty()
                && (
                    last.fg,
                    last.bg,
                    last.bold,
                    last.dim,
                    last.italic,
                    last.underline,
                ) == style
                && last.width == u16::try_from(last.text.chars().count()).unwrap_or(0)
            {
                last.text.push_str(text);
                last.width += 1;
                continue;
            }
            runs.push(Run {
                col,
                width: if wide { 2 } else { 1 },
                text: text.to_owned(),
                fg,
                bg,
                bold: cell.bold(),
                dim: cell.dim(),
                italic: cell.italic(),
                underline: cell.underline(),
            });
        }
        // Default-styled blanks draw nothing.
        runs.retain(|run| run.bg.is_some() || run.underline || !run.text.chars().all(|c| c == ' '));
        runs
    }

    fn render_run(run: Run, row: u16, cell: Size<Pixels>, colors: Colors) -> AnyElement {
        div()
            .absolute()
            .left(cell.width * f32::from(run.col))
            .top(cell.height * f32::from(row))
            .w(cell.width * f32::from(run.width))
            .h(cell.height)
            .overflow_hidden()
            .whitespace_nowrap()
            .text_color(run.fg.unwrap_or(colors.fg))
            .when_some(run.bg, Styled::bg)
            .when(run.bold, |this| this.font_weight(FontWeight::BOLD))
            .when(run.dim, |this| this.opacity(0.6))
            .when(run.italic, Styled::italic)
            .when(run.underline, Styled::underline)
            .child(run.text)
            .into_any_element()
    }

    fn render_cursor(
        &self,
        cell: Size<Pixels>,
        colors: Colors,
        focused: bool,
    ) -> Option<AnyElement> {
        let screen = self.parser.screen();
        let visible = self.marked.is_some()
            || (!screen.hide_cursor()
                && screen.scrollback() == 0
                && self.state == ShellState::Running);
        if !visible {
            return None;
        }
        let (row, col) = screen.cursor_position();
        let glyph = screen.cell(row, col);
        let wide = glyph.is_some_and(vt100::Cell::is_wide);
        let cursor = div()
            .debug_selector(|| "shell-cursor".into())
            .absolute()
            .left(cell.width * f32::from(col))
            .top(cell.height * f32::from(row))
            .h(cell.height)
            .whitespace_nowrap();
        if let Some(marked) = &self.marked {
            return Some(
                cursor
                    .bg(colors.bg)
                    .text_color(colors.fg)
                    .underline()
                    .child(marked.clone())
                    .into_any_element(),
            );
        }
        let cursor = cursor.w(cell.width * if wide { 2. } else { 1. });
        Some(if focused {
            let text = glyph
                .filter(|cell| cell.has_contents())
                .map_or_else(String::new, |cell| cell.contents().to_owned());
            cursor
                .bg(colors.fg.opacity(0.8))
                .text_color(colors.bg)
                .child(text)
                .into_any_element()
        } else {
            cursor
                .border_1()
                .border_color(colors.fg.opacity(0.6))
                .into_any_element()
        })
    }

    fn render_status(&self, cx: &App) -> Option<AnyElement> {
        let (selector, message): (&'static str, SharedString) = match &self.state {
            ShellState::Running => return None,
            ShellState::Exited => ("shell-status-exited", self.kind.ended_message().into()),
            ShellState::Failed(error) => (
                "shell-status-failed",
                format!("{} {error}", self.kind.failed_message()).into(),
            ),
        };
        Some(
            h_flex()
                .id("shell-status")
                .debug_selector(move || selector.into())
                .role(Role::Status)
                .flex_shrink_0()
                .px_3()
                .py_1()
                .text_sm()
                .bg(cx.theme().muted)
                .text_color(cx.theme().muted_foreground)
                .border_t_1()
                .border_color(cx.theme().border)
                .child(message)
                .into_any_element(),
        )
    }

    /// Whole history lines `event` scrolls, keeping partial wheel and
    /// trackpad deltas for the next event.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "one wheel event moves far fewer than i32::MAX lines"
    )]
    fn wheel_lines(&mut self, event: &ScrollEvent, line_height: Pixels) -> i32 {
        self.scroll_remainder +=
            f32::from(event.delta.pixel_delta(line_height).y) / f32::from(line_height).max(1.);
        let lines = self.scroll_remainder.trunc();
        self.scroll_remainder -= lines;
        lines as i32
    }

    /// Scroll the history under the pointer. A selection drag takes the wheel
    /// earlier, in the capture phase of `mouse::track_drag`.
    fn on_scroll(&mut self, event: &ScrollEvent, line_height: Pixels, cx: &mut Context<Self>) {
        let lines = self.wheel_lines(event, line_height);
        self.scroll_lines(lines, cx);
    }
}

impl Render for ShellView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let family = cx.theme().mono_font_family.clone();
        let font_size = cx.theme().mono_font_size;
        let cell = Self::cell_size(window, family.clone(), font_size);
        let colors = Colors {
            fg: cx.theme().foreground,
            bg: cx.theme().background,
        };
        let focused = self.focus.is_focused(window);
        let screen = self.parser.screen();
        let (rows, _) = screen.size();
        let mut grid = div()
            .id("shell-grid")
            .debug_selector(|| "shell-grid".into())
            .relative()
            .size_full()
            .overflow_hidden();
        for row in 0..rows {
            for run in Self::row_runs(screen, row, colors) {
                grid = grid.child(Self::render_run(run, row, cell, colors));
            }
        }
        // The tint goes over the text runs so coloured backgrounds stay marked.
        let tint = mouse::selection_color(cx.theme().selection);
        for row in 0..rows {
            if let Some(cols) = self.selection_columns(row) {
                grid = grid.child(mouse::render_selection(row, cols, cell, tint));
            }
        }
        let weak = cx.weak_entity();
        let paint_view = weak.clone();
        let menu_view = weak.clone();
        let reconnectable = self.kind == ShellKind::Ssh;
        let entity = cx.entity();
        let focus = self.focus.clone();
        // Measure in prepaint so the PTY follows splits and window resizes.
        let measure = canvas(
            move |bounds, window, cx| {
                let rows = cells_in(bounds.size.height, cell.height);
                let cols = cells_in(bounds.size.width, cell.width);
                let resized = weak
                    .update(cx, |view, _| {
                        view.grid_bounds = Some(bounds);
                        view.resize_to(rows, cols)
                    })
                    .unwrap_or(false);
                if resized {
                    // Notifications are ignored mid-frame; repaint after it.
                    let weak = weak.clone();
                    window.defer(cx, move |_, cx| {
                        let _ = weak.update(cx, |_, cx| cx.notify());
                    });
                }
            },
            move |bounds, (), window, cx| {
                window.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx);
                mouse::track_drag(window, &paint_view, cell);
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let line_height = cell.height;
        div()
            .id("shell-view")
            .debug_selector(|| "shell-view".into())
            .key_context("ShellView")
            .role(Role::Terminal)
            .aria_label(self.kind.name())
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .bg(colors.bg)
            .text_color(colors.fg)
            .font_family(family)
            .text_size(font_size)
            .line_height(cell.height)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    if this.forward_press(event, cell, window, cx) {
                        return;
                    }
                    window.focus(&this.focus, cx);
                    // A fresh press clears the old selection, even off the grid
                    // text. Shift-click extends the last local selection from
                    // its anchor instead, across scrolled history too.
                    if this.grid_contains(event.position)
                        && let Some((row, col)) = this.grid_hit(event.position, cell)
                    {
                        if event.modifiers.shift {
                            this.resume_selection(row, col, cx);
                        } else {
                            this.begin_selection(row, col, cx);
                        }
                        this.watch_drag_focus(window, cx);
                    }
                    cx.notify();
                }),
            )
            // Focus before the menu opens so dismissing it returns input here;
            // the selection is kept for Copy. These listeners bubble before the
            // context menu's, so a forwarded press keeps the menu closed.
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    if this.forward_press(event, cell, window, cx) {
                        return;
                    }
                    window.focus(&this.focus, cx);
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.forward_press(event, cell, window, cx);
                }),
            )
            .on_scroll(cx.listener(move |this, event: &ScrollEvent, _, cx| {
                this.on_scroll(event, line_height, cx);
            }))
            .child(
                div().flex_1().min_h_0().p(px(PADDING)).child(
                    grid.children(self.render_cursor(cell, colors, focused))
                        .child(measure),
                ),
            )
            .children(self.render_status(cx))
            .context_menu(move |menu, window, cx| {
                let menu = mouse::build_menu(menu, &menu_view, cx);
                // Only SSH shells can be reconnected to their saved server.
                if reconnectable {
                    reconnect::append_reconnect(menu, &menu_view, window, cx)
                } else {
                    menu
                }
            })
    }
}

impl EntityInputHandler for ShellView {
    fn text_for_range(
        &mut self,
        _range: Range<usize>,
        _adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let end = self
            .marked
            .as_ref()
            .map_or(0, |text| text.encode_utf16().count());
        Some(UTF16Selection {
            range: end..end,
            reversed: false,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked
            .as_ref()
            .map(|text| 0..text.encode_utf16().count())
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        _range: Option<Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.insert_text(text, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked = (!new_text.is_empty()).then(|| new_text.to_owned());
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        // Place the IME candidate window at the terminal cursor.
        let cell = Self::cell_size(
            window,
            cx.theme().mono_font_family.clone(),
            cx.theme().mono_font_size,
        );
        let (row, col) = self.parser.screen().cursor_position();
        let origin: Point<Pixels> = element_bounds.origin
            + point(cell.width * f32::from(col), cell.height * f32::from(row));
        Some(Bounds::new(origin, cell))
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}
