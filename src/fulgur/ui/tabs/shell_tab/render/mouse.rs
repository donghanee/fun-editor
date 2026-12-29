// Modified for Fun Editor. Original Fulgur license and notices apply.
//! Mouse text selection, edge auto-scroll, remote mouse clicks and the
//! right-click menu of the shell grid.
use super::PADDING;
use crate::fulgur::i18n::tr;
use crate::fulgur::ui::tabs::shell_tab::{ShellState, ShellView};
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::{
    AnyElement, Bounds, ClipboardItem, Context, DispatchPhase, Hsla, InteractiveElement,
    IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    ScrollEvent, Size, Styled, WeakEntity, Window, div, px,
};
use std::ops::Range;

/// Highest alpha of the selection tint, so text under it stays readable.
const SELECTION_ALPHA: f32 = 0.45;
/// Most lines one auto-scroll step of a selection drag moves.
const MAX_DRAG_SCROLL_LINES: f32 = 10.;

/// Grid row and nearest caret boundary under `position`.
///
/// Points above the grid map to the start of the first row and points below
/// it to the end of the last row, so a drag that leaves the grid in either
/// direction keeps selecting whole lines.
///
/// ### Arguments
/// - `bounds`: The grid bounds in window coordinates
/// - `cell`: The size of one cell
/// - `rows`: Rows on the screen
/// - `cols`: Columns on the screen
/// - `position`: The pointer in window coordinates
///
/// ### Returns
/// - `(u16, u16)`: The row and the caret boundary in `0..=cols`
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "both values are clamped to the grid size first"
)]
fn grid_point(
    bounds: Bounds<Pixels>,
    cell: Size<Pixels>,
    rows: u16,
    cols: u16,
    position: Point<Pixels>,
) -> (u16, u16) {
    let rows = rows.max(1);
    let y = f32::from(position.y - bounds.origin.y) / f32::from(cell.height).max(1.);
    let x = f32::from(position.x - bounds.origin.x) / f32::from(cell.width).max(1.);
    if y.is_nan() || y < 0. {
        return (0, 0);
    }
    let row = y.floor();
    if row >= f32::from(rows) {
        return (rows - 1, cols);
    }
    let col = if x.is_nan() {
        0.
    } else {
        x.round().clamp(0., f32::from(cols))
    };
    (row as u16, col as u16)
}

/// Zero-based row and column of the complete cell under `position`.
///
/// Unlike [`grid_point`], nothing is clamped: points in the padding, past the
/// last column or row, or over a partial cell at the right or bottom edge
/// report no cell.
///
/// ### Arguments
/// - `bounds`: The grid bounds in window coordinates
/// - `cell`: The size of one cell
/// - `rows`: Rows on the screen
/// - `cols`: Columns on the screen
/// - `position`: The pointer in window coordinates
///
/// ### Returns
/// - `Some((u16, u16))`: The row and column of a whole rendered cell
/// - `None`: The pointer is not over a whole rendered cell
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "both values are below the u16 grid size and not negative"
)]
fn full_cell(
    bounds: Bounds<Pixels>,
    cell: Size<Pixels>,
    rows: u16,
    cols: u16,
    position: Point<Pixels>,
) -> Option<(u16, u16)> {
    let (width, height) = (f32::from(cell.width), f32::from(cell.height));
    let x = f32::from(position.x - bounds.origin.x);
    let y = f32::from(position.y - bounds.origin.y);
    if width.is_nan() || height.is_nan() || width <= 0. || height <= 0. {
        return None;
    }
    if x.is_nan() || y.is_nan() || x < 0. || y < 0. {
        return None;
    }
    // Only cells that fit whole in both the laid-out grid and the screen.
    let fit_cols = (f32::from(bounds.size.width) / width)
        .floor()
        .min(f32::from(cols));
    let fit_rows = (f32::from(bounds.size.height) / height)
        .floor()
        .min(f32::from(rows));
    let (col, row) = ((x / width).floor(), (y / height).floor());
    if col < fit_cols && row < fit_rows {
        Some((row as u16, col as u16))
    } else {
        None
    }
}

/// Lines one auto-scroll step moves while a selection drag is at `position`.
///
/// The zone starts where the rows end, so dragging onto the first or last
/// row never scrolls. Above the first row scrolls back into history and
/// below the last row, including a partial row and the padding, scrolls
/// toward the newest output. Each further row of distance adds a line, up to
/// [`MAX_DRAG_SCROLL_LINES`].
///
/// ### Arguments
/// - `bounds`: The grid bounds in window coordinates
/// - `cell`: The size of one cell
/// - `rows`: Rows on the screen
/// - `position`: The pointer in window coordinates
///
/// ### Returns
/// - `i32`: Positive lines move back in time, negative lines toward the
///   bottom and `0` stops scrolling
#[allow(
    clippy::cast_possible_truncation,
    reason = "the line count is clamped to a few lines first"
)]
fn drag_scroll_lines(
    bounds: Bounds<Pixels>,
    cell: Size<Pixels>,
    rows: u16,
    position: Point<Pixels>,
) -> i32 {
    let height = f32::from(cell.height);
    let y = f32::from(position.y - bounds.origin.y);
    if height.is_nan() || height <= 0. || y.is_nan() {
        return 0;
    }
    // Rows past the laid-out height are clipped, so the zone starts there.
    let bottom = (height * f32::from(rows.max(1))).min(f32::from(bounds.size.height));
    let (distance, direction) = if y < 0. {
        (-y, 1)
    } else if y >= bottom {
        (y - bottom, -1)
    } else {
        return 0;
    };
    let lines = (distance / height)
        .floor()
        .clamp(0., MAX_DRAG_SCROLL_LINES - 1.)
        + 1.;
    direction * lines as i32
}

/// Edge auto-scroll step that may keep running beside a wheel turn.
///
/// A wheel turned against the edge direction takes over, so the timer stops
/// until the pointer moves again.
///
/// ### Arguments
/// - `edge`: The step from [`drag_scroll_lines`] at the wheel's pointer
/// - `wheel`: The vertical wheel delta; positive moves back in time
///
/// ### Returns
/// - `i32`: `edge`, or `0` when the wheel goes the other way
fn edge_with_wheel(edge: i32, wheel: f32) -> i32 {
    let against = (wheel > 0. && edge < 0) || (wheel < 0. && edge > 0);
    if against { 0 } else { edge }
}

impl ShellView {
    /// Whole cell under `position`, once the grid has been laid out.
    fn cell_hit(&self, position: Point<Pixels>, cell: Size<Pixels>) -> Option<(u16, u16)> {
        let bounds = self.grid_bounds?;
        let (rows, cols) = self.size();
        full_cell(bounds, cell, rows, cols, position)
    }

    /// Send a press to a remote program that asked for mouse input.
    ///
    /// A sent press is consumed: it stops propagation so neither the local
    /// selection nor the right-click menu starts. Shift, visible history and
    /// presses off the whole cells stay local.
    ///
    /// ### Arguments
    /// - `event`: The press
    /// - `cell`: The size of one cell
    /// - `window`: The window showing the shell
    /// - `cx`: The shell context
    ///
    /// ### Returns
    /// - `true`: The press went to the remote program
    /// - `false`: The press is left to the local handlers
    pub(super) fn forward_press(
        &mut self,
        event: &MouseDownEvent,
        cell: Size<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(hit) = self.cell_hit(event.position, cell) else {
            return false;
        };
        if !self.report_mouse_press(event.button, hit, event.modifiers) {
            return false;
        }
        window.focus(&self.focus, cx);
        cx.stop_propagation();
        cx.notify();
        true
    }

    /// Grid point under `position`, once the grid has been laid out.
    pub(super) fn grid_hit(
        &self,
        position: Point<Pixels>,
        cell: Size<Pixels>,
    ) -> Option<(u16, u16)> {
        let bounds = self.grid_bounds?;
        let (rows, cols) = self.size();
        Some(grid_point(bounds, cell, rows, cols, position))
    }

    /// Whether a press at `position` lands on the grid or its padding.
    pub(super) fn grid_contains(&self, position: Point<Pixels>) -> bool {
        self.grid_bounds
            .is_some_and(|bounds| bounds.dilate(px(PADDING)).contains(&position))
    }

    /// Auto-scroll step of a selection drag at `position`, see
    /// [`drag_scroll_lines`].
    fn drag_scroll(&self, position: Point<Pixels>, cell: Size<Pixels>) -> i32 {
        self.grid_bounds.map_or(0, |bounds| {
            drag_scroll_lines(bounds, cell, self.size().0, position)
        })
    }

    /// Scroll the history under a selection drag, wherever the wheel turns.
    ///
    /// The head follows the pointer, and the edge timer keeps scrolling only
    /// while the pointer stays past an edge and the wheel does not oppose it.
    fn drag_wheel(&mut self, event: &ScrollEvent, cell: Size<Pixels>, cx: &mut Context<Self>) {
        let wheel = f32::from(event.delta.pixel_delta(cell.height).y);
        let lines = self.wheel_lines(event, cell.height);
        self.scroll_lines(lines, cx);
        if let Some((row, col)) = self.grid_hit(event.position, cell) {
            self.extend_selection(row, col, cx);
        }
        let edge = self.drag_scroll(event.position, cell);
        self.set_drag_scroll(edge_with_wheel(edge, wheel), cx);
    }
}

/// Fill the right-click menu: Copy, Paste, Select visible text and Select all
/// text, which includes the retained history.
///
/// ### Arguments
/// - `menu`: The empty popup menu
/// - `view`: The shell the commands act on
/// - `cx`: The menu context
///
/// ### Returns
/// - `PopupMenu`: The menu with its items, disabled where they do not apply
pub(super) fn build_menu(
    menu: PopupMenu,
    view: &WeakEntity<ShellView>,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let clipboard_text = cx
        .read_from_clipboard()
        .and_then(|item| item.text())
        .is_some_and(|text| !text.is_empty());
    // Copy what was selected when the menu opened, even if output replaces
    // the highlighted text while the menu is open.
    let (copied, can_paste) = view.upgrade().map_or((None, false), |shell| {
        let shell = shell.read(cx);
        (
            shell.selected_text().map(str::to_owned),
            shell.state == ShellState::Running && clipboard_text,
        )
    });
    let (paste, select, select_all) = (view.clone(), view.clone(), view.clone());
    menu.item(
        PopupMenuItem::new(tr("Copy", "복사"))
            .disabled(copied.is_none())
            .on_click(move |_, _, cx| {
                if let Some(text) = &copied {
                    cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                }
            }),
    )
    .item(
        PopupMenuItem::new(tr("Paste", "붙여넣기"))
            .disabled(!can_paste)
            .on_click(move |_, _, cx| {
                let _ = paste.update(cx, ShellView::paste);
            }),
    )
    .separator()
    .item(
        PopupMenuItem::new(tr("Select visible text", "화면 내용 선택")).on_click(
            move |_, _, cx| {
                let _ = select.update(cx, ShellView::select_visible);
            },
        ),
    )
    .item(
        PopupMenuItem::new(tr("Select all text", "전체 내용 선택")).on_click(move |_, _, cx| {
            let _ = select_all.update(cx, ShellView::select_all);
        }),
    )
}

/// Selection tint from the theme, kept translucent over terminal text.
pub(super) fn selection_color(theme: Hsla) -> Hsla {
    Hsla {
        a: theme.a.min(SELECTION_ALPHA),
        ..theme
    }
}

/// Highlight of the selected columns of one row.
pub(super) fn render_selection(
    row: u16,
    cols: Range<u16>,
    cell: Size<Pixels>,
    color: Hsla,
) -> AnyElement {
    div()
        .debug_selector(move || format!("shell-selection-{row}"))
        .absolute()
        .left(cell.width * f32::from(cols.start))
        .top(cell.height * f32::from(row))
        .w(cell.width * f32::from(cols.end.saturating_sub(cols.start)))
        .h(cell.height)
        .bg(color)
        .into_any_element()
}

/// Follow a selection drag anywhere in the window, including releases
/// outside the grid, and report releases of forwarded remote presses.
///
/// Registered while the grid paints. Capture-phase listeners see the pointer
/// even when another element handles it; the shell's own drag state decides
/// whether a pointer event belongs to a selection. Only a local selection
/// drag that moves past the first or last row auto-scrolls the history.
/// While it lasts the drag also takes every wheel turn in the window, once,
/// so neither the shell's own wheel handler nor the control under the
/// pointer scrolls.
///
/// ### Arguments
/// - `window`: The window being painted
/// - `view`: The shell whose selection follows the pointer
/// - `cell`: The size of one cell
pub(super) fn track_drag(window: &mut Window, view: &WeakEntity<ShellView>, cell: Size<Pixels>) {
    window.on_mouse_event({
        let view = view.clone();
        move |event: &MouseMoveEvent, phase, _, cx| {
            if phase != DispatchPhase::Capture {
                return;
            }
            let _ = view.update(cx, |shell, cx| {
                if !shell.is_selecting() {
                    return;
                }
                if event.pressed_button != Some(MouseButton::Left) {
                    // The release happened where no event reached the window.
                    shell.end_selection();
                    return;
                }
                if let Some((row, col)) = shell.grid_hit(event.position, cell) {
                    shell.extend_selection(row, col, cx);
                }
                // Holding the pointer past an edge keeps scrolling; moving
                // back over the rows stops it.
                let lines = shell.drag_scroll(event.position, cell);
                shell.set_drag_scroll(lines, cx);
            });
        }
    });
    window.on_mouse_event({
        let view = view.clone();
        move |event: &MouseUpEvent, phase, _, cx| {
            if phase != DispatchPhase::Capture {
                return;
            }
            let _ = view.update(cx, |shell, cx| {
                // The shell pairs this with a forwarded press, if any.
                let hit = shell.cell_hit(event.position, cell);
                shell.report_mouse_release(event.button, hit, event.modifiers);
                if event.button != MouseButton::Left || !shell.is_selecting() {
                    return;
                }
                if let Some((row, col)) = shell.grid_hit(event.position, cell) {
                    shell.extend_selection(row, col, cx);
                }
                shell.end_selection();
            });
        }
    });
    window.on_mouse_event({
        let view = view.clone();
        move |event: &ScrollEvent, phase, _, cx| {
            if phase != DispatchPhase::Capture {
                return;
            }
            let _ = view.update(cx, |shell, cx| {
                if shell.is_selecting() {
                    shell.drag_wheel(event, cell, cx);
                    cx.stop_propagation();
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{drag_scroll_lines, edge_with_wheel, grid_point};
    use gpui_kit::{Bounds, point, px, size};

    fn grid() -> Bounds<gpui_kit::Pixels> {
        Bounds::new(point(px(100.), px(50.)), size(px(80.), px(40.)))
    }

    fn at(x: f32, y: f32) -> (u16, u16) {
        // 8 columns of 10px and 4 rows of 10px.
        grid_point(grid(), size(px(10.), px(10.)), 4, 8, point(px(x), px(y)))
    }

    #[test]
    fn picks_the_row_and_nearest_caret_boundary() {
        assert_eq!(at(100., 50.), (0, 0));
        assert_eq!(at(104., 55.), (0, 0));
        assert_eq!(at(106., 55.), (0, 1));
        assert_eq!(at(134., 79.), (2, 3));
        assert_eq!(at(179., 89.), (3, 8));
    }

    #[test]
    fn clamps_points_outside_the_grid() {
        assert_eq!(
            at(140., 10.),
            (0, 0),
            "above selects to the first row start"
        );
        assert_eq!(at(140., 500.), (3, 8), "below selects to the last row end");
        assert_eq!(at(20., 65.), (1, 0), "left clamps to the first column");
        assert_eq!(at(900., 65.), (1, 8), "right clamps to the row end");
    }

    fn scroll_at(y: f32) -> i32 {
        // 4 rows of 10px from y = 50 to 90.
        drag_scroll_lines(grid(), size(px(10.), px(10.)), 4, point(px(140.), px(y)))
    }

    #[test]
    fn drag_scroll_stays_off_over_the_rows() {
        assert_eq!(scroll_at(50.), 0, "the top of the first row");
        assert_eq!(scroll_at(55.), 0);
        assert_eq!(scroll_at(89.9), 0, "the bottom of the last row");
        assert_eq!(
            drag_scroll_lines(grid(), size(px(10.), px(10.)), 4, point(px(-500.), px(70.))),
            0,
            "only the vertical position counts"
        );
    }

    #[test]
    fn drag_scroll_speeds_up_past_the_edges() {
        assert_eq!(scroll_at(49.9), 1, "just above moves back into history");
        assert_eq!(scroll_at(44.), 1, "the top padding");
        assert_eq!(scroll_at(40.), 2);
        assert_eq!(scroll_at(25.), 3);
        assert_eq!(scroll_at(90.), -1, "just below moves toward the bottom");
        assert_eq!(scroll_at(96.), -1, "the bottom padding");
        assert_eq!(scroll_at(100.), -2);
        assert_eq!(scroll_at(115.), -3);
    }

    #[test]
    fn drag_scroll_is_capped() {
        assert_eq!(scroll_at(-1e6), 10);
        assert_eq!(scroll_at(1e6), -10);
        assert_eq!(scroll_at(f32::INFINITY), -10);
        assert_eq!(scroll_at(f32::NEG_INFINITY), 10);
    }

    #[test]
    fn drag_scroll_starts_below_the_laid_out_rows() {
        let cell = size(px(10.), px(10.));
        // A partial row under the last whole row belongs to the zone.
        let tall = Bounds::new(point(px(100.), px(50.)), size(px(80.), px(45.)));
        assert_eq!(
            drag_scroll_lines(tall, cell, 4, point(px(140.), px(89.))),
            0
        );
        assert_eq!(
            drag_scroll_lines(tall, cell, 4, point(px(140.), px(92.))),
            -1
        );
        // Rows clipped by a short grid do not delay the zone.
        let short = Bounds::new(point(px(100.), px(50.)), size(px(80.), px(25.)));
        assert_eq!(
            drag_scroll_lines(short, cell, 4, point(px(140.), px(76.))),
            -1
        );
    }

    #[test]
    fn drag_scroll_ignores_degenerate_input() {
        let bounds = grid();
        let at = point(px(140.), px(10.));
        assert_eq!(drag_scroll_lines(bounds, size(px(0.), px(0.)), 4, at), 0);
        assert_eq!(
            drag_scroll_lines(bounds, size(px(10.), px(f32::NAN)), 4, at),
            0
        );
        assert_eq!(scroll_at(f32::NAN), 0);
        assert_eq!(
            drag_scroll_lines(bounds, size(px(10.), px(10.)), 0, point(px(140.), px(55.))),
            0,
            "an empty screen still has one row"
        );
    }

    #[test]
    fn wheel_keeps_only_a_compatible_edge_scroll() {
        assert_eq!(edge_with_wheel(3, 12.), 3, "both move back in time");
        assert_eq!(edge_with_wheel(-2, -12.), -2, "both move toward the bottom");
        assert_eq!(edge_with_wheel(3, -12.), 0, "a wheel down stops the climb");
        assert_eq!(edge_with_wheel(-2, 12.), 0, "a wheel up stops the descent");
        assert_eq!(edge_with_wheel(4, 0.), 4, "a sideways turn changes nothing");
        assert_eq!(edge_with_wheel(0, 12.), 0, "over the rows nothing scrolls");
        assert_eq!(edge_with_wheel(-1, f32::NAN), -1);
    }

    #[test]
    fn ignores_degenerate_cells() {
        let bounds = grid();
        let zero = size(px(0.), px(0.));
        assert_eq!(
            grid_point(bounds, zero, 0, 0, point(px(0.), px(0.))),
            (0, 0)
        );
        assert_eq!(
            grid_point(bounds, zero, 0, 3, point(px(500.), px(500.))),
            (0, 3)
        );
    }
}
