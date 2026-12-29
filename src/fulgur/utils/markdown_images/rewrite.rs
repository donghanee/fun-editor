// Modified for Funiz Editor. Original Fulgur license and notices apply.
use crate::fulgur::utils::markdown_math;
use std::borrow::Cow;
use std::ops::Range;

/// Only bracketed display math needs fences. GPUI resolves image paths at render time.
#[must_use]
pub fn prepare_math(source: &str) -> RewrittenMarkdown<'_> {
    let unchanged = RewrittenMarkdown {
        text: Cow::Borrowed(source),
        offsets: RewriteOffsets::default(),
    };
    let brackets = source.contains(r"\[") && source.contains(r"\]");
    if !brackets {
        return unchanged;
    }
    let Ok(ast) = markdown::to_mdast(source, &markdown_math::parse_options()) else {
        return unchanged;
    };

    let mut replacements: Vec<(usize, usize, String)> = Vec::new();
    markdown_math::fence_bracket_blocks(&ast, source, &mut replacements);
    if replacements.is_empty() {
        return unchanged;
    }

    let (text, offsets) = apply_replacements(source, &mut replacements);
    RewrittenMarkdown {
        text: Cow::Owned(text),
        offsets,
    }
}

/// Markdown prepared for display, with positions in the original document.
pub struct RewrittenMarkdown<'a> {
    /// The rewritten Markdown, borrowed when nothing was rewritten.
    pub text: Cow<'a, str>,
    /// Maps byte ranges of `text` back to the source it was rewritten from.
    pub offsets: RewriteOffsets,
}

/// A source span the rewrite replaced, and the length of its replacement.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RewrittenSpan {
    source: Range<usize>,
    rewritten_len: usize,
}

/// Translates byte ranges of rewritten Markdown back to its source.
///
/// Offsets account for replaced image references and inserted math fences.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RewriteOffsets {
    /// Replaced spans in ascending, non-overlapping source order.
    spans: Vec<RewrittenSpan>,
}

impl RewriteOffsets {
    #[must_use]
    pub fn preview_offset(&self, source: usize) -> usize {
        self.spans
            .iter()
            .take_while(|s| s.source.end <= source)
            .fold(source, |pos, span| {
                pos - span.source.len() + span.rewritten_len
            })
    }
    /// Map a byte range of the rewritten text to the same text in the source.
    ///
    /// ### Arguments
    /// - `range`: A byte range of the rewritten text
    ///
    /// ### Returns
    /// - `Some(Range<usize>)`: The range in the source holding the same bytes
    /// - `None`: The range overlaps a rewritten span, which has no
    ///   byte-for-byte counterpart in the source
    #[must_use]
    pub fn to_source(&self, range: Range<usize>) -> Option<Range<usize>> {
        // Bytes the replacements before `range` added to the rewritten text,
        // negative when they shortened it.
        let mut shift: isize = 0;
        for span in &self.spans {
            let rewritten_start = span.source.start.checked_add_signed(shift)?;
            if range.end <= rewritten_start {
                break;
            }
            if range.start < rewritten_start + span.rewritten_len {
                return None;
            }
            shift += span.rewritten_len.cast_signed() - span.source.len().cast_signed();
        }
        Some(range.start.checked_add_signed(-shift)?..range.end.checked_add_signed(-shift)?)
    }
}

/// Apply `(start, end, replacement)` edits to `source`, non-overlapping.
///
/// ### Arguments
/// - `source`: The original text.
/// - `replacements`: Byte-range edits; reordered in place by ascending start.
///
/// ### Returns
/// - `(String, RewriteOffsets)`: The edited text, and the offsets mapping it
///   back to `source` through the edits actually applied.
fn apply_replacements(
    source: &str,
    replacements: &mut [(usize, usize, String)],
) -> (String, RewriteOffsets) {
    replacements.sort_unstable_by_key(|&(start, _, _)| start);

    let mut output = String::with_capacity(source.len());
    let mut offsets = RewriteOffsets::default();
    let mut cursor = 0;
    for (start, end, replacement) in replacements.iter() {
        // Skip any edit that would overlap an already-applied one.
        if *start < cursor {
            continue;
        }
        output.push_str(&source[cursor..*start]);
        output.push_str(replacement);
        offsets.spans.push(RewrittenSpan {
            source: *start..*end,
            rewritten_len: replacement.len(),
        });
        cursor = *end;
    }
    output.push_str(&source[cursor..]);
    (output, offsets)
}

#[cfg(test)]
mod tests {
    use super::prepare_math;
    use std::borrow::Cow;

    #[test]
    fn leaves_images_and_inline_math_in_the_source_for_copying() {
        let source = r"가격 $5 ![map](map.png) 또는 $10. 수식 $\text{![raw](raw.png)}$.";
        assert!(matches!(prepare_math(source).text, Cow::Borrowed(_)));
    }

    #[test]
    fn bracket_math_leaves_verbatim_examples_and_unmatched_delimiters_alone() {
        for source in [
            "```latex\n\\[\nx\n\\]\n```",
            "    \\[\n    x\n    \\]",
            "code `a\n\\[\nx\n\\]\nb`",
            "$$\n\\[\nx\n\\]\n$$",
            "<pre>\n\\[\nx\n\\]\n</pre>",
            r"escaped \\[x\\] and ordinary \[brackets\]",
            "\\]\n\nunclosed\n\\[",
        ] {
            assert!(
                matches!(prepare_math(source).text, Cow::Borrowed(_)),
                "{source}"
            );
        }
    }

    #[test]
    fn bracket_math_keeps_images_literal_and_offsets_point_to_the_editor() {
        let source = "![앞](a.png)\r\n\r\n> \\[\r\n> \\text{![식](b.png)}\r\n> \\]\r\n\r\n- [ ] 뒤";
        let result = prepare_math(source);
        assert!(result.text.contains("![앞](a.png)"));
        assert!(result.text.contains("![식](b.png)"));
        assert!(result.text.contains("> ~~~fun-editor-bracket-math\n> \\["));
        for token in [r"\text", "[ ]"] {
            let offset = source.find(token).unwrap();
            let preview = result.text.find(token).unwrap();
            assert_eq!(result.offsets.preview_offset(offset), preview);
            assert_eq!(
                result.offsets.to_source(preview..preview + token.len()),
                Some(offset..offset + token.len())
            );
        }
    }
}
