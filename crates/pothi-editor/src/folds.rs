// SPDX-License-Identifier: MIT OR Apache-2.0

//! Which sections of a note are folded away under their headings (D58). A
//! folded heading hides every line after it up to the next heading of its
//! level or higher. Folds are a matter of view: they follow their headings
//! as the text changes and change nothing in the note.

use crate::markdown::Heading;
use std::ops::Range;

/// The folded headings of one note and the lines they hide.
#[derive(Debug, Clone, Default)]
pub(crate) struct Folds {
    /// The lines the folded headings start on, in order, each once.
    folded: Vec<usize>,
    /// The runs of hidden lines with the folded heading each lies under,
    /// in order and apart. A fold inside another's run has no entry.
    hidden: Vec<(usize, Range<usize>)>,
}

/// The lines the heading starting on `line` folds away: those after it up
/// to the next heading of its level or higher. `None` when the line starts
/// no heading or the heading has no lines under it.
pub(crate) fn section(headings: &[Option<Heading>], line: usize) -> Option<Range<usize>> {
    let heading = (*headings.get(line)?)?;
    let start = heading.last_line + 1;
    let end = headings
        .get(start..)?
        .iter()
        .position(|next| next.is_some_and(|next| next.level <= heading.level))
        .map_or(headings.len(), |offset| start + offset);
    (start < end).then_some(start..end)
}

impl Folds {
    /// Whether no heading is folded, so nothing is hidden.
    pub(crate) fn is_empty(&self) -> bool {
        self.folded.is_empty()
    }

    /// The lines the folded headings start on, in order.
    pub(crate) fn folded(&self) -> &[usize] {
        &self.folded
    }

    /// Whether the heading starting on `line` is folded.
    pub(crate) fn is_folded(&self, line: usize) -> bool {
        self.folded.binary_search(&line).is_ok()
    }

    /// The run of hidden lines holding `line`, if it is hidden. The line
    /// before the run is the last line of the heading it is folded under,
    /// and is shown.
    pub(crate) fn hidden_run(&self, line: usize) -> Option<Range<usize>> {
        self.hiding(line).map(|(_, lines)| lines.clone())
    }

    /// The entry of `hidden` holding `line`.
    fn hiding(&self, line: usize) -> Option<&(usize, Range<usize>)> {
        let at = self.hidden.partition_point(|(_, lines)| lines.end <= line);
        self.hidden.get(at).filter(|(_, lines)| lines.start <= line)
    }

    /// Folds the heading starting on `line`, or unfolds it when folded;
    /// `headings` are the note's, line by line. A line whose heading has
    /// nothing under it, or that starts none, stays as it is.
    pub(crate) fn toggle(&mut self, line: usize, headings: &[Option<Heading>]) {
        match self.folded.binary_search(&line) {
            Ok(at) => {
                self.folded.remove(at);
            }
            Err(at) => self.folded.insert(at, line),
        }
        self.settle(headings);
    }

    /// Folds exactly the headings starting on `lines`, as far as each has
    /// lines under it.
    pub(crate) fn set(&mut self, lines: &[usize], headings: &[Option<Heading>]) {
        self.folded = lines.to_vec();
        self.folded.sort_unstable();
        self.folded.dedup();
        self.settle(headings);
    }

    /// Unfolds every heading hiding `line`, the folds inside one another
    /// included.
    pub(crate) fn reveal(&mut self, line: usize, headings: &[Option<Heading>]) {
        while let Some(&(heading, _)) = self.hiding(line) {
            self.folded.retain(|folded| *folded != heading);
            self.settle(headings);
        }
    }

    /// Follows the removal of the text from `first`, byte `first_byte`, to
    /// the start of byte `last_byte` of line `last`: the lines between are
    /// gone, and what is left of `last` joins `first`. A heading whose
    /// whole line moved up stays folded; call [`Self::settle`] once the
    /// text is styled again.
    pub(crate) fn removed(&mut self, first: usize, last: usize, last_byte: usize) {
        let gone = last - first;
        if gone == 0 {
            return;
        }
        self.folded.retain_mut(|line| {
            if *line > last {
                *line -= gone;
            } else if *line == last && last_byte == 0 {
                *line = first;
            } else if *line > first {
                return false;
            }
            true
        });
        self.folded.dedup();
    }

    /// Follows the insertion into `line` of text with `breaks` line
    /// breaks; `at_line_start` says it went in before the line's first
    /// byte, which moves the whole line down. Call [`Self::settle`] once
    /// the text is styled again.
    pub(crate) fn inserted(&mut self, line: usize, at_line_start: bool, breaks: usize) {
        for folded in &mut self.folded {
            if *folded > line || (*folded == line && at_line_start) {
                *folded += breaks;
            }
        }
    }

    /// Works out what is hidden from `headings`, the note's headings line
    /// by line, and lets go of every fold whose line starts no heading
    /// with lines under it. Call it after anything that changes the folds
    /// or the headings.
    pub(crate) fn settle(&mut self, headings: &[Option<Heading>]) {
        self.hidden.clear();
        let hidden = &mut self.hidden;
        let mut shown_from = 0;
        self.folded.retain(|&line| {
            let Some(lines) = section(headings, line) else {
                return false;
            };
            if line >= shown_from {
                shown_from = lines.end;
                hidden.push((line, lines));
            }
            true
        });
    }
}

#[cfg(test)]
mod tests;
