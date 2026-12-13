// SPDX-License-Identifier: MIT OR Apache-2.0

//! The edits list actions make (D51): Enter continuing a list, Tab and
//! Shift+Tab nesting items, Backspace taking back a level of indentation,
//! and ticking a task. Each is worked out from the lines and the list item
//! on each, as one [`Replacement`] the document applies as one undo step.

use crate::Position;
use crate::markdown::{ListItem, indentation};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::{Range, RangeInclusive};

mod numbering;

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
/// having no item before it to nest under. Numbered lists the items join
/// and leave count on (a nested one from 1). Outside lists it puts four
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
    let mut moved = Vec::new();
    let mut touches_items = false;
    for line in selected.clone() {
        if let Some(item) = &items[line] {
            touches_items = true;
            if !item.is_first {
                shifted.extend(line..=item.last_line);
                moved.push(line);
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
    let mut edited = shift(lines, &shifted, Direction::In);
    numbering::renumber(&mut edited, lines, items, &moved);
    edited.into_replacement(selection)
}

/// What Shift+Tab does: moves the list items the selection touches one
/// level out, their nested lines with them; an item already at the left
/// stays. Numbered lists the items join and leave count on. Outside lists
/// it takes one level off each selected line. `None` when nothing
/// changes.
pub(crate) fn outdent(
    lines: &[String],
    items: &[Option<ListItem>],
    selection: (Position, Position),
) -> Option<Replacement> {
    let (start, end) = ordered(selection);
    let selected = selected_lines(start, end);
    let mut shifted = BTreeSet::new();
    let mut moved = Vec::new();
    let mut touches_items = false;
    for line in selected.clone() {
        if let Some(item) = &items[line] {
            touches_items = true;
            if !indentation(&lines[line]).is_empty() {
                shifted.extend(line..=item.last_line);
                moved.push(line);
            }
        }
    }
    if !touches_items {
        shifted.extend(selected);
    }
    let mut edited = shift(lines, &shifted, Direction::Out);
    numbering::renumber(&mut edited, lines, items, &moved);
    edited.into_replacement(selection)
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

/// Indents or outdents every line in `shifted` by one level. Lines
/// holding only indentation stay as they are.
fn shift<'a>(
    lines: &'a [String],
    shifted: &BTreeSet<usize>,
    direction: Direction,
) -> EditedLines<'a> {
    let mut edited = EditedLines::new(lines);
    for &index in shifted {
        let line = &lines[index];
        let indent = indentation(line);
        if indent.end == line.len() {
            continue;
        }
        match direction {
            Direction::In => edited.replace(index, indent.end..indent.end, LEVEL),
            Direction::Out => {
                let level = last_level(line, indent);
                if !level.is_empty() {
                    edited.replace(index, level, "");
                }
            }
        }
    }
    edited
}

/// Lines as an edit leaves them: the changed ones by their index, the rest
/// as they were, with how each change moved bytes, so the selection stays
/// on the same text. Several changes to one line apply in order.
struct EditedLines<'a> {
    lines: &'a [String],
    changed: BTreeMap<usize, String>,
    /// Each changed line's changes in order: where, bytes removed, bytes
    /// inserted.
    moves: BTreeMap<usize, Vec<(usize, usize, usize)>>,
}

impl<'a> EditedLines<'a> {
    /// `lines`, with nothing changed yet.
    fn new(lines: &'a [String]) -> Self {
        Self {
            lines,
            changed: BTreeMap::new(),
            moves: BTreeMap::new(),
        }
    }

    /// How many lines there are; edits never add or remove lines.
    fn len(&self) -> usize {
        self.lines.len()
    }

    /// Line `index` as edited so far.
    fn line(&self, index: usize) -> &str {
        self.changed
            .get(&index)
            .map_or(self.lines[index].as_str(), String::as_str)
    }

    /// Puts `text` in place of the bytes `range` of line `index`, as it
    /// reads after the changes before.
    fn replace(&mut self, index: usize, range: Range<usize>, text: &str) {
        let mut line = self.line(index).to_owned();
        line.replace_range(range.clone(), text);
        self.changed.insert(index, line);
        self.moves
            .entry(index)
            .or_default()
            .push((range.start, range.len(), text.len()));
    }

    /// Where `position` ends up once the changes are made.
    fn moved(&self, position: Position) -> Position {
        let byte = self
            .moves
            .get(&position.line)
            .map_or(position.byte, |moves| {
                moves
                    .iter()
                    .fold(position.byte, |byte, &(at, removed, inserted)| {
                        moved_byte(byte, at, removed, inserted)
                    })
            });
        Position::new(position.line, byte)
    }

    /// The changes as one replacement of the lines from the first changed
    /// to the last, with `(anchor, head)` kept on the same text. `None`
    /// when no line changed.
    fn into_replacement(self, (anchor, head): (Position, Position)) -> Option<Replacement> {
        let first = *self.changed.keys().next()?;
        let last = *self.changed.keys().next_back()?;
        let text = (first..=last)
            .map(|index| self.line(index))
            .collect::<Vec<_>>()
            .join("\n");
        Some(Replacement {
            start: Position::new(first, 0),
            end: Position::new(last, self.lines[last].len()),
            text,
            selection: (self.moved(anchor), self.moved(head)),
        })
    }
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
