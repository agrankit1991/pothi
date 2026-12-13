// SPDX-License-Identifier: MIT OR Apache-2.0

//! The lines a change adds, read from `git diff --unified=0`, so the gate can
//! hold new code to its own coverage bar.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

/// Added line numbers per repository-relative path.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct AddedLines {
    files: BTreeMap<String, BTreeSet<u32>>,
}

impl AddedLines {
    /// Reads a unified diff made with zero context lines and the `a/` and `b/`
    /// path prefixes. Deleted files add nothing, and a renamed file counts only
    /// its changed lines.
    pub(crate) fn from_unified_diff(diff: &str) -> Self {
        let mut files: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
        let mut path: Option<String> = None;
        // File headers sit between `diff --git` and the first hunk; tracking
        // that keeps an added line starting with "++ " from reading as one.
        let mut in_header = false;
        for line in diff.lines() {
            if line.starts_with("diff --git ") {
                in_header = true;
                path = None;
            } else if in_header && let Some(target) = line.strip_prefix("+++ ") {
                path = target.strip_prefix("b/").map(str::to_owned);
            } else if let Some(hunk) = line.strip_prefix("@@ ") {
                in_header = false;
                if let (Some(path), Some(lines)) = (&path, added_range(hunk)) {
                    files.entry(path.clone()).or_default().extend(lines);
                }
            }
        }
        Self { files }
    }

    /// Counts every line of a new, untracked file as added, since `git diff`
    /// leaves untracked files out.
    pub(crate) fn add_new_file(&mut self, path: &str, line_count: u32) {
        self.files
            .entry(path.to_owned())
            .or_default()
            .extend(1..=line_count);
    }

    /// The added line numbers of each changed file.
    pub(crate) fn files(&self) -> impl Iterator<Item = (&str, &BTreeSet<u32>)> {
        self.files
            .iter()
            .map(|(path, lines)| (path.as_str(), lines))
    }
}

/// The new-side lines of a hunk header such as `-3,2 +4,5 @@ fn name()`:
/// `+4,5` is lines 4-8, `+4` alone is line 4, and `+4,0` is none.
fn added_range(hunk: &str) -> Option<Range<u32>> {
    let new_side = hunk.split_whitespace().nth(1)?.strip_prefix('+')?;
    let (start, count): (u32, u32) = match new_side.split_once(',') {
        Some((start, count)) => (start.parse().ok()?, count.parse().ok()?),
        None => (new_side.parse().ok()?, 1),
    };
    Some(start..start.checked_add(count)?)
}

/// The commit a change is measured from, when one is given from outside: CI
/// passes the commit before the push. `None` means the caller falls back to
/// the branch's upstream.
///
/// An empty value and Git's all-zero id, which a branch's first push reports,
/// give `None`.
pub(crate) fn given_base(value: Option<&str>) -> Option<&str> {
    value.filter(|base| base.chars().any(|c| c != '0'))
}

#[cfg(test)]
mod tests;
