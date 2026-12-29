// Modified for Fun Editor. Original Fulgur license and notices apply.
//! Selection spans the retained terminal buffer, independently of the viewport.
mod history;

use super::ShellView;
use gpui_kit::{ClipboardItem, Context, Subscription, Task, Window};
use history::{Boundary, top};
use std::{ops::Range, time::Duration};
use vt100::Screen;

const SCROLL_INTERVAL: Duration = Duration::from_millis(50);

/// Remember split wide glyphs while the cell is still on screen. Which side
/// of the glyph to include depends on the direction of the drag.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Caret {
    point: Boundary,
    inside_wide: bool,
}

impl Caret {
    fn at(screen: &Screen, row: u16, col: u16) -> Self {
        let (rows, cols) = screen.size();
        let (row, col) = (row.min(rows - 1), col.min(cols));
        Self {
            point: (top(screen) + i32::from(row), col),
            inside_wide: screen
                .cell(row, col)
                .is_some_and(vt100::Cell::is_wide_continuation),
        }
    }
}

#[derive(Default)]
struct Drag {
    lines: i32,
    timer: Option<Task<()>>,
    focus_subscriptions: Option<[Subscription; 2]>,
}

pub(super) struct Selection {
    anchor: Caret,
    head: Caret,
    drag: Option<Drag>,
    /// Materialize the selection on release, not on every mouse move.
    text: String,
}

impl Selection {
    fn bounds(&self) -> (Boundary, Boundary) {
        let start = self.anchor.min(self.head);
        let end = self.anchor.max(self.head);
        let (mut first, mut last) = (start.point, end.point);
        if first != last {
            if start.inside_wide {
                first.1 = first.1.saturating_sub(1);
            }
            if end.inside_wide {
                last.1 = last.1.saturating_add(1);
            }
        }
        (first, last)
    }

    fn contents(&self, screen: &mut Screen) -> String {
        let (start, end) = self.bounds();
        history::contents(screen, start, end)
    }

    pub(super) fn before_output(&self, screen: &mut Screen) -> history::Output {
        let (start, end) = self.bounds();
        history::Output::watch(screen, start, end)
    }

    pub(super) fn after_output(&mut self, screen: &mut Screen, output: history::Output) -> bool {
        let Some(shift) = output.finish(screen, self.drag.is_some()) else {
            return false;
        };
        self.anchor.point.0 -= shift;
        self.head.point.0 -= shift;
        true
    }
}

impl ShellView {
    pub(super) fn begin_selection(&mut self, row: u16, col: u16, cx: &mut Context<Self>) {
        let anchor = Caret::at(self.parser.screen(), row, col);
        self.selection = Some(Selection {
            anchor,
            head: anchor,
            drag: Some(Drag::default()),
            text: String::new(),
        });
        cx.notify();
    }

    pub(super) fn resume_selection(&mut self, row: u16, col: u16, cx: &mut Context<Self>) {
        let Some(selection) = &mut self.selection else {
            self.begin_selection(row, col, cx);
            return;
        };
        selection.drag = Some(Drag::default());
        selection.text.clear();
        self.extend_selection(row, col, cx);
    }

    /// A different tab or app may receive the mouse-up after a focus change.
    pub(super) fn watch_drag_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(drag) = self.selection.as_mut().and_then(|s| s.drag.as_mut()) {
            drag.focus_subscriptions = Some([
                cx.on_blur(&self.focus, window, |view, _, _| view.end_selection()),
                cx.observe_window_activation(window, |view, window, _| {
                    if !window.is_window_active() {
                        view.end_selection();
                    }
                }),
            ]);
        }
    }

    pub(super) fn extend_selection(&mut self, row: u16, col: u16, cx: &mut Context<Self>) {
        let head = Caret::at(self.parser.screen(), row, col);
        if let Some(selection) = &mut self.selection
            && selection.drag.is_some()
            && selection.head != head
        {
            selection.head = head;
            cx.notify();
        }
    }

    pub(super) fn end_selection(&mut self) {
        if let Some(selection) = &mut self.selection
            && selection.drag.take().is_some()
        {
            // A click alone leaves an invisible anchor for a later Shift-click.
            selection.text = selection.contents(self.parser.screen_mut());
        }
    }

    pub(super) fn is_selecting(&self) -> bool {
        self.selection.as_ref().is_some_and(|s| s.drag.is_some())
    }

    /// Scroll the history; positive values move back in time. A dragging
    /// head follows its viewport cell while a released selection stays put.
    pub(super) fn scroll_lines(&mut self, lines: i32, cx: &mut Context<Self>) -> bool {
        let screen = self.parser.screen_mut();
        if screen.alternate_screen() || lines == 0 {
            return false;
        }
        let old_top = top(screen);
        screen.set_scrollback(screen.scrollback().saturating_add_signed(lines as isize));
        if top(screen) == old_top {
            return false;
        }
        if let Some(selection) = &mut self.selection
            && selection.drag.is_some()
        {
            let (row, col) = selection.head.point;
            let row = u16::try_from(row - old_top).expect("drag head is on screen");
            selection.head = Caret::at(screen, row, col);
        }
        cx.notify();
        true
    }

    /// Only one timer per drag. Dropping the drag cancels the timer, including
    /// on release, input, resize, connection replacement or tab close.
    pub(super) fn set_drag_scroll(&mut self, lines: i32, cx: &mut Context<Self>) {
        let Some(drag) = self.selection.as_mut().and_then(|s| s.drag.as_mut()) else {
            return;
        };
        drag.lines = lines;
        if lines == 0 {
            drag.timer = None;
        } else if drag.timer.is_none() {
            drag.timer = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(SCROLL_INTERVAL).await;
                    let moved = this.update(cx, |view, cx| {
                        let lines = view.selection.as_ref()?.drag.as_ref()?.lines;
                        if !view.scroll_lines(lines, cx) {
                            view.set_drag_scroll(0, cx);
                            return None;
                        }
                        Some(())
                    });
                    if !matches!(moved, Ok(Some(()))) {
                        break;
                    }
                }
            }));
        }
    }

    pub(super) fn selection_columns(&self, row: u16) -> Option<Range<u16>> {
        let ((r0, c0), (r1, c1)) = self.selection.as_ref()?.bounds();
        let row = top(self.parser.screen()) + i32::from(row);
        if !(r0..=r1).contains(&row) {
            return None;
        }
        let start = if row == r0 { c0 } else { 0 };
        let cols = self.size().1;
        let end = if row == r1 { c1.min(cols) } else { cols };
        (start < end).then_some(start..end)
    }

    pub(super) fn selected_text(&self) -> Option<&str> {
        self.selection
            .as_ref()
            .map(|s| s.text.as_str())
            .filter(|s| !s.is_empty())
    }

    pub(super) fn copy_selection(&mut self, cx: &mut Context<Self>) {
        let Some(selection) = &self.selection else {
            return;
        };
        let text = if selection.drag.is_some() {
            selection.contents(self.parser.screen_mut())
        } else {
            selection.text.clone()
        };
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    pub(super) fn select_visible(&mut self, cx: &mut Context<Self>) {
        self.select_output(false, cx);
    }

    pub(super) fn select_all(&mut self, cx: &mut Context<Self>) {
        self.select_output(true, cx);
    }

    fn select_output(&mut self, all: bool, cx: &mut Context<Self>) {
        let screen = self.parser.screen_mut();
        self.selection = history::text_range(screen, all).map(|(start, end)| Selection {
            anchor: Caret {
                point: start,
                inside_wide: false,
            },
            head: Caret {
                point: end,
                inside_wide: false,
            },
            drag: None,
            text: if all {
                history::contents(screen, start, end)
            } else {
                // Keep "Select visible text" limited to the displayed columns.
                let last = u16::try_from(end.0 - start.0).expect("last visible row");
                screen.contents_between(0, 0, last, end.1)
            },
        });
        cx.notify();
    }
}
