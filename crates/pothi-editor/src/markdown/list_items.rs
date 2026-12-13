// SPDX-License-Identifier: MIT OR Apache-2.0

//! List items: where each item's marker, checkbox and text sit, styled for
//! the live preview and kept for list editing (D51).

use super::{ListMarker, TaskBox, TextStyle, line_end, line_of};
use std::ops::Range;

/// A list item found while parsing, kept until the whole note is read.
pub(super) struct FoundItem {
    /// Source range of the whole item, from its marker to the end of its
    /// last nested line.
    pub(super) range: Range<usize>,
    /// Whether the item is the first of its list.
    pub(super) is_first: bool,
    /// The item's checkbox (`[ ]`) in the source, and whether it is ticked.
    pub(super) task: Option<(Range<usize>, bool)>,
}

/// A task item's checkbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Task {
    /// The checkbox's bytes in its line: `[ ]`, `[x]` or `[X]`.
    pub(crate) range: Range<usize>,
    /// Whether it is ticked.
    pub(crate) is_done: bool,
}

/// A list item, kept by the line its marker is on, for list editing
/// (D51): Enter continues the item's list, Tab nests it under the item
/// before it, a click ticks its checkbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ListItem {
    /// The marker's bytes in its line: `-`, `*` or `+`, or a number with
    /// its `.` or `)`.
    pub(crate) marker: Range<usize>,
    /// The item's checkbox, when it is a task.
    pub(crate) task: Option<Task>,
    /// Where the item's text starts in the line, past the marker, the
    /// checkbox and the spaces after them; the line's end for an empty item.
    pub(crate) content: usize,
    /// The last line the item spans, its nested lines included.
    pub(crate) last_line: usize,
    /// Whether the item opens its list, so no item comes before it to nest
    /// under.
    pub(crate) is_first: bool,
}

/// Styles every found item's marker and checkbox and the text of ticked
/// tasks, and returns, for each line, the item whose marker it holds (the
/// outermost, when items nest on one line, as in `- - a`).
///
/// A bullet marker is styled to show as a bullet; on a task it hides, with
/// the checkbox's `[ ]`, behind the checkbox the widget draws.
///
/// Markdown never lets an empty item start a list inside a paragraph, so
/// a line holding only a marker under an item's text (what Tab makes of a
/// fresh empty item) reads as more of that text. Such a line still counts
/// as an empty item here, the first of its list, so that Enter, Tab and
/// Backspace treat it as one.
pub(super) fn mark(
    text: &str,
    starts: &[usize],
    found: &[FoundItem],
    styles: &mut [TextStyle],
) -> Vec<Option<ListItem>> {
    let last_with_text = last_lines_with_text(text, starts);
    let mut items = vec![None; starts.len()];
    // How many items' lines after their marker's line start (+1) and end
    // (-1) on each line, so one pass finds the lines inside some item.
    let mut inside = vec![0_isize; starts.len() + 1];
    for item in found {
        // A nested item's range starts at its parent's text column, before
        // the rest of its indentation.
        let start = item.range.start
            + text.as_bytes()[item.range.clone()]
                .iter()
                .take_while(|byte| matches!(byte, b' ' | b'\t'))
                .count();
        let Some((marker_end, kind)) = marker_at(text, start) else {
            continue;
        };
        for style in &mut styles[start..marker_end] {
            style.list_marker = kind;
        }
        let line = line_of(starts, start);
        let line_start = starts[line];
        let end_of_line = line_end(text, start);
        let mut content = after_gap(text, marker_end, end_of_line);
        // A checkbox on a later line (an item whose first line is only its
        // marker) stays plain text.
        let task = item
            .task
            .as_ref()
            .filter(|(range, _)| range.end <= end_of_line)
            .map(|(range, is_done)| {
                if kind == ListMarker::Bullet {
                    for style in &mut styles[start..range.start] {
                        style.markup = true;
                    }
                }
                for style in &mut styles[range.clone()] {
                    style.markup = true;
                }
                styles[range.start].task = if *is_done {
                    TaskBox::Done
                } else {
                    TaskBox::Open
                };
                content = after_gap(text, range.end, end_of_line);
                if *is_done {
                    for style in &mut styles[content..end_of_line] {
                        style.task_done = true;
                    }
                }
                Task {
                    range: range.start - line_start..range.end - line_start,
                    is_done: *is_done,
                }
            });
        // The item's range takes in blank lines after it.
        let last_line =
            last_with_text[line_of(starts, item.range.end.max(start + 1) - 1)].max(line);
        if last_line > line {
            inside[line + 1] += 1;
            inside[last_line + 1] -= 1;
        }
        let slot = &mut items[line];
        if slot.is_none() {
            *slot = Some(ListItem {
                marker: start - line_start..marker_end - line_start,
                task,
                content: content - line_start,
                last_line,
                is_first: item.is_first,
            });
        }
    }
    let mut depth = 0;
    for (line, change) in inside.iter().take(starts.len()).enumerate() {
        depth += change;
        if depth > 0 && items[line].is_none() {
            items[line] = empty_item(text, starts, line, styles);
        }
    }
    items
}

/// For each line, the last line at or before it holding more than spaces
/// and tabs (the first line when none does), so an item's last line is
/// found without rereading the blank lines its range takes in.
fn last_lines_with_text(text: &str, starts: &[usize]) -> Vec<usize> {
    let mut last = 0;
    starts
        .iter()
        .enumerate()
        .map(|(line, &start)| {
            let is_blank = text.as_bytes()[start..line_end(text, start)]
                .iter()
                .all(|byte| matches!(byte, b' ' | b'\t'));
            if !is_blank {
                last = line;
            }
            last
        })
        .collect()
}

/// Line `line` as an empty item, if it holds only a list marker, perhaps
/// with an empty checkbox, outside code; its marker and checkbox are
/// styled as an item's.
fn empty_item(
    text: &str,
    starts: &[usize],
    line: usize,
    styles: &mut [TextStyle],
) -> Option<ListItem> {
    let line_start = starts[line];
    let end_of_line = line_end(text, line_start);
    let source = &text[line_start..end_of_line];
    let marker_start = line_start + indentation(source).end;
    if styles
        .get(marker_start)
        .is_none_or(|style| style.code_block)
    {
        return None;
    }
    let (marker_end, kind) = marker_at(text, marker_start)?;
    let after = text[marker_end..end_of_line].trim_start_matches([' ', '\t']);
    let task_start = end_of_line - after.len();
    let is_task = matches!(after.trim_end_matches([' ', '\t']), "[ ]" | "[x]" | "[X]")
        && marker_end < task_start;
    if !(after.trim().is_empty() || is_task) {
        return None;
    }
    for style in &mut styles[marker_start..marker_end] {
        style.list_marker = kind;
    }
    let task = is_task.then(|| {
        let is_done = after.as_bytes()[1] != b' ';
        if kind == ListMarker::Bullet {
            for style in &mut styles[marker_start..task_start] {
                style.markup = true;
            }
        }
        for style in &mut styles[task_start..task_start + 3] {
            style.markup = true;
        }
        styles[task_start].task = if is_done {
            TaskBox::Done
        } else {
            TaskBox::Open
        };
        Task {
            range: task_start - line_start..task_start + 3 - line_start,
            is_done,
        }
    });
    Some(ListItem {
        marker: marker_start - line_start..marker_end - line_start,
        task,
        content: end_of_line - line_start,
        last_line: line,
        is_first: true,
    })
}

/// Where a line's indentation lies: past any `>` quote markers, each with
/// its one optional space, the run of spaces and tabs before its text.
pub(crate) fn indentation(line: &str) -> Range<usize> {
    let bytes = line.as_bytes();
    let mut at = 0;
    loop {
        let spaces = bytes[at..]
            .iter()
            .take(3)
            .take_while(|byte| **byte == b' ')
            .count();
        if bytes.get(at + spaces) != Some(&b'>') {
            break;
        }
        at += spaces + 1;
        if matches!(bytes.get(at), Some(b' ' | b'\t')) {
            at += 1;
        }
    }
    let end = at
        + bytes[at..]
            .iter()
            .take_while(|byte| matches!(byte, b' ' | b'\t'))
            .count();
    at..end
}

/// The end of the list marker at `start` and what kind it is: a bullet
/// (`-`, `*`, `+`) or a number ending in `.` or `)`.
fn marker_at(text: &str, start: usize) -> Option<(usize, ListMarker)> {
    let bytes = text.as_bytes();
    match bytes.get(start)? {
        b'-' | b'*' | b'+' => Some((start + 1, ListMarker::Bullet)),
        b'0'..=b'9' => {
            let digits = bytes[start..]
                .iter()
                .take_while(|byte| byte.is_ascii_digit())
                .count();
            matches!(bytes.get(start + digits), Some(b'.' | b')'))
                .then_some((start + digits + 1, ListMarker::Number))
        }
        _ => None,
    }
}

/// Where an item's text starts after its marker or checkbox ends at
/// `from`. Markdown counts one to four spaces as the gap; past four, the
/// gap is one space and the rest belongs to the text.
fn after_gap(text: &str, from: usize, end_of_line: usize) -> usize {
    let spaces = text.as_bytes()[from..end_of_line]
        .iter()
        .take_while(|byte| matches!(byte, b' ' | b'\t'))
        .count();
    if from + spaces == end_of_line || spaces <= 4 {
        from + spaces
    } else {
        from + 1
    }
}

#[cfg(test)]
mod tests;
