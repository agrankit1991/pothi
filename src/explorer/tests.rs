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

fn folder(text: &str) -> Entry {
    Entry {
        path: path(text),
        kind: EntryKind::Folder,
    }
}

fn note(text: &str) -> Entry {
    Entry {
        path: path(text),
        kind: EntryKind::Note,
    }
}

#[test]
fn new_entries_go_to_the_selected_folder_else_the_open_notes_else_the_top() {
    let mut explorer = explorer();
    assert_eq!(explorer.working_folder(None), None);
    assert_eq!(explorer.highlighted(None), None);
    let old = path("projects/archive/old.md");
    assert_eq!(
        explorer.working_folder(Some(&old)),
        Some(path("projects/archive"))
    );
    assert_eq!(explorer.highlighted(Some(&old)), Some(&old));

    explorer.select(&folder("projects"), Some(&old));
    assert_eq!(explorer.working_folder(Some(&old)), Some(path("projects")));
    assert_eq!(explorer.highlighted(Some(&old)), Some(&path("projects")));

    // Clicking a note moves the selection to it.
    explorer.select(&note("plan.md"), Some(&old));
    assert_eq!(
        explorer.working_folder(Some(&old)),
        Some(path("projects/archive"))
    );
}

#[test]
fn a_folder_stays_selected_only_while_the_same_note_is_open() {
    let mut explorer = explorer();
    explorer.select(&folder("projects"), None);
    assert_eq!(explorer.working_folder(None), Some(path("projects")));
    let plan = path("plan.md");
    assert_eq!(explorer.working_folder(Some(&plan)), None);
    assert_eq!(explorer.highlighted(Some(&plan)), Some(&plan));
}

#[test]
fn the_selection_follows_renames_and_goes_with_the_trash_or_a_new_vault() {
    let mut explorer = explorer();
    let old = path("projects/archive/old.md");
    explorer.select(&folder("projects/archive"), Some(&old));
    explorer.follow(&FileChange::Rename {
        from: path("projects"),
        to: path("work"),
    });
    let moved = path("work/archive/old.md");
    assert_eq!(
        explorer.working_folder(Some(&moved)),
        Some(path("work/archive"))
    );
    explorer.follow(&FileChange::Trash(path("work/archive")));
    assert_eq!(explorer.working_folder(None), None);

    explorer.select(&folder("projects"), None);
    explorer.reset(Tree::default());
    assert_eq!(explorer.working_folder(None), None);
}

#[test]
fn a_selected_folder_gone_from_a_scan_is_no_longer_selected() {
    let mut explorer = explorer();
    let listing = || tree(&[("projects", EntryKind::Folder)]);
    explorer.select(&folder("projects"), None);
    let ticket = explorer.start_scan();
    assert_eq!(explorer.scanned(ticket, Ok(listing())), Ok(true));
    assert_eq!(explorer.working_folder(None), Some(path("projects")));

    explorer.select(&folder("projects/archive"), None);
    let ticket = explorer.start_scan();
    assert_eq!(explorer.scanned(ticket, Ok(listing())), Ok(true));
    assert_eq!(explorer.working_folder(None), None);
}

#[test]
fn only_the_newest_scans_ticket_is_newest() {
    let mut explorer = explorer();
    let older = explorer.start_scan();
    let newer = explorer.start_scan();
    assert!(!explorer.is_newest(older));
    assert!(explorer.is_newest(newer));
    explorer.reset(Tree::default());
    assert!(!explorer.is_newest(newer));
}

#[test]
fn a_height_in_the_list_falls_on_the_row_shown_there() {
    let explorer = explorer();
    let at = |offset| {
        explorer
            .entry_at(offset, 36.0)
            .map(|entry| entry.path.as_str())
    };
    assert_eq!(at(0.0), Some("projects"));
    assert_eq!(at(35.9), Some("projects"));
    assert_eq!(at(36.0), Some("plan.md"));
    assert_eq!(at(71.9), Some("plan.md"));
    assert_eq!(at(72.0), None, "under the last row");
    assert_eq!(at(1.0e12), None);
    assert_eq!(
        at(-4.0),
        Some("projects"),
        "the padding above the first row"
    );
    assert_eq!(at(f32::NAN), Some("projects"));
}
