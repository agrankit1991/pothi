// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `tree.rs`. As its child module they reach its
//! private items.

use super::*;

fn entry(path: &str, kind: EntryKind) -> Entry {
    Entry {
        path: VaultPath::new(path).unwrap(),
        kind,
        modified: None,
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

/// A note that last changed `seconds` after some moment.
fn changed(path: &str, seconds: u64) -> Entry {
    Entry {
        modified: Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(seconds)),
        ..entry(path, EntryKind::Note)
    }
}

/// A vault whose notes changed at known times, one image and one note
/// whose time is not known among them.
fn dated() -> Tree {
    Tree::from_entries(vec![
        changed("beta.md", 30),
        changed("Alpha.md", 10),
        changed("gamma.md", 20),
        entry("unknown.md", EntryKind::Note),
        entry("work", EntryKind::Folder),
        entry("Archive", EntryKind::Folder),
        changed("work/late.md", 50),
        changed("work/early.md", 5),
        Entry {
            kind: EntryKind::Image,
            ..changed("work/chart.png", 40)
        },
    ])
}

#[test]
fn a_tree_from_a_listing_is_in_order_from_a_to_z() {
    let tree = dated();
    assert_eq!(tree.in_order(TreeOrder::AToZ), tree);
    assert_eq!(TreeOrder::default(), TreeOrder::AToZ);
    assert_eq!(
        paths(tree.entries().iter()),
        [
            "Archive",
            "work",
            "work/chart.png",
            "work/early.md",
            "work/late.md",
            "Alpha.md",
            "beta.md",
            "gamma.md",
            "unknown.md",
        ]
    );
}

#[test]
fn from_z_to_a_turns_folders_and_files_round_and_keeps_folders_first() {
    assert_eq!(
        paths(dated().in_order(TreeOrder::ZToA).entries().iter()),
        [
            "work",
            "work/late.md",
            "work/early.md",
            "work/chart.png",
            "Archive",
            "unknown.md",
            "gamma.md",
            "beta.md",
            "Alpha.md",
        ]
    );
}

#[test]
fn by_time_orders_each_folders_files_and_leaves_folders_by_name() {
    assert_eq!(
        paths(dated().in_order(TreeOrder::NewestFirst).entries().iter()),
        [
            "Archive",
            "work",
            "work/late.md",
            "work/chart.png",
            "work/early.md",
            "beta.md",
            "gamma.md",
            "Alpha.md",
            "unknown.md",
        ]
    );
    assert_eq!(
        paths(dated().in_order(TreeOrder::OldestFirst).entries().iter()),
        [
            "Archive",
            "work",
            "work/early.md",
            "work/chart.png",
            "work/late.md",
            "Alpha.md",
            "gamma.md",
            "beta.md",
            "unknown.md",
        ]
    );
}

#[test]
fn files_of_one_moment_and_of_no_known_time_go_by_name() {
    let tree = Tree::from_entries(vec![
        changed("b.md", 7),
        changed("A.md", 7),
        changed("c.md", 9),
        entry("z.md", EntryKind::Note),
        entry("Y.md", EntryKind::Note),
    ]);
    assert_eq!(
        paths(tree.in_order(TreeOrder::NewestFirst).entries().iter()),
        ["c.md", "A.md", "b.md", "Y.md", "z.md"]
    );
    assert_eq!(
        paths(tree.in_order(TreeOrder::OldestFirst).entries().iter()),
        ["A.md", "b.md", "c.md", "Y.md", "z.md"]
    );
}

#[test]
fn every_order_holds_the_same_entries_and_is_offered_once() {
    let tree = dated();
    for order in TreeOrder::ALL {
        let ordered = tree.in_order(order);
        assert_eq!(ordered.entries().len(), tree.entries().len(), "{order:?}");
        // Whatever the order, the listing's order comes back from it.
        assert_eq!(ordered.in_order(TreeOrder::AToZ), tree, "{order:?}");
    }
    let offered: BTreeSet<String> = TreeOrder::ALL
        .iter()
        .map(|order| format!("{order:?}"))
        .collect();
    assert_eq!(offered.len(), TreeOrder::ALL.len());
}
