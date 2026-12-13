// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `diff.rs`. As its child module they reach its
//! private items.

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
