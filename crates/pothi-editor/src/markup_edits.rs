// SPDX-License-Identifier: MIT OR Apache-2.0

//! The edits formatting commands make (D78): an inline style put around
//! the selected text or taken off it, the selection made a link, and a
//! line made a heading. Each is worked out from the lines and the
//! selection as one [`Replacement`], which the document applies as one
//! undo step.

use crate::Position;
use crate::list_edits::Replacement;
use std::ops::Range;

/// An inline style a formatting command puts around text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Markup {
    /// `**text**`, shown bold.
    Strong,
    /// `*text*`, shown in italics.
    Emphasis,
    /// `~~text~~`, shown struck through.
    Strikethrough,
    /// `` `text` ``, shown as code.
    Code,
}

impl Markup {
    /// What is written on each side of the text.
    fn marker(self) -> &'static str {
        match self {
            Self::Strong => "**",
            Self::Emphasis => "*",
            Self::Strikethrough => "~~",
            Self::Code => "`",
        }
    }

    /// Whether text between `before` and `after` has this style from the
    /// markers that end the one and start the other. Asterisks are
    /// counted, since strong and emphasis share them: two or three on
    /// each side hold a strong pair, one or three an emphasis pair.
    fn is_around(self, before: &str, after: &str) -> bool {
        let stars = || {
            let ending = before.len() - before.trim_end_matches('*').len();
            let starting = after.len() - after.trim_start_matches('*').len();
            ending.min(starting)
        };
        match self {
            Self::Strong => stars() >= 2,
            Self::Emphasis => stars() % 2 == 1,
            Self::Strikethrough | Self::Code => {
                before.ends_with(self.marker()) && after.starts_with(self.marker())
            }
        }
    }
}

/// A heading's level, 1 for the largest to 6.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HeadingLevel(u8);

impl HeadingLevel {
    /// Every level, largest heading first.
    pub const ALL: [Self; 6] = [Self(1), Self(2), Self(3), Self(4), Self(5), Self(6)];

    /// The level as a number, 1 to 6: how many `#` start the heading.
    #[must_use]
    pub fn number(self) -> u8 {
        self.0
    }
}

/// What a formatting command does to the text at the selection (D78).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Formatting {
    /// Puts an inline style around the selected text, or takes it off
    /// text that has it.
    Markup(Markup),
    /// Makes a link of the selected text.
    Link,
    /// Makes the caret's line a heading of this level, or plain text
    /// when it is one of that level.
    Heading(HeadingLevel),
}

impl Formatting {
    /// Every formatting, for listing their commands.
    pub const ALL: [Self; 11] = [
        Self::Markup(Markup::Strong),
        Self::Markup(Markup::Emphasis),
        Self::Markup(Markup::Strikethrough),
        Self::Markup(Markup::Code),
        Self::Link,
        Self::Heading(HeadingLevel(1)),
        Self::Heading(HeadingLevel(2)),
        Self::Heading(HeadingLevel(3)),
        Self::Heading(HeadingLevel(4)),
        Self::Heading(HeadingLevel(5)),
        Self::Heading(HeadingLevel(6)),
    ];

    /// The id of the formatting's command in keymaps, such as
    /// `editor.bold`.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Markup(Markup::Strong) => "editor.bold",
            Self::Markup(Markup::Emphasis) => "editor.italic",
            Self::Markup(Markup::Strikethrough) => "editor.strikethrough",
            Self::Markup(Markup::Code) => "editor.inline-code",
            Self::Link => "editor.link",
            Self::Heading(HeadingLevel(1)) => "editor.heading-1",
            Self::Heading(HeadingLevel(2)) => "editor.heading-2",
            Self::Heading(HeadingLevel(3)) => "editor.heading-3",
            Self::Heading(HeadingLevel(4)) => "editor.heading-4",
            Self::Heading(HeadingLevel(5)) => "editor.heading-5",
            Self::Heading(HeadingLevel(_)) => "editor.heading-6",
        }
    }
}

/// What `formatting` does at the selection (anchor, then head), a
/// heading on the head's line; `None` where it does not apply.
pub(crate) fn formatted(
    lines: &[String],
    selection: (Position, Position),
    formatting: Formatting,
) -> Option<Replacement> {
    match formatting {
        Formatting::Markup(markup) => toggled(lines, selection, markup),
        Formatting::Link => linked(lines, selection),
        Formatting::Heading(level) => headed(lines, selection.1.line, level, selection),
    }
}

/// A change within one line: `text` goes in the place of `replaced`, and
/// `selected` is selected afterwards.
struct LineChange {
    replaced: Range<usize>,
    text: String,
    selected: Range<usize>,
}

impl LineChange {
    /// The change as a replacement on `line`, the selection running the
    /// way `selection` (anchor, then head) did.
    fn on(self, line: usize, selection: (Position, Position)) -> Replacement {
        let at = |byte| Position::new(line, byte);
        let (anchor, head) = selection;
        let selection = if head < anchor {
            (at(self.selected.end), at(self.selected.start))
        } else {
            (at(self.selected.start), at(self.selected.end))
        };
        Replacement {
            start: at(self.replaced.start),
            end: at(self.replaced.end),
            text: self.text,
            selection,
        }
    }
}

/// The bytes of `line` the selection (anchor, then head) holds, less the
/// blanks at its ends, which markers never hug: `** text **` is no strong
/// text. A caret gives its own place. `None` for a selection that runs
/// over several lines, holds only blanks, or lies past the lines.
fn selected_text(lines: &[String], selection: (Position, Position)) -> Option<Range<usize>> {
    let (anchor, head) = selection;
    if anchor.line != head.line {
        return None;
    }
    let line = lines.get(head.line)?;
    let (from, to) = (anchor.byte.min(head.byte), anchor.byte.max(head.byte));
    let selected = line.get(from..to)?;
    let start = from + selected.len() - selected.trim_start().len();
    let end = to - (selected.len() - selected.trim_end().len());
    (from == to || start < end).then_some(start..end)
}

/// What toggling `markup` does to the selection (anchor, then head):
/// text that has the style loses its markers, whether they lie just
/// outside the selection or at its ends, and other text gains them, the
/// text staying selected. A caret between an empty pair of markers
/// removes the pair; anywhere else it gets a pair to type between.
/// `None` where it does not apply: a selection over several lines or of
/// blanks alone.
pub(crate) fn toggled(
    lines: &[String],
    selection: (Position, Position),
    markup: Markup,
) -> Option<Replacement> {
    let span = selected_text(lines, selection)?;
    let line = &lines[selection.1.line];
    let size = markup.marker().len();
    let inner = &line[span.clone()];
    let change = if markup.is_around(&line[..span.start], &line[span.end..]) {
        LineChange {
            replaced: span.start - size..span.end + size,
            text: inner.to_owned(),
            selected: span.start - size..span.end - size,
        }
    } else if inner.len() > 2 * size && markup.is_around(inner, inner) {
        LineChange {
            replaced: span.clone(),
            text: inner[size..inner.len() - size].to_owned(),
            selected: span.start..span.end - 2 * size,
        }
    } else {
        let marker = markup.marker();
        LineChange {
            replaced: span.clone(),
            text: format!("{marker}{inner}{marker}"),
            selected: span.start + size..span.end + size,
        }
    };
    Some(change.on(selection.1.line, selection))
}

/// What making a link of the selection (anchor, then head) does: its
/// text goes between brackets and the caret between the parentheses
/// after them, where the address is typed. A caret gets `[]()` and
/// stands between the brackets, where the text is typed. `None` for a
/// selection over several lines or of blanks alone.
pub(crate) fn linked(lines: &[String], selection: (Position, Position)) -> Option<Replacement> {
    let span = selected_text(lines, selection)?;
    let inner = &lines[selection.1.line][span.clone()];
    let caret = if inner.is_empty() {
        span.start + "[".len()
    } else {
        span.end + "[](".len()
    };
    let change = LineChange {
        replaced: span,
        text: format!("[{inner}]()"),
        selected: caret..caret,
    };
    Some(change.on(selection.1.line, selection))
}

/// The `#`s and blanks that make `line` a heading, as the bytes they
/// take: empty, at the line's first character, for a line that is none.
/// `None` for a line indented as code (four spaces or more, or a tab).
fn heading_marker(line: &str) -> Option<Range<usize>> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    let text = &line[indent..];
    if indent > 3 || text.starts_with('\t') {
        return None;
    }
    let hashes = text.len() - text.trim_start_matches('#').len();
    let rest = &text[hashes..];
    let is_heading = (1..=6).contains(&hashes) && (rest.is_empty() || rest.starts_with(' '));
    let size = if is_heading {
        hashes + rest.len() - rest.trim_start_matches(' ').len()
    } else {
        0
    };
    Some(indent..indent + size)
}

/// What making line `line` a heading of `level` does: its text gets that
/// many `#` and a space before it, in the place of any it had; a line
/// that is a heading of that level already becomes plain text. The
/// selection (anchor, then head) keeps its place in the line's text.
/// `None` for a line indented as code, or past the lines.
pub(crate) fn headed(
    lines: &[String],
    line: usize,
    level: HeadingLevel,
    selection: (Position, Position),
) -> Option<Replacement> {
    let text = lines.get(line)?;
    let marker = heading_marker(text)?;
    let hashes = text[marker.clone()].trim_end_matches(' ').len();
    let new = if hashes == usize::from(level.number()) {
        String::new()
    } else {
        format!("{} ", "#".repeat(usize::from(level.number())))
    };
    let moved = |position: Position| {
        if position.line != line || position.byte < marker.start {
            position
        } else if position.byte < marker.end {
            Position::new(line, marker.start + new.len())
        } else {
            Position::new(line, position.byte - marker.len() + new.len())
        }
    };
    Some(Replacement {
        start: Position::new(line, marker.start),
        end: Position::new(line, marker.end),
        selection: (moved(selection.0), moved(selection.1)),
        text: new,
    })
}

#[cfg(test)]
mod tests;
