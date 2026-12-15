// SPDX-License-Identifier: MIT OR Apache-2.0

//! Quotes and callouts (D90): which bytes are the `>` that marks a line
//! of a quote, and for a quote that opens with `[!kind]`, a callout as
//! Obsidian writes it, which bytes name its kind. The widget draws a
//! marker as a bar away from the caret and a kind in its own colour.

use super::{TextStyle, line_end, line_of};
use std::ops::Range;

/// The longest word a callout's kind may be, in bytes: longer text
/// between `[!` and `]` is taken for text.
const MAX_KIND_BYTES: usize = 32;

/// The kind of callout a byte belongs to, which decides its colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub(crate) enum Callout {
    /// No callout: text, or a plain quote.
    #[default]
    None,
    /// Something to know: `note`, `info`, `tip` and the like.
    Info,
    /// Something that went well: `success`, `done`.
    Success,
    /// Something to be careful with: `warning`, `caution`.
    Warning,
    /// Something wrong or harmful: `danger`, `error`, `bug`.
    Danger,
    /// A kind Pothi gives no colour of its own, `quote` among them.
    Other,
}

impl Callout {
    /// The callout a kind word names, whatever the case of its letters,
    /// by the kinds Obsidian knows; any other word is a callout too.
    fn named(kind: &str) -> Self {
        match kind.to_ascii_lowercase().as_str() {
            "note" | "info" | "todo" | "abstract" | "summary" | "tldr" | "tip" | "hint"
            | "important" | "example" | "question" | "help" | "faq" => Self::Info,
            "success" | "check" | "done" => Self::Success,
            "warning" | "caution" | "attention" => Self::Warning,
            "danger" | "error" | "bug" | "failure" | "fail" | "missing" => Self::Danger,
            _ => Self::Other,
        }
    }
}

/// A quote that covers the line being marked.
struct OpenQuote {
    /// The last line it covers.
    last_line: usize,
    callout: Callout,
}

/// Marks the `>` of every line of each of `quotes` (their source ranges,
/// in the order they start) and, where a quote opens as a callout, its
/// `[!kind]`: the brackets as markup, the kind word bold in the
/// callout's colour, which its markers carry too.
///
/// One pass over the lines the quotes cover: of the `>` a line starts
/// with, the first belongs to the outermost quote open there, the next
/// to the one inside it, and so on, so a line continued without its
/// markers and a `>` inside a code block mark nothing more than they
/// hold. A quote that starts after a list's marker (`- > text`) has its
/// first `>` where it starts.
pub(super) fn mark(
    text: &str,
    starts: &[usize],
    quotes: &[Range<usize>],
    styles: &mut [TextStyle],
) {
    let bytes = text.as_bytes();
    let mut open: Vec<OpenQuote> = Vec::new();
    let mut next = 0;
    let Some(first) = quotes.first() else {
        return;
    };
    let mut line = line_of(starts, first.start);
    while line < starts.len() && (next < quotes.len() || !open.is_empty()) {
        if open.is_empty() {
            // Nothing is open: go on at the next quote's first line.
            line = line.max(line_of(starts, quotes[next].start));
        }
        let opened_here = open.len();
        while let Some(quote) = quotes.get(next)
            && line_of(starts, quote.start) == line
        {
            let callout = callout_at(text, quote.start, styles);
            open.push(OpenQuote {
                last_line: line_of(starts, quote.end.saturating_sub(1).max(quote.start)),
                callout,
            });
            next += 1;
        }
        let mut markers = 0;
        for at in starts[line]..line_end(text, starts[line]) {
            match bytes[at] {
                b' ' | b'\t' => {}
                b'>' if markers < open.len() => {
                    mark_marker(&mut styles[at], open[markers].callout);
                    markers += 1;
                }
                _ => break,
            }
        }
        for (quote, opened) in quotes[next - (open.len() - opened_here)..next]
            .iter()
            .zip(&open[opened_here..])
        {
            if bytes.get(quote.start) == Some(&b'>') {
                mark_marker(&mut styles[quote.start], opened.callout);
            }
        }
        while open.last().is_some_and(|quote| quote.last_line <= line) {
            open.pop();
        }
        line += 1;
    }
}

/// Marks one byte as a quote's `>`, of a callout of kind `callout`.
fn mark_marker(style: &mut TextStyle, callout: Callout) {
    style.quote_marker = true;
    style.callout = callout;
}

/// The callout the quote starting at `start` opens with, when its first
/// line reads `> [!kind]`, with `+` or `-` (Obsidian's fold signs) and a
/// title after it or nothing: marks `[!`, `]` and the sign as markup and
/// the kind word bold in the callout's colour. [`Callout::None`], and
/// nothing marked, for any other quote.
fn callout_at(text: &str, start: usize, styles: &mut [TextStyle]) -> Callout {
    let line = &text[start..line_end(text, start)];
    let Some(after_marker) = line.strip_prefix('>') else {
        return Callout::None;
    };
    let after_marker = after_marker.strip_prefix(' ').unwrap_or(after_marker);
    let Some(named) = after_marker.strip_prefix("[!") else {
        return Callout::None;
    };
    let Some(kind_len) = named
        .bytes()
        .take(MAX_KIND_BYTES + 1)
        .position(|byte| byte == b']')
    else {
        return Callout::None;
    };
    let kind = &named[..kind_len];
    let is_word = !kind.is_empty()
        && kind
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
    let rest = &named[kind_len + 1..];
    let sign = usize::from(rest.starts_with(['+', '-']));
    let ends = rest[sign..].is_empty() || rest[sign..].starts_with([' ', '\t']);
    if !is_word || !ends {
        return Callout::None;
    }
    let callout = Callout::named(kind);
    let opens = start + (line.len() - named.len()) - 2;
    let kind_at = opens + 2;
    let closes = kind_at + kind_len;
    for style in &mut styles[opens..kind_at] {
        style.markup = true;
    }
    for style in &mut styles[kind_at..closes] {
        style.strong = true;
        style.callout = callout;
    }
    for style in &mut styles[closes..=closes + sign] {
        style.markup = true;
    }
    callout
}

#[cfg(test)]
mod tests;
