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
mod tests {
    use super::*;

    #[test]
    fn a_given_base_counts_unless_it_is_empty_or_all_zero() {
        assert_eq!(given_base(Some("3d3c42e")), Some("3d3c42e"));
        assert_eq!(given_base(Some("")), None);
        assert_eq!(
            given_base(Some("0000000000000000000000000000000000000000")),
            None
        );
        assert_eq!(given_base(None), None);
    }

    fn lines(added: &AddedLines, path: &str) -> Vec<u32> {
        added
            .files()
            .find(|(file, _)| *file == path)
            .map_or_else(Vec::new, |(_, lines)| lines.iter().copied().collect())
    }

    const DIFF: &str = "\
diff --git a/src/a.rs b/src/a.rs
index 1111111..2222222 100644
--- a/src/a.rs
+++ b/src/a.rs
@@ -3,2 +3,3 @@ fn first() {
-    old();
-    older();
+    new();
+++ looks like a header but is an added line
+    newest();
@@ -10 +11 @@ fn second() {
-    x();
+    y();
@@ -20,1 +21,0 @@ fn third() {
-    removed();
diff --git a/src/gone.rs b/src/gone.rs
deleted file mode 100644
--- a/src/gone.rs
+++ /dev/null
@@ -1,2 +0,0 @@
-fn gone() {}
-
diff --git a/src/new.rs b/src/new.rs
new file mode 100644
--- /dev/null
+++ b/src/new.rs
@@ -0,0 +1,2 @@
+fn new() {}
+
";

    #[test]
    fn reads_added_lines_per_file_from_hunk_headers() {
        let added = AddedLines::from_unified_diff(DIFF);
        assert_eq!(lines(&added, "src/a.rs"), vec![3, 4, 5, 11]);
        assert_eq!(lines(&added, "src/new.rs"), vec![1, 2]);
        assert_eq!(added.files().count(), 2, "deletions add no file");
    }

    #[test]
    fn untracked_files_count_every_line() {
        let mut added = AddedLines::default();
        added.add_new_file("src/fresh.rs", 3);
        assert_eq!(lines(&added, "src/fresh.rs"), vec![1, 2, 3]);
    }

    #[test]
    fn malformed_hunk_headers_add_nothing() {
        assert_eq!(added_range("-1 garbage @@"), None);
        assert_eq!(added_range("-1 +x,2 @@"), None);
        assert_eq!(added_range("-1 +4294967295,2 @@"), None);
        assert_eq!(added_range("-1"), None);
    }
}
