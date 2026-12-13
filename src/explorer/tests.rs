// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `explorer.rs`. As its child module they reach its
//! private items.

use super::*;
use pothi_vault::EntryKind;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

fn tree(paths: &[(&str, EntryKind)]) -> Tree {
    Tree::from_entries(
        paths
            .iter()
            .map(|&(text, kind)| Entry {
                path: path(text),
                kind,
            })
            .collect(),
    )
}

/// `projects/archive/old.md` and `plan.md`, every folder closed.
fn explorer() -> Explorer {
    let mut explorer = Explorer::default();
    explorer.reset(tree(&[
        ("projects", EntryKind::Folder),
        ("projects/archive", EntryKind::Folder),
        ("projects/archive/old.md", EntryKind::Note),
        ("plan.md", EntryKind::Note),
    ]));
    explorer
}

fn shown(explorer: &Explorer) -> Vec<&str> {
    explorer
        .visible()
        .map(|entry| entry.path.as_str())
        .collect()
}

#[test]
fn folders_open_and_close() {
    let mut explorer = explorer();
    assert_eq!(shown(&explorer), ["projects", "plan.md"]);
    explorer.toggle(path("projects"));
    assert!(explorer.is_expanded(&path("projects")));
    assert_eq!(
        shown(&explorer),
        ["projects", "projects/archive", "plan.md"]
    );
    explorer.toggle(path("projects"));
    assert_eq!(shown(&explorer), ["projects", "plan.md"]);
}

#[test]
fn revealing_opens_every_folder_above() {
    let mut explorer = explorer();
    explorer.reveal(&path("projects/archive/old.md"));
    assert_eq!(
        shown(&explorer),
        [
            "projects",
            "projects/archive",
            "projects/archive/old.md",
            "plan.md"
        ]
    );
    assert!(!explorer.is_expanded(&path("projects/archive/old.md")));
}

#[test]
fn open_folders_follow_renames_and_forget_the_trash() {
    let mut explorer = explorer();
    explorer.reveal(&path("projects/archive/old.md"));
    explorer.follow(&FileChange::Rename {
        from: path("projects"),
        to: path("work"),
    });
    assert!(explorer.is_expanded(&path("work")));
    assert!(explorer.is_expanded(&path("work/archive")));
    assert!(!explorer.is_expanded(&path("projects")));

    explorer.follow(&FileChange::Trash(path("work")));
    assert!(!explorer.is_expanded(&path("work")));
    assert!(!explorer.is_expanded(&path("work/archive")));
}

#[test]
fn created_and_moved_entries_show() {
    let mut explorer = explorer();
    explorer.follow(&FileChange::CreateNote(path("projects/archive/new.md")));
    assert!(explorer.is_expanded(&path("projects/archive")));
    let mut explorer = self::explorer();
    explorer.follow(&FileChange::CreateFolder(path("projects/new")));
    assert!(explorer.is_expanded(&path("projects")));
    let mut explorer = self::explorer();
    explorer.follow(&FileChange::Rename {
        from: path("plan.md"),
        to: path("projects/archive/plan.md"),
    });
    assert!(explorer.is_expanded(&path("projects/archive")));
}

#[test]
fn only_the_newest_scan_is_taken_in() {
    let mut explorer = explorer();
    let older = explorer.start_scan();
    let newer = explorer.start_scan();
    let fresh = tree(&[("fresh.md", EntryKind::Note)]);
    assert_eq!(
        explorer.scanned(older, Ok(tree(&[("stale.md", EntryKind::Note)]))),
        Ok(false)
    );
    assert_eq!(explorer.scanned(newer, Ok(fresh.clone())), Ok(true));
    assert_eq!(explorer.tree(), &fresh);

    // Opening another vault drops scans of the previous one.
    let before = explorer.start_scan();
    explorer.reset(Tree::default());
    assert_eq!(explorer.scanned(before, Ok(fresh)), Ok(false));
    assert_eq!(explorer.tree(), &Tree::default());
}

#[test]
fn only_the_newest_scan_reports_its_failure() {
    let mut explorer = explorer();
    let older = explorer.start_scan();
    let newer = explorer.start_scan();
    assert_eq!(explorer.scanned(older, Err("stale".into())), Ok(false));
    assert_eq!(
        explorer.scanned(newer, Err("unreadable".into())),
        Err("unreadable".into())
    );
    assert_eq!(shown(&explorer), ["projects", "plan.md"]);
}
