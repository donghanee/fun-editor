//! Mouse text selection, remote mouse clicks and the right-click menu of the
//! shell grid.
use super::PADDING;
use crate::fulgur::i18n::tr;
use crate::fulgur::ui::tabs::shell_tab::{ShellState, ShellView};
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::{
    AnyElement, Bounds, ClipboardItem, Context, DispatchPhase, Hsla, InteractiveElement,
    IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Size,
    Styled, WeakEntity, Window, div, px,
};
use std::ops::Range;

/// Highest alpha of the selection tint, so text under it stays readable.
const SELECTION_ALPHA: f32 = 0.45;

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
}

/// Fill the right-click menu: Copy, Paste and Select visible text.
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
    let (paste, select) = (view.clone(), view.clone());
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
/// whether a pointer event belongs to a selection.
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
                } else if let Some((row, col)) = shell.grid_hit(event.position, cell) {
                    shell.extend_selection(row, col, cx);
                }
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
}

#[cfg(test)]
mod tests {
    use super::grid_point;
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
