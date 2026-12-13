// SPDX-License-Identifier: MIT OR Apache-2.0

//! The edits list actions make (D51): Enter continuing a list, Tab and
//! Shift+Tab nesting items, Backspace taking back a level of indentation,
//! and ticking a task. Each is worked out from the lines and the list item
//! on each, as one [`Replacement`] the document applies as one undo step.

use crate::Position;
use crate::markdown::{ListItem, indentation};
use std::collections::BTreeSet;
use std::ops::{Range, RangeInclusive};

/// One level of indentation (D51): four spaces, which nest an item under
/// any marker up to `99.` and read the same in every editor.
pub(crate) const LEVEL: &str = "    ";

/// A change to the text: what lies from `start` to `end` gives way to
/// `text`, and the selection ends up at `selection`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Replacement {
    /// Where the replaced text starts.
    pub(crate) start: Position,
    /// Where the replaced text ends.
    pub(crate) end: Position,
    /// The text put in its place, lines joined with `\n`.
    pub(crate) text: String,
    /// The selection (anchor, head) after the change.
    pub(crate) selection: (Position, Position),
}

/// A list edit: from the lines, their list items and the selection (anchor
/// then head), the replacement that carries it out, if it applies there.
pub(crate) type ListEdit =
    fn(&[String], &[Option<ListItem>], (Position, Position)) -> Option<Replacement>;

/// What Enter does in a list item, with the selection from `start` to
/// `end` (`start <= end`): in an item's text it breaks the line and starts
/// the next item, numbered one up and with an empty checkbox for a task;
/// on an empty item it ends the list there, moving a nested item out a
/// level. `None` outside an item's text, where Enter only breaks the line.
pub(crate) fn enter(
    lines: &[String],
    items: &[Option<ListItem>],
    selection: (Position, Position),
) -> Option<Replacement> {
    let (start, end) = ordered(selection);
    let item = items.get(start.line)?.as_ref()?;
    let line = &lines[start.line];
    if start.byte < item.content {
        return None;
    }
    if start == end && item.content == line.len() {
        let indent = indentation(line);
        let removed = if indent.is_empty() {
            item.marker.start..line.len()
        } else {
            last_level(line, indent)
        };
        let caret = Position::new(start.line, start.byte - removed.len());
        return Some(Replacement {
            start: Position::new(start.line, removed.start),
            end: Position::new(start.line, removed.end),
            text: String::new(),
            selection: (caret, caret),
        });
    }
    let mut prefix = line[..item.marker.start].to_owned();
    prefix.push_str(&next_marker(&line[item.marker.clone()]));
    prefix.push(' ');
    if item.task.is_some() {
        prefix.push_str("[ ] ");
    }
    let caret = Position::new(start.line + 1, prefix.len());
    Some(Replacement {
        start,
        end,
        text: format!("\n{prefix}"),
        selection: (caret, caret),
    })
}

/// What Tab does: nests the list items the selection touches one level
/// deeper, their nested lines with them; an item that opens its list stays,
/// having no item before it to nest under. Outside lists it puts four
/// spaces in place of the selection on one line, or indents every line of
/// a selection across lines. `None` when nothing changes.
pub(crate) fn indent(
    lines: &[String],
    items: &[Option<ListItem>],
    selection: (Position, Position),
) -> Option<Replacement> {
    let (start, end) = ordered(selection);
    let selected = selected_lines(start, end);
    let mut shifted = BTreeSet::new();
    let mut touches_items = false;
    for line in selected.clone() {
        if let Some(item) = &items[line] {
            touches_items = true;
            if !item.is_first {
                shifted.extend(line..=item.last_line);
            }
        }
    }
    if !touches_items {
        if start.line == end.line {
            let caret = Position::new(start.line, start.byte + LEVEL.len());
            return Some(Replacement {
                start,
                end,
                text: LEVEL.to_owned(),
                selection: (caret, caret),
            });
        }
        shifted.extend(selected);
    }
    shift(lines, &shifted, selection, Direction::In)
}

/// What Shift+Tab does: moves the list items the selection touches one
/// level out, their nested lines with them; an item already at the left
/// stays. Outside lists it takes one level off each selected line. `None`
/// when nothing changes.
pub(crate) fn outdent(
    lines: &[String],
    items: &[Option<ListItem>],
    selection: (Position, Position),
) -> Option<Replacement> {
    let (start, end) = ordered(selection);
    let selected = selected_lines(start, end);
    let mut shifted = BTreeSet::new();
    let mut touches_items = false;
    for line in selected.clone() {
        if let Some(item) = &items[line] {
            touches_items = true;
            if !indentation(&lines[line]).is_empty() {
                shifted.extend(line..=item.last_line);
            }
        }
    }
    if !touches_items {
        shifted.extend(selected);
    }
    shift(lines, &shifted, selection, Direction::Out)
}

/// What Backspace takes with the caret at `caret` and nothing selected,
/// when that is more than one character: in the indentation before a list
/// item's marker, the spaces back to the previous level's edge (levels
/// are four columns from where the indentation starts). Gives the byte
/// range on the caret's line.
pub(crate) fn backspace(
    lines: &[String],
    items: &[Option<ListItem>],
    caret: Position,
) -> Option<Range<usize>> {
    let item = items.get(caret.line)?.as_ref()?;
    let line = &lines[caret.line];
    let indent = indentation(line);
    if caret.byte <= indent.start || caret.byte > indent.end || indent.end != item.marker.start {
        return None;
    }
    let past_level = (caret.byte - indent.start - 1) % LEVEL.len() + 1;
    let spaces = line.as_bytes()[indent.start..caret.byte]
        .iter()
        .rev()
        .take(past_level)
        .take_while(|byte| **byte == b' ')
        .count();
    (spaces > 1).then(|| caret.byte - spaces..caret.byte)
}

/// What ticking the task on `line` does: a task's checkbox flips between
/// `[ ]` and `[x]`, a list item without one gains `[ ] `, and any other
/// line becomes a task, `- [ ] ` before its text. The selection keeps its
/// place in the text. `None` for a line `in_code`, which holds no tasks,
/// or past the end.
pub(crate) fn toggle_task(
    lines: &[String],
    items: &[Option<ListItem>],
    line: usize,
    in_code: bool,
    selection: (Position, Position),
) -> Option<Replacement> {
    let text = lines.get(line)?;
    if in_code {
        return None;
    }
    let (at, removed, inserted) = match &items[line] {
        Some(ListItem {
            task: Some(task), ..
        }) => (
            task.range.start + 1,
            1,
            if task.is_done { " " } else { "x" },
        ),
        Some(item) if item.content == item.marker.end => (item.content, 0, " [ ] "),
        Some(item) => (item.content, 0, "[ ] "),
        None => (indentation(text).end, 0, "- [ ] "),
    };
    let moved = |position: Position| {
        if position.line == line {
            Position::new(line, moved_byte(position.byte, at, removed, inserted.len()))
        } else {
            position
        }
    };
    Some(Replacement {
        start: Position::new(line, at),
        end: Position::new(line, at + removed),
        text: inserted.to_owned(),
        selection: (moved(selection.0), moved(selection.1)),
    })
}

/// The last level of indentation in `within`, a range of spaces and tabs
/// in `line`: its last tab, or the spaces after it, at most four.
fn last_level(line: &str, within: Range<usize>) -> Range<usize> {
    let bytes = &line.as_bytes()[within.clone()];
    if bytes.last() == Some(&b'\t') {
        return within.end - 1..within.end;
    }
    let spaces = bytes
        .iter()
        .rev()
        .take(LEVEL.len())
        .take_while(|byte| **byte == b' ')
        .count();
    within.end - spaces..within.end
}

/// The marker of the item after one marked `marker`: the same bullet, or
/// the next number with the same `.` or `)`.
fn next_marker(marker: &str) -> String {
    let Some(delimiter) = marker
        .chars()
        .last()
        .filter(|last| matches!(last, '.' | ')'))
    else {
        return marker.to_owned();
    };
    marker[..marker.len() - 1]
        .parse::<u64>()
        .ok()
        .and_then(|number| number.checked_add(1))
        .map_or_else(|| marker.to_owned(), |next| format!("{next}{delimiter}"))
}

/// Which way [`shift`] moves lines.
#[derive(Clone, Copy)]
enum Direction {
    /// One level deeper.
    In,
    /// One level out.
    Out,
}

/// Indents or outdents every line in `shifted` by one level, as one
/// replacement of the lines from the first to the last, and keeps the
/// selection on the same text. Lines holding only indentation stay as
/// they are. `None` when no line changes.
fn shift(
    lines: &[String],
    shifted: &BTreeSet<usize>,
    (anchor, head): (Position, Position),
    direction: Direction,
) -> Option<Replacement> {
    let first = *shifted.first()?;
    let last = *shifted.last()?;
    // For each line from `first` to `last`: where it changes, how many
    // bytes go and how many come.
    let mut changes = Vec::with_capacity(last - first + 1);
    let mut text = Vec::with_capacity(last - first + 1);
    for (index, line) in lines.iter().enumerate().take(last + 1).skip(first) {
        let indent = indentation(line);
        let change = if !shifted.contains(&index) || indent.end == line.len() {
            None
        } else {
            match direction {
                Direction::In => Some((indent.end, 0, LEVEL.len())),
                Direction::Out => Some(last_level(line, indent))
                    .filter(|level| !level.is_empty())
                    .map(|level| (level.start, level.len(), 0)),
            }
        };
        text.push(match change {
            Some((at, removed, _)) => {
                let added = if removed == 0 { LEVEL } else { "" };
                format!("{}{added}{}", &line[..at], &line[at + removed..])
            }
            None => line.clone(),
        });
        changes.push(change);
    }
    if changes.iter().all(Option::is_none) {
        return None;
    }
    let moved = |position: Position| match position
        .line
        .checked_sub(first)
        .and_then(|offset| changes.get(offset).copied().flatten())
    {
        Some((at, removed, inserted)) => Position::new(
            position.line,
            moved_byte(position.byte, at, removed, inserted),
        ),
        None => position,
    };
    Some(Replacement {
        start: Position::new(first, 0),
        end: Position::new(last, lines[last].len()),
        text: text.join("\n"),
        selection: (moved(anchor), moved(head)),
    })
}

/// Where `byte` of a line ends up once `removed` bytes at `at` give way to
/// `inserted` bytes: before `at` it stays, inside what went it moves to
/// `at`, and after it shifts by the difference.
fn moved_byte(byte: usize, at: usize, removed: usize, inserted: usize) -> usize {
    if byte < at {
        byte
    } else if byte < at + removed {
        at
    } else {
        byte - removed + inserted
    }
}

/// `selection`'s ends in document order.
fn ordered((anchor, head): (Position, Position)) -> (Position, Position) {
    (anchor.min(head), anchor.max(head))
}

/// The lines a selection from `start` to `end` acts on: a selection that
/// ends at the start of a line leaves that line out, as code editors do.
fn selected_lines(start: Position, end: Position) -> RangeInclusive<usize> {
    let last = if end.line > start.line && end.byte == 0 {
        end.line - 1
    } else {
        end.line
    };
    start.line..=last
}

#[cfg(test)]
mod tests;
