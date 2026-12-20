//! A selection is a range of caret boundaries in the visible terminal grid.
use super::ShellView;
use gpui_kit::{ClipboardItem, Context};
use std::ops::Range;
use vt100::Screen;

type Boundary = (u16, u16);

pub(super) struct Selection {
    anchor: Boundary,
    head: Boundary,
    dragging: bool,
    text: String,
}

impl Selection {
    fn bounds(&self, screen: &Screen) -> (Boundary, Boundary) {
        let mut start = self.anchor.min(self.head);
        let mut end = self.anchor.max(self.head);
        if start != end {
            // A wide glyph occupies two cells but is one clipboard character.
            if screen
                .cell(start.0, start.1)
                .is_some_and(vt100::Cell::is_wide_continuation)
            {
                start.1 = start.1.saturating_sub(1);
            }
            if screen
                .cell(end.0, end.1)
                .is_some_and(vt100::Cell::is_wide_continuation)
            {
                end.1 += 1;
            }
        }
        (start, end)
    }

    fn contents(&self, screen: &Screen) -> String {
        let ((r0, c0), (r1, c1)) = self.bounds(screen);
        screen.contents_between(r0, c0, r1, c1)
    }

    pub(super) fn matches(&self, screen: &Screen) -> bool {
        self.anchor == self.head || self.contents(screen) == self.text
    }
}

impl ShellView {
    fn boundary(&self, row: u16, col: u16) -> Boundary {
        let (rows, cols) = self.size();
        (row.min(rows - 1), col.min(cols))
    }

    pub(super) fn begin_selection(&mut self, row: u16, col: u16, cx: &mut Context<Self>) {
        let anchor = self.boundary(row, col);
        self.selection = Some(Selection {
            anchor,
            head: anchor,
            dragging: true,
            text: String::new(),
        });
        cx.notify();
    }

    pub(super) fn extend_selection(&mut self, row: u16, col: u16, cx: &mut Context<Self>) {
        let head = self.boundary(row, col);
        if let Some(selection) = &mut self.selection
            && selection.dragging
            && selection.head != head
        {
            selection.head = head;
            selection.text = selection.contents(self.parser.screen());
            cx.notify();
        }
    }

    pub(super) fn end_selection(&mut self) {
        if let Some(selection) = &mut self.selection {
            selection.dragging = false;
            if selection.anchor == selection.head {
                self.selection = None;
            }
        }
    }

    pub(super) fn is_selecting(&self) -> bool {
        self.selection.as_ref().is_some_and(|s| s.dragging)
    }

    pub(super) fn selection_columns(&self, row: u16) -> Option<Range<u16>> {
        let ((r0, c0), (r1, c1)) = self.selection.as_ref()?.bounds(self.parser.screen());
        if !(r0..=r1).contains(&row) {
            return None;
        }
        let start = if row == r0 { c0 } else { 0 };
        let end = if row == r1 { c1 } else { self.size().1 };
        (start < end).then_some(start..end)
    }

    pub(super) fn selected_text(&self) -> Option<&str> {
        self.selection
            .as_ref()
            .map(|s| s.text.as_str())
            .filter(|s| !s.is_empty())
    }

    pub(super) fn copy_selection(&self, cx: &mut Context<Self>) {
        if let Some(text) = self.selected_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
        }
    }

    pub(super) fn select_visible(&mut self, cx: &mut Context<Self>) {
        let screen = self.parser.screen();
        let (rows, cols) = screen.size();
        // Exclude unused rows beneath the prompt from the clipboard.
        let last = (0..rows).rev().find_map(|row| {
            (0..cols).rev().find_map(|col| {
                let cell = screen.cell(row, col)?;
                cell.has_contents().then(|| {
                    (
                        row,
                        col.saturating_add(if cell.is_wide() { 2 } else { 1 })
                            .min(cols),
                    )
                })
            })
        });
        self.begin_selection(0, 0, cx);
        if let Some((row, col)) = last {
            self.extend_selection(row, col, cx);
        }
        self.end_selection();
    }
}
