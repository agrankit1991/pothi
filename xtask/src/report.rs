// SPDX-License-Identifier: MIT OR Apache-2.0

//! Line coverage from a test run, read from the LCOV report that
//! `cargo llvm-cov --lcov` writes, and counted the ways the gate needs.

use crate::diff::AddedLines;
use std::collections::BTreeMap;
use std::fmt;

/// Covered and coverable line counts: the unit every coverage rule is stated
/// in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Tally {
    /// Lines that at least one test executed.
    pub(crate) covered: usize,
    /// Lines that hold executable code.
    pub(crate) coverable: usize,
}

impl Tally {
    /// Line coverage in percent, or `None` when nothing was coverable, so each
    /// rule decides what an empty selection means.
    #[expect(
        clippy::cast_precision_loss,
        reason = "line counts stay far below 2^52, where f64 is exact"
    )]
    pub(crate) fn percent(self) -> Option<f64> {
        (self.coverable > 0).then(|| self.covered as f64 * 100.0 / self.coverable as f64)
    }

    /// Counts one coverable line.
    fn count(&mut self, covered: bool) {
        self.coverable += 1;
        self.covered += usize::from(covered);
    }
}

/// Which coverable lines of which files the tests executed, keyed by
/// repository-relative path so it lines up with `git diff`.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct CoverageReport {
    files: BTreeMap<String, BTreeMap<u32, bool>>,
    /// Files whose unit tests are written inside them, so their test lines
    /// would count as code.
    inline_tests: Vec<String>,
}

impl CoverageReport {
    /// Reads an LCOV report. Source paths under `root` become relative to it;
    /// sources outside `root` (dependencies, the standard library) are left
    /// out, because only this repository's code is gated. Malformed records are
    /// skipped.
    pub(crate) fn from_lcov(lcov: &str, root: &str) -> Self {
        let prefix = format!("{}/", root.trim_end_matches('/'));
        let mut files: BTreeMap<String, BTreeMap<u32, bool>> = BTreeMap::new();
        let mut path: Option<String> = None;
        for line in lcov.lines() {
            if let Some(source) = line.strip_prefix("SF:") {
                path = source.strip_prefix(&prefix).map(str::to_owned);
            } else if let Some(record) = line.strip_prefix("DA:") {
                if let (Some(path), Some((number, hits))) = (&path, line_hits(record)) {
                    // A line reported twice (by two test binaries) counts as
                    // covered when either run reached it.
                    *files
                        .entry(path.clone())
                        .or_default()
                        .entry(number)
                        .or_default() |= hits > 0;
                }
            } else if line == "end_of_record" {
                path = None;
            }
        }
        Self {
            files,
            inline_tests: Vec::new(),
        }
    }

    /// Leaves out the unit-test files, each module's sibling `tests.rs`
    /// (D25), so the figures measure the code under test: test code runs
    /// whenever the tests do, so counting it would lift every figure (it is
    /// about half of all coverable lines). A unit-test module written inside
    /// its file would still count, so each such file is named in
    /// [`inline_tests`](Self::inline_tests) for the gate to refuse.
    /// `source_of` gives a file's text by its repository-relative path; a
    /// file it can't give is not checked.
    pub(crate) fn without_tests(mut self, source_of: impl Fn(&str) -> Option<String>) -> Self {
        self.files.retain(|path, _| !is_test_file(path));
        self.inline_tests = self
            .files
            .keys()
            .filter(|path| source_of(path).is_some_and(|source| has_inline_tests(&source)))
            .cloned()
            .collect();
        self
    }

    /// The files whose unit tests are written inside them, as found by
    /// [`without_tests`](Self::without_tests).
    pub(crate) fn inline_tests(&self) -> &[String] {
        &self.inline_tests
    }

    /// Tallies every coverable line of the files `include` accepts.
    pub(crate) fn tally(&self, include: impl Fn(&str) -> bool) -> Tally {
        let mut tally = Tally::default();
        for (path, lines) in &self.files {
            if include(path) {
                for covered in lines.values() {
                    tally.count(*covered);
                }
            }
        }
        tally
    }

    /// Tallies the added lines that hold executable code; added blank lines,
    /// comments and declarations carry no coverage and are not counted.
    pub(crate) fn tally_added(&self, added: &AddedLines, include: impl Fn(&str) -> bool) -> Tally {
        let mut tally = Tally::default();
        for (path, numbers) in added.files().filter(|(path, _)| include(path)) {
            let Some(lines) = self.files.get(path) else {
                continue;
            };
            for number in numbers {
                if let Some(covered) = lines.get(number) {
                    tally.count(*covered);
                }
            }
        }
        tally
    }

    /// Points at where tests are missing: every file `include` accepts whose
    /// coverage is below `target` percent, with its uncovered lines.
    pub(crate) fn shortfalls(&self, target: f64, include: impl Fn(&str) -> bool) -> Vec<Shortfall> {
        self.files
            .iter()
            .filter(|(path, _)| include(path))
            .filter_map(|(path, lines)| {
                let mut tally = Tally::default();
                for covered in lines.values() {
                    tally.count(*covered);
                }
                let below = tally.percent().is_some_and(|percent| percent < target);
                below.then(|| Shortfall {
                    path: path.clone(),
                    tally,
                    uncovered: lines
                        .iter()
                        .filter(|(_, covered)| !**covered)
                        .map(|(number, _)| *number)
                        .collect(),
                })
            })
            .collect()
    }
}

/// A file below a coverage target, with the lines tests don't reach.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Shortfall {
    /// Repository-relative path.
    pub(crate) path: String,
    /// The file's line counts.
    pub(crate) tally: Tally,
    /// Coverable lines no test executed, ascending.
    pub(crate) uncovered: Vec<u32>,
}

impl fmt::Display for Shortfall {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}: {:.2}% ({}/{}), uncovered lines {}",
            self.path,
            self.tally.percent().unwrap_or(0.0),
            self.tally.covered,
            self.tally.coverable,
            line_ranges(&self.uncovered)
        )
    }
}

/// Parses `line,hits[,checksum]` from a `DA:` record.
fn line_hits(record: &str) -> Option<(u32, u64)> {
    let mut fields = record.split(',');
    let number = fields.next()?.parse().ok()?;
    let hits = fields.next()?.parse().ok()?;
    Some((number, hits))
}

/// Writes ascending line numbers compactly, runs as ranges: `3-5, 9`.
fn line_ranges(lines: &[u32]) -> String {
    let mut ranges: Vec<(u32, u32)> = Vec::new();
    for &line in lines {
        match ranges.last_mut() {
            Some((_, end)) if *end + 1 == line => *end = line,
            _ => ranges.push((line, line)),
        }
    }
    ranges
        .iter()
        .map(|&(start, end)| {
            if start == end {
                start.to_string()
            } else {
                format!("{start}-{end}")
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Whether `path` is a unit-test file: a module's sibling `tests.rs`.
fn is_test_file(path: &str) -> bool {
    path.rsplit('/').next() == Some("tests.rs")
}

/// Whether `source` holds a unit-test module written inline: `#[cfg(test)]`
/// followed by a module with a body, where Pothi declares `mod tests;` and
/// keeps the body in a sibling file (`.claude/rules/rust-code.md`).
fn has_inline_tests(source: &str) -> bool {
    source
        .lines()
        .zip(source.lines().skip(1))
        .any(|(attribute, item)| {
            let item = item.trim();
            attribute.trim() == "#[cfg(test)]"
                && item.ends_with('{')
                && item.split_whitespace().any(|word| word == "mod")
        })
}

#[cfg(test)]
mod tests;
