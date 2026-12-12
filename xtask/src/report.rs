// SPDX-License-Identifier: MIT OR Apache-2.0

//! Line coverage from a test run, read from the LCOV report that
//! `cargo llvm-cov --lcov` writes, and counted the ways the gate needs.

use crate::diff::AddedLines;
use std::collections::BTreeMap;
use std::fmt;
use std::ops::RangeInclusive;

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
        Self { files }
    }

    /// Leaves out each file's unit-test module, so the figures measure the
    /// code under test. Test code runs whenever the tests do, so counting it
    /// would lift every figure (it was about half of all coverable lines).
    /// `source_of` gives a file's text by its repository-relative path;
    /// a file it can't give is kept whole.
    pub(crate) fn without_test_modules(
        mut self,
        source_of: impl Fn(&str) -> Option<String>,
    ) -> Self {
        for (path, lines) in &mut self.files {
            if let Some(tests) = source_of(path).as_deref().and_then(test_module_lines) {
                lines.retain(|number, _| !tests.contains(number));
            }
        }
        self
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

/// The lines, numbered from 1, of a file's unit-test module: from its
/// `#[cfg(test)]` line to the `}` that closes `mod tests` at the start of a
/// line, or to the end of the file. Pothi keeps unit tests in one such
/// module per file (`.claude/rules/rust-code.md`).
fn test_module_lines(source: &str) -> Option<RangeInclusive<u32>> {
    let lines: Vec<&str> = source.lines().collect();
    let start = lines.windows(2).position(|pair| {
        pair[0].trim() == "#[cfg(test)]" && pair[1].trim_start().starts_with("mod tests")
    })?;
    let end = lines[start + 2..]
        .iter()
        .position(|line| *line == "}")
        .map_or(lines.len(), |offset| start + 2 + offset + 1);
    Some(u32::try_from(start + 1).ok()?..=u32::try_from(end).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LCOV: &str = "\
SF:/repo/src/core.rs
DA:1,3
DA:2,0
DA:3,1
end_of_record
SF:/repo/src/shell.rs
DA:1,0
DA:2,0
end_of_record
SF:/home/someone/.cargo/registry/dep.rs
DA:1,9
end_of_record
";

    fn report() -> CoverageReport {
        CoverageReport::from_lcov(LCOV, "/repo/")
    }

    #[test]
    fn reads_repository_files_by_relative_path_and_drops_the_rest() {
        let report = report();
        assert_eq!(
            report.tally(|_| true),
            Tally {
                covered: 2,
                coverable: 5
            }
        );
        assert_eq!(
            report.tally(|path| path == "src/core.rs"),
            Tally {
                covered: 2,
                coverable: 3
            }
        );
    }

    #[test]
    fn a_line_covered_by_any_test_binary_counts_as_covered() {
        let lcov = "SF:/repo/a.rs\nDA:1,0\nend_of_record\nSF:/repo/a.rs\nDA:1,2\nend_of_record\n";
        let report = CoverageReport::from_lcov(lcov, "/repo");
        assert_eq!(
            report.tally(|_| true),
            Tally {
                covered: 1,
                coverable: 1
            }
        );
    }

    #[test]
    fn malformed_records_and_records_outside_a_file_are_skipped() {
        let lcov = "DA:1,1\nSF:/repo/a.rs\nDA:x,1\nDA:2\nDA:3,1,abc\nend_of_record\nDA:4,1\n";
        let report = CoverageReport::from_lcov(lcov, "/repo");
        assert_eq!(
            report.tally(|_| true),
            Tally {
                covered: 1,
                coverable: 1
            }
        );
    }

    #[test]
    fn percent_is_none_when_nothing_is_coverable() {
        assert_eq!(Tally::default().percent(), None);
        assert_eq!(
            Tally {
                covered: 1,
                coverable: 4
            }
            .percent(),
            Some(25.0)
        );
    }

    #[test]
    fn added_lines_count_only_where_they_hold_code() {
        let mut added = AddedLines::default();
        added.add_new_file("src/core.rs", 4);
        added.add_new_file("docs/notes.rs", 2);
        assert_eq!(
            report().tally_added(&added, |_| true),
            Tally {
                covered: 2,
                coverable: 3
            }
        );
        assert_eq!(
            report().tally_added(&added, |path| path != "src/core.rs"),
            Tally::default()
        );
    }

    #[test]
    fn shortfalls_name_files_below_target_with_their_uncovered_lines() {
        let shortfalls = report().shortfalls(98.0, |path| path != "src/shell.rs");
        assert_eq!(
            shortfalls,
            vec![Shortfall {
                path: "src/core.rs".into(),
                tally: Tally {
                    covered: 2,
                    coverable: 3
                },
                uncovered: vec![2],
            }]
        );
        assert_eq!(
            shortfalls[0].to_string(),
            "src/core.rs: 66.67% (2/3), uncovered lines 2"
        );
        assert_eq!(report().shortfalls(50.0, |_| true).len(), 1);
    }

    #[test]
    fn a_files_test_module_is_found_from_its_attribute_to_its_brace() {
        let source = "fn a() {}\n\n#[cfg(test)]\nmod tests {\n    fn t() {}\n}\nfn after() {}\n";
        assert_eq!(test_module_lines(source), Some(3..=6));
        let unclosed = "fn a() {}\n#[cfg(test)]\nmod tests {\n    fn t() {}\n";
        assert_eq!(test_module_lines(unclosed), Some(2..=4));
        assert_eq!(test_module_lines("#[cfg(test)]\nfn helper() {}\n"), None);
        assert_eq!(test_module_lines("fn a() {}\n"), None);
    }

    #[test]
    fn test_modules_leave_the_tally() {
        let lcov = "SF:/r/a.rs\nDA:1,1\nDA:2,0\nDA:4,1\nDA:5,1\nend_of_record\n\
                    SF:/r/b.rs\nDA:1,1\nend_of_record\n";
        let source = "fn a() {\n    b();\n#[cfg(test)]\nmod tests {\n    fn t() {}\n}\n";
        let report = CoverageReport::from_lcov(lcov, "/r")
            .without_test_modules(|path| (path == "a.rs").then(|| source.to_owned()));
        assert_eq!(
            report.tally(|_| true),
            Tally {
                covered: 2,
                coverable: 3
            }
        );
    }

    #[test]
    fn line_ranges_join_consecutive_lines() {
        assert_eq!(line_ranges(&[3, 4, 5, 9, 11, 12]), "3-5, 9, 11-12");
        assert_eq!(line_ranges(&[]), "");
    }
}
