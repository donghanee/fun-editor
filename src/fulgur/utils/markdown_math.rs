//! Match the math constructs used by GPUI's Markdown parser.
use markdown::{
    ParseOptions,
    mdast::{InlineMath, Node},
};
use std::ops::Range;

pub(crate) fn parse_options() -> ParseOptions {
    let mut options = ParseOptions::gfm();
    options.constructs.math_text = true;
    options.constructs.math_flow = true;
    options
}

/// Two prices can parse as a single math span. Treat loose single dollars and
/// closing dollars followed by a digit as prose, preserving the original markup.
pub(crate) fn is_inline_formula(source: &str, math: &InlineMath) -> bool {
    let Some(pos) = &math.position else {
        return false;
    };
    let raw = &source[pos.start.offset..pos.end.offset];
    raw.starts_with("$$")
        || !(raw[1..].starts_with(char::is_whitespace)
            || raw[..raw.len() - 1].ends_with(char::is_whitespace)
            || source[pos.end.offset..].starts_with(|c: char| c.is_ascii_digit()))
}

/// Internal info string for preview fences. Their contents include the exact
/// author-written delimiters for selection, copying and parse-error fallback.
pub(crate) const BRACKET_FENCE: &str = "fun-editor-bracket-math";

pub(crate) fn bracket_body(source: &str) -> Option<&str> {
    Some(source.strip_prefix(r"\[")?.strip_suffix(r"\]")?.trim())
}

/// Locate display delimiters in Markdown prose. A backslash in a code span,
/// code block, existing math block or HTML block cannot start an equation.
fn bracket_blocks(ast: &Node, source: &str) -> Vec<Range<usize>> {
    fn collect_text(node: &Node, spans: &mut Vec<Range<usize>>) {
        if let Node::Text(text) = node
            && let Some(pos) = &text.position
        {
            spans.push(pos.start.offset..pos.end.offset);
        } else if let Some(children) = node.children() {
            for child in children {
                collect_text(child, spans);
            }
        }
    }

    let mut spans = Vec::new();
    collect_text(ast, &mut spans);
    let in_text = |offset| {
        let i = spans.partition_point(|r| r.end <= offset);
        spans.get(i).is_some_and(|r| r.contains(&offset))
    };

    let mut blocks = Vec::new();
    let mut open = None;
    let mut offset = 0;
    for line in source.split_inclusive('\n') {
        let content = line.trim_end_matches(['\n', '\r', ' ', '\t']);
        let trimmed = content.trim_start_matches([' ', '\t', '>']);
        let prefix = &content[..content.len() - trimmed.len()];
        let start = offset + prefix.len();
        let end = offset + content.len();
        offset += line.len();
        // Markdown text spans can start at the escaped bracket, past the backslash.
        if trimmed.starts_with(r"\[") && in_text(start + 1) {
            if trimmed == r"\[" {
                open = Some((start, prefix.bytes().filter(|&b| b == b'>').count()));
            } else if bracket_body(trimmed).is_some() && in_text(end - 1) {
                blocks.push(start..end);
                open = None;
            }
        } else if trimmed == r"\]"
            && in_text(start + 1)
            && let Some((start, quote_depth)) = open.take()
            && prefix.bytes().filter(|&b| b == b'>').count() == quote_depth
        {
            blocks.push(start..end);
        }
    }
    blocks
}

/// Fence bracketed equations for GPUI while keeping their original source
/// inside each fence and excluding their contents from image-path rewriting.
pub(crate) fn fence_bracket_blocks(
    ast: &Node,
    source: &str,
    replacements: &mut Vec<(usize, usize, String)>,
) {
    let blocks = bracket_blocks(ast, source);
    replacements.retain(|(start, end, _)| {
        let i = blocks.partition_point(|range| range.end <= *start);
        blocks.get(i).is_none_or(|range| range.start >= *end)
    });
    for range in blocks {
        let raw = &source[range.clone()];
        let prefix = source[..range.start]
            .rsplit('\n')
            .next()
            .unwrap_or_default();
        // A literal tilde line must not close the preview fence.
        let longest = raw
            .lines()
            .map(|line| {
                line.trim_start_matches([' ', '\t', '>'])
                    .bytes()
                    .take_while(|&b| b == b'~')
                    .count()
            })
            .max()
            .unwrap_or(0);
        let fence = "~".repeat(3.max(longest + 1));
        let opening = format!("{fence}{BRACKET_FENCE}\n{prefix}");
        replacements.push((range.start, range.start, opening));
        replacements.push((range.end, range.end, format!("\n{prefix}{fence}")));
    }
}
