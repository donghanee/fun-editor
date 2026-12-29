//! Read retained VT rows without cloning the screen or moving the user's viewport.
use vt100::Screen;

/// Row zero is the top of the live screen. History rows have negative indices.
pub(super) type Boundary = (i32, u16);

pub(super) fn top(screen: &Screen) -> i32 {
    -i32::try_from(screen.scrollback()).expect("scrollback is limited to 20,000 rows")
}

/// vt100 exposes only a viewport at a time. Restore it before the next frame.
fn with_viewport<T>(screen: &mut Screen, read: impl FnOnce(&mut Screen) -> T) -> T {
    let saved = screen.scrollback();
    let result = read(screen);
    screen.set_scrollback(saved);
    result
}

pub(super) fn contents(screen: &mut Screen, start: Boundary, end: Boundary) -> String {
    if start >= end || end.0 >= i32::from(screen.size().0) {
        return String::new();
    }
    with_viewport(screen, |screen| {
        let mut text = String::new();
        for row in start.0..=end.0 {
            screen.set_scrollback(row.min(0).unsigned_abs() as usize);
            let Ok(line) = u16::try_from(row - top(screen)) else {
                // The start of the range has already fallen out of history.
                return String::new();
            };
            // History retains its original width. A multi-row contents_between
            // call would truncate its rows to the current width after a resize.
            let from = if row == start.0 { start.1 } else { 0 };
            let to = if row == end.0 { end.1 } else { u16::MAX };
            text.push_str(&screen.contents_between(line, from, line, to));
            if row != end.0 && !screen.row_wrapped(line) {
                text.push('\n');
            }
        }
        text
    })
}

/// Exclude the unused rows below the prompt, including after a screen clear.
pub(super) fn text_range(screen: &mut Screen, all: bool) -> Option<(Boundary, Boundary)> {
    with_viewport(screen, |screen| {
        if all {
            screen.set_scrollback(usize::MAX);
        }
        let start = (top(screen), 0);
        if all {
            screen.set_scrollback(0);
        }
        let (rows, cols) = screen.size();
        loop {
            for row in (0..rows).rev() {
                let mut width = cols;
                while all && screen.cell(row, width).is_some() {
                    width += 1;
                }
                for col in (0..width).rev() {
                    if let Some(cell) = screen.cell(row, col)
                        && cell.has_contents()
                    {
                        let advance = if cell.is_wide() { 2 } else { 1 };
                        let end = (
                            top(screen) + i32::from(row),
                            col.saturating_add(advance).min(width),
                        );
                        return Some((start, end));
                    }
                }
            }
            if top(screen) == start.0 {
                return None;
            }
            screen.set_scrollback(screen.scrollback() + usize::from(rows));
        }
    })
}

/// Track a selection across a batch of PTY output. Only the live rows can
/// be redrawn. Include the last history row too, since vt100's offset can
/// saturate when a whole buffer of output arrives at once.
pub struct Output {
    alternate: bool,
    viewport: usize,
    tracking: bool,
    start: Boundary,
    end: Boundary,
    checked: Option<(Boundary, String)>,
}

impl Output {
    pub(super) fn watch(screen: &mut Screen, start: Boundary, end: Boundary) -> Self {
        let viewport = screen.scrollback();
        let check_from = start.max((-1, 0));
        let checked = (check_from < end).then(|| (check_from, contents(screen, check_from, end)));
        // vt100 increments a nonzero scrollback offset for each row that
        // leaves the live grid, even when the history buffer is full. Use
        // the smallest such offset to measure the movement during parsing.
        screen.set_scrollback(1);
        Self {
            alternate: screen.alternate_screen(),
            viewport,
            tracking: screen.scrollback() != 0,
            start,
            end,
            checked,
        }
    }

    pub(super) fn finish(self, screen: &mut Screen, dragging: bool) -> Option<i32> {
        if screen.alternate_screen() != self.alternate {
            return None;
        }
        let offset = screen.scrollback();
        screen.set_scrollback(usize::MAX);
        let retained = screen.scrollback();
        let added = if self.tracking {
            offset.saturating_sub(1)
        } else {
            // History was empty when the batch started.
            retained
        };
        screen.set_scrollback(if self.viewport != 0 || dragging {
            self.viewport + added
        } else {
            0
        });
        let shift = i32::try_from(added).ok()?;
        if (self.tracking && offset == 0) || self.start.0 - shift < -i32::try_from(retained).ok()? {
            return None;
        }
        if let Some(((row, col), before)) = self.checked {
            let end = (self.end.0 - shift, self.end.1);
            if contents(screen, (row - shift, col), end) != before {
                return None;
            }
        }
        Some(shift)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fulgur::settings::ShellSettings;

    #[test]
    fn preserves_wraps_across_pages_hard_breaks_and_empty_rows() {
        let mut parser = vt100::Parser::new(2, 5, 10);
        parser.process("ab\x1b[32mcdefghijkl\x1b[0m\r\n\r\n한글\r\nend".as_bytes());
        let screen = parser.screen_mut();
        screen.set_scrollback(2);
        let (start, end) = text_range(screen, true).unwrap();
        assert_eq!(screen.scrollback(), 2);
        assert_eq!(contents(screen, start, end), "abcdefghijkl\n\n한글\nend");
        assert_eq!(
            contents(screen, (start.0, 2), (1, 1)),
            "cdefghijkl\n\n한글\ne"
        );
        assert_eq!(screen.scrollback(), 2);
    }

    #[test]
    fn select_all_finds_the_last_retained_line_after_clear() {
        let mut parser = vt100::Parser::new(2, 8, 6);
        parser.process(b"one\r\ntwo\r\nthree\r\nfour\x1b[2J");
        let screen = parser.screen_mut();
        assert_eq!(text_range(screen, false), None);
        let (start, end) = text_range(screen, true).unwrap();
        assert_eq!(contents(screen, start, end), "one\ntwo");
        assert_eq!(screen.scrollback(), 0);
    }

    #[test]
    fn copies_retained_rows_at_their_original_width_after_narrowing() {
        let mut parser = vt100::Parser::new(2, 12, 8);
        parser.process("abcdefghijklm\r\n한글 테스트\r\na\r\nb".as_bytes());
        parser.screen_mut().set_size(2, 4);
        let screen = parser.screen_mut();
        let (start, end) = text_range(screen, true).unwrap();
        assert_eq!(
            contents(screen, start, end),
            "abcdefghijklm\n한글 테스트\na\nb"
        );
        parser.process(b"\x1b[2J");
        let screen = parser.screen_mut();
        let (start, end) = text_range(screen, true).unwrap();
        assert_eq!(contents(screen, start, end), "abcdefghijklm\n한글 테스트");
    }

    #[test]
    fn detects_eviction_even_when_the_scrollback_offset_is_already_at_its_limit() {
        let mut parser = vt100::Parser::new(2, 8, 1);
        parser.process(b"first\r\nsecond\r\nthird");
        parser.screen_mut().set_scrollback(1);
        let output = Output::watch(parser.screen_mut(), (-1, 0), (-1, 5));
        parser.process(b"\r\nfourth");
        assert_eq!(output.finish(parser.screen_mut(), false), None);
        assert_eq!(parser.screen().scrollback(), 1);
    }

    #[test]
    fn follows_a_retained_selection_while_full_history_rotates() {
        let mut parser = vt100::Parser::new(2, 8, 5);
        parser.process(b"1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7");
        parser.screen_mut().set_scrollback(2);
        let output = Output::watch(parser.screen_mut(), (-2, 0), (0, 1));
        parser.process(b"\r\n8\r\n9");
        let screen = parser.screen_mut();
        assert_eq!(output.finish(screen, true), Some(2));
        assert_eq!(screen.scrollback(), 4);
        assert_eq!(contents(screen, (-4, 0), (-2, 1)), "4\n5\n6");
        let output = Output::watch(screen, (-4, 0), (-2, 1));
        parser.process(b"\r\n10\r\n11");
        assert_eq!(output.finish(parser.screen_mut(), true), None);
    }

    #[test]
    fn copies_the_entire_configured_buffer_and_only_retained_rows() {
        let limit = ShellSettings::MAX_SCROLLBACK_LINES;
        let mut parser = vt100::Parser::new(3, 10, limit);
        let lines = (0..limit + 5)
            .map(|i| format!("{i:05} 한"))
            .collect::<Vec<_>>();
        parser.process(lines.join("\r\n").as_bytes());
        let screen = parser.screen_mut();
        screen.set_scrollback(123);
        let (start, end) = text_range(screen, true).unwrap();
        assert_eq!(contents(screen, start, end), lines[2..].join("\n"));
        assert_eq!(screen.scrollback(), 123);
    }

    #[test]
    fn one_row_windows_and_no_history_stay_in_bounds() {
        for limit in [0, 4] {
            let mut parser = vt100::Parser::new(1, 3, limit);
            parser.process(b"abc\r\ndef\r\ng\r\nend");
            let screen = parser.screen_mut();
            let (start, end) = text_range(screen, true).unwrap();
            let expected = if limit == 0 {
                "end"
            } else {
                "abc\ndef\ng\nend"
            };
            assert_eq!(contents(screen, start, end), expected);
            assert_eq!(screen.scrollback(), 0);
        }
    }
}
