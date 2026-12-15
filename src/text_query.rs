// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a search looks for in text: the text typed, found whatever the
//! case of its letters, or a pattern (a regular expression), with the
//! switches that narrow either. Every search of Pothi's reads text
//! through it, so they agree on what matches.
//!
//! Text and patterns alike are found by the `regex` crate, whose work
//! grows with the text's length alone whatever the pattern, so a pattern
//! typed carelessly costs a pause and never a hang.

use pothi_editor::{Document, Mark};
use regex::{Regex, RegexBuilder};
use std::ops::Range;

/// One of the switches beside a search's field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MatchSwitch {
    /// A letter is found only in the case it was typed in.
    Case,
    /// The text is found only where it starts and ends at a word's edge.
    WholeWords,
    /// The text typed is a pattern (a regular expression).
    Pattern,
}

/// How the text typed is matched: which [`MatchSwitch`]es are on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Matching {
    matches_case: bool,
    whole_words: bool,
    is_pattern: bool,
}

impl Matching {
    /// Whether `switch` is on.
    pub(crate) fn has(self, switch: MatchSwitch) -> bool {
        match switch {
            MatchSwitch::Case => self.matches_case,
            MatchSwitch::WholeWords => self.whole_words,
            MatchSwitch::Pattern => self.is_pattern,
        }
    }

    /// Turns `switch` on, or off when it is on.
    pub(crate) fn toggle(&mut self, switch: MatchSwitch) {
        let flag = match switch {
            MatchSwitch::Case => &mut self.matches_case,
            MatchSwitch::WholeWords => &mut self.whole_words,
            MatchSwitch::Pattern => &mut self.is_pattern,
        };
        *flag = !*flag;
    }
}

/// The text typed as a pattern is none the `regex` crate reads: a bracket
/// left open, say, or a pattern too large to build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct InvalidPattern;

/// Text to look for, ready to be found in line after line.
#[derive(Debug, Clone, Default)]
pub(crate) struct TextQuery {
    /// What finds the text; none for a query that looks for nothing.
    finder: Option<Regex>,
    /// Whether text put in a found place may name the pattern's groups.
    names_groups: bool,
}

impl TextQuery {
    /// A query for `text` as `matching` reads it. Without
    /// [`MatchSwitch::Pattern`] every character, spaces included, stands
    /// for itself; without [`MatchSwitch::Case`], `Note` finds `note` and
    /// `NOTE` too. Empty text gives a query that finds nothing.
    ///
    /// # Errors
    ///
    /// [`InvalidPattern`] when `text` is taken as a pattern and is none.
    pub(crate) fn new(text: &str, matching: Matching) -> Result<Self, InvalidPattern> {
        if text.is_empty() {
            return Ok(Self::default());
        }
        let build = |pattern: &str| {
            RegexBuilder::new(pattern)
                .case_insensitive(!matching.matches_case)
                .build()
                .map_err(|_| InvalidPattern)
        };
        let written = if matching.is_pattern {
            text.to_owned()
        } else {
            regex::escape(text)
        };
        // The pattern is built as typed first: between the brackets added
        // for whole words, `a)|(b` would read as a pattern it is not.
        let mut finder = build(&written)?;
        if matching.whole_words {
            finder = build(&format!(r"\b(?:{written})\b"))?;
        }
        Ok(Self {
            finder: Some(finder),
            names_groups: matching.is_pattern,
        })
    }

    /// Whether the query looks for nothing, and so finds nothing.
    pub(crate) fn is_empty(&self) -> bool {
        self.finder.is_none()
    }

    /// Where `line` holds what the query looks for, as byte ranges in
    /// order that share no byte: in `aaaa`, `aa` is found twice. A place
    /// always holds text: where a pattern matches nothing (`x*` between
    /// two letters) there is no place.
    ///
    /// Case is told by Unicode's simple case folding, and characters are
    /// compared as written: a letter with its accent typed as one
    /// character and the same letter written as two are different text.
    pub(crate) fn found_in(&self, line: &str) -> Vec<Range<usize>> {
        self.finder
            .iter()
            .flat_map(|finder| finder.find_iter(line))
            .map(|found| found.range())
            .filter(|place| !place.is_empty())
            .collect()
    }

    /// Every place `document` holds what the query looks for, in the
    /// note's order: what a search hands the editor to shade.
    pub(crate) fn marks_in(&self, document: &Document) -> Vec<Mark> {
        (0..document.line_count())
            .flat_map(|line| {
                let places = self.found_in(document.line(line));
                places.into_iter().map(move |bytes| Mark { line, bytes })
            })
            .collect()
    }

    /// The text that goes in `place` of `line`, a place
    /// [`found_in`](Self::found_in) gave for that line, when the user
    /// asks for `template` there. Text looked for as typed is replaced
    /// by `template` as typed. For a pattern, `$1` or `${1}` in
    /// `template` stand for what its first group matched there, `$0` for
    /// the whole place, `${name}` for a named group and `$$` for a
    /// dollar sign, as the `regex` crate reads them.
    pub(crate) fn replacement_at(
        &self,
        line: &str,
        place: &Range<usize>,
        template: &str,
    ) -> String {
        let groups = self
            .finder
            .as_ref()
            .filter(|_| self.names_groups)
            .and_then(|finder| finder.captures_at(line, place.start))
            .filter(|groups| groups.get(0).is_some_and(|whole| whole.range() == *place));
        groups.map_or_else(
            || template.to_owned(),
            |groups| {
                let mut text = String::new();
                groups.expand(template, &mut text);
                text
            },
        )
    }

    /// What puts `template` in each of `marks`, places of `document`
    /// that [`marks_in`](Self::marks_in) gave: for every place, its
    /// bytes in [`Document::text`] and the text that goes there, as
    /// `Action::ReplaceRanges` takes them to replace all in one step.
    pub(crate) fn replacements(
        &self,
        document: &Document,
        marks: &[Mark],
        template: &str,
    ) -> Vec<(Range<usize>, String)> {
        let starts = line_starts(document);
        marks
            .iter()
            .map(|mark| {
                let start = starts[mark.line] + mark.bytes.start;
                let text = self.replacement_at(document.line(mark.line), &mark.bytes, template);
                (start..start + mark.bytes.len(), text)
            })
            .collect()
    }
}

/// The byte each line of `document` starts at in [`Document::text`],
/// which joins the lines with one `\n` each.
fn line_starts(document: &Document) -> Vec<usize> {
    (0..document.line_count())
        .scan(0, |next, line| {
            let start = *next;
            *next += document.line(line).len() + 1;
            Some(start)
        })
        .collect()
}

#[cfg(test)]
mod tests;
