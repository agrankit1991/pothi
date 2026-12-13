// SPDX-License-Identifier: MIT OR Apache-2.0

//! What restoring a version would change (D53): the note's text now
//! compared with the version's, line by line, as the version history shows
//! it.
//!
//! Lines the two texts share at their start and end match at once; the
//! lines between are compared in full (a longest common subsequence) up to
//! a bound, past which they show as all removed and all added, so a hostile
//! pair of notes costs bounded time and memory.

/// How many pairs of lines the full comparison looks at, at most; with a
/// two-byte cell per pair, 8 MB.
const MOST_CELLS: usize = 4_000_000;
/// How many unchanged lines show around each change.
const CONTEXT: usize = 2;
/// How many rows a comparison holds at most, so a note rewritten from top
/// to bottom still shows quickly.
const MOST_ROWS: usize = 400;

/// What restoring a version would change, ready to show.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Comparison {
    /// The rows to show, in the note's order.
    pub(crate) rows: Vec<Row>,
    /// How many rows were left out after the last one shown.
    pub(crate) rows_left_out: usize,
    /// How many lines restoring brings back.
    pub(crate) added: usize,
    /// How many lines restoring removes.
    pub(crate) removed: usize,
}

/// One row of a [`Comparison`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Row {
    /// A line both texts hold, near a change.
    Same(String),
    /// A line of the note now that restoring removes.
    Removed(String),
    /// A line of the version that restoring brings back.
    Added(String),
    /// This many unchanged lines, left out.
    Unchanged(usize),
}

impl Comparison {
    /// What replacing `now` with `version` changes: every changed line, with
    /// up to two unchanged lines around each, and the unchanged runs
    /// between them as counts. Line breaks (`\n` or `\r\n`) are not part of
    /// the lines, so a version that differs only in its line breaks shows
    /// no change; one that differs in a final line break shows an empty
    /// line.
    pub(crate) fn of(now: &str, version: &str) -> Self {
        let lines = diff_lines(&lines_of(now), &lines_of(version));
        let mut comparison = Self::default();
        let mut shown = vec![false; lines.len()];
        for (index, line) in lines.iter().enumerate() {
            match line {
                Line::Same(_) => continue,
                Line::Removed(_) => comparison.removed += 1,
                Line::Added(_) => comparison.added += 1,
            }
            let last = (index + CONTEXT).min(lines.len() - 1);
            shown[index.saturating_sub(CONTEXT)..=last].fill(true);
        }
        if comparison.added + comparison.removed == 0 {
            return comparison;
        }
        let mut rows = Vec::new();
        let mut unchanged = 0;
        for (line, is_shown) in lines.iter().zip(shown) {
            if !is_shown {
                unchanged += 1;
                continue;
            }
            if unchanged > 0 {
                rows.push(Row::Unchanged(unchanged));
                unchanged = 0;
            }
            rows.push(match line {
                Line::Same(text) => Row::Same((*text).to_owned()),
                Line::Removed(text) => Row::Removed((*text).to_owned()),
                Line::Added(text) => Row::Added((*text).to_owned()),
            });
        }
        if unchanged > 0 {
            rows.push(Row::Unchanged(unchanged));
        }
        comparison.rows_left_out = rows.len().saturating_sub(MOST_ROWS);
        rows.truncate(MOST_ROWS);
        comparison.rows = rows;
        comparison
    }

    /// Whether restoring would change nothing.
    pub(crate) fn is_same(&self) -> bool {
        self.added + self.removed == 0
    }
}

/// One line of a comparison, marked by which text holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line<'a> {
    Same(&'a str),
    Removed(&'a str),
    Added(&'a str),
}

/// The lines of `text`; none for an empty text.
fn lines_of(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    text.split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect()
}

/// The lines of `old` and `new` in order, each marked by which holds it;
/// at a changed place, removed lines come before added ones.
fn diff_lines<'a>(old: &[&'a str], new: &[&'a str]) -> Vec<Line<'a>> {
    let start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let end = old[start..]
        .iter()
        .rev()
        .zip(new[start..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let mut lines: Vec<Line<'a>> = old[..start].iter().map(|line| Line::Same(line)).collect();
    diff_middle(
        &old[start..old.len() - end],
        &new[start..new.len() - end],
        &mut lines,
    );
    lines.extend(old[old.len() - end..].iter().map(|line| Line::Same(line)));
    lines
}

/// Adds the comparison of `old` and `new`, which differ at both ends, to
/// `lines`: in full when they are small enough, otherwise all of `old`
/// removed and all of `new` added.
fn diff_middle<'a>(old: &[&'a str], new: &[&'a str], lines: &mut Vec<Line<'a>>) {
    let (rows, columns) = (old.len(), new.len());
    if rows == 0 || columns == 0 || rows.saturating_mul(columns) > MOST_CELLS {
        lines.extend(old.iter().map(|line| Line::Removed(line)));
        lines.extend(new.iter().map(|line| Line::Added(line)));
        return;
    }
    // `common[i * width + j]`: how many lines `old[i..]` and `new[j..]`
    // share in order. Within the bound the shorter side has at most 2,000
    // lines, so the count fits two bytes.
    let width = columns + 1;
    let mut common = vec![0_u16; (rows + 1) * width];
    for i in (0..rows).rev() {
        for j in (0..columns).rev() {
            common[i * width + j] = if old[i] == new[j] {
                common[(i + 1) * width + j + 1] + 1
            } else {
                common[(i + 1) * width + j].max(common[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < rows && j < columns {
        if old[i] == new[j] {
            lines.push(Line::Same(old[i]));
            i += 1;
            j += 1;
        } else if common[(i + 1) * width + j] >= common[i * width + j + 1] {
            lines.push(Line::Removed(old[i]));
            i += 1;
        } else {
            lines.push(Line::Added(new[j]));
            j += 1;
        }
    }
    lines.extend(old[i..].iter().map(|line| Line::Removed(line)));
    lines.extend(new[j..].iter().map(|line| Line::Added(line)));
}

#[cfg(test)]
mod tests;
