// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `tree.rs`. As its child module they reach its
//! private items.

use super::*;

fn entry(path: &str, kind: EntryKind) -> Entry {
    Entry {
        path: VaultPath::new(path).unwrap(),
        kind,
    }
}

fn tree() -> Tree {
    use EntryKind::{Folder, Note};
    Tree::from_entries(vec![
        entry("zebra.md", Note),
        entry("projects/plan.md", Note),
        entry("Apple.md", Note),
        entry("projects", Folder),
        entry("projects/archive", Folder),
        entry("projects/archive/old.md", Note),
        entry("inbox", Folder),
        entry("banana.md", Note),
    ])
}

fn paths<'a>(entries: impl Iterator<Item = &'a Entry>) -> Vec<&'a str> {
    entries.map(|entry| entry.path.as_str()).collect()
}

#[test]
fn folders_come_first_then_notes_each_by_name_ignoring_case() {
    assert_eq!(
        paths(tree().entries().iter()),
        [
            "inbox",
            "projects",
            "projects/archive",
            "projects/archive/old.md",
            "projects/plan.md",
            "Apple.md",
            "banana.md",
            "zebra.md",
        ]
    );
}

#[test]
fn only_entries_under_expanded_folders_are_visible() {
    let tree = tree();
    let mut expanded = BTreeSet::new();
    assert_eq!(
        paths(tree.visible(&expanded)),
        ["inbox", "projects", "Apple.md", "banana.md", "zebra.md"]
    );

    expanded.insert(VaultPath::new("projects").unwrap());
    assert_eq!(
        paths(tree.visible(&expanded)),
        [
            "inbox",
            "projects",
            "projects/archive",
            "projects/plan.md",
            "Apple.md",
            "banana.md",
            "zebra.md",
        ]
    );

    // A nested folder's contents need every folder above it open.
    expanded.insert(VaultPath::new("projects/archive").unwrap());
    expanded.remove(&VaultPath::new("projects").unwrap());
    assert!(!paths(tree.visible(&expanded)).contains(&"projects/archive/old.md"));
}

#[test]
fn the_tree_knows_what_each_path_is() {
    let tree = tree();
    let kind = |path| tree.kind_of(&VaultPath::new(path).unwrap());
    assert_eq!(kind("projects"), Some(EntryKind::Folder));
    assert_eq!(kind("projects/plan.md"), Some(EntryKind::Note));
    assert_eq!(kind("missing.md"), None);
}
