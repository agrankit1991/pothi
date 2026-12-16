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
                modified: None,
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
fn a_filter_shows_what_it_finds_under_its_folders() {
    let mut explorer = explorer();
    assert_eq!(explorer.filter(), "");
    assert_eq!(shown(&explorer), ["projects", "plan.md"]);
    // A note deep in closed folders shows, with the folders above it.
    explorer.set_filter("OLD".into());
    assert_eq!(explorer.filter(), "OLD");
    assert_eq!(
        shown(&explorer),
        ["projects", "projects/archive", "projects/archive/old.md"]
    );
    assert!(explorer.is_expanded(&path("projects")));
    // A folder found by its own name shows without what it holds, and a
    // note is found by its name without the ending.
    explorer.set_filter("arch".into());
    assert_eq!(shown(&explorer), ["projects", "projects/archive"]);
    explorer.set_filter("md".into());
    assert_eq!(shown(&explorer).len(), 0);
    explorer.set_filter("p".into());
    assert_eq!(shown(&explorer), ["projects", "plan.md"]);
    // Emptied, the tree is as it was: the folders still closed.
    explorer.set_filter("  ".into());
    assert_eq!(shown(&explorer), ["projects", "plan.md"]);
    assert!(!explorer.is_expanded(&path("projects")));
}

#[test]
fn a_filter_follows_a_new_listing_and_ends_with_the_vault() {
    let mut explorer = explorer();
    explorer.set_filter("new".into());
    assert_eq!(shown(&explorer).len(), 0);
    let ticket = explorer.request_scan().expect("no scan is under way");
    let listed = tree(&[
        ("projects", EntryKind::Folder),
        ("projects/new.md", EntryKind::Note),
        ("plan.md", EntryKind::Note),
    ]);
    explorer.scanned(ticket, Ok(listed));
    assert_eq!(shown(&explorer), ["projects", "projects/new.md"]);
    explorer.reset(tree(&[
        ("new.md", EntryKind::Note),
        ("other.md", EntryKind::Note),
    ]));
    assert_eq!(explorer.filter(), "");
    assert_eq!(shown(&explorer), ["new.md", "other.md"]);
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
fn a_scan_with_nothing_asked_since_is_taken_in() {
    let mut explorer = explorer();
    let scan = explorer.request_scan().expect("a scan to start");
    let fresh = tree(&[("fresh.md", EntryKind::Note)]);

    assert_eq!(
        explorer.scanned(scan, Ok(fresh.clone())),
        Scanned {
            outcome: Ok(true),
            next: None
        }
    );
    assert_eq!(explorer.tree(), &fresh);
}

#[test]
fn a_scan_overtaken_by_a_change_is_dropped_and_one_more_follows() {
    let mut explorer = explorer();
    let overtaken = explorer.request_scan().expect("a scan to start");
    // Changes while it runs start nothing more.
    assert_eq!(explorer.request_scan(), None);
    assert_eq!(explorer.request_scan(), None);

    let scanned = explorer.scanned(overtaken, Ok(tree(&[("stale.md", EntryKind::Note)])));

    // Its listing may miss those changes, so the tree waits for the next.
    assert_eq!(scanned.outcome, Ok(false));
    assert_eq!(shown(&explorer), ["projects", "plan.md"]);
    let following = scanned.next.expect("one more scan");
    let fresh = tree(&[("fresh.md", EntryKind::Note)]);
    assert_eq!(
        explorer.scanned(following, Ok(fresh.clone())),
        Scanned {
            outcome: Ok(true),
            next: None
        }
    );
    assert_eq!(explorer.tree(), &fresh);
}

#[test]
fn a_scan_of_a_vault_since_closed_is_dropped() {
    let mut explorer = explorer();
    let before = explorer.request_scan().expect("a scan to start");

    explorer.reset(Tree::default());

    assert_eq!(
        explorer.scanned(before, Ok(tree(&[("old.md", EntryKind::Note)]))),
        Scanned {
            outcome: Ok(false),
            next: None
        }
    );
    assert_eq!(explorer.tree(), &Tree::default());
    // The vault opened since is scanned at once.
    assert!(explorer.request_scan().is_some());
}

#[test]
fn only_a_scan_that_is_taken_in_reports_its_failure() {
    let mut explorer = explorer();
    let overtaken = explorer.request_scan().expect("a scan to start");
    assert_eq!(explorer.request_scan(), None);
    let scanned = explorer.scanned(overtaken, Err("stale".into()));
    assert_eq!(scanned.outcome, Ok(false));

    let following = scanned.next.expect("one more scan");
    assert_eq!(
        explorer.scanned(following, Err("unreadable".into())),
        Scanned {
            outcome: Err("unreadable".into()),
            next: None
        }
    );
    assert_eq!(shown(&explorer), ["projects", "plan.md"]);
}

fn folder(text: &str) -> Entry {
    Entry {
        path: path(text),
        kind: EntryKind::Folder,
        modified: None,
    }
}

fn note(text: &str) -> Entry {
    Entry {
        path: path(text),
        kind: EntryKind::Note,
        modified: None,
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
    let scan = explorer.request_scan().expect("a scan to start");
    assert_eq!(explorer.scanned(scan, Ok(listing())).outcome, Ok(true));
    assert_eq!(explorer.working_folder(None), Some(path("projects")));

    explorer.select(&folder("projects/archive"), None);
    let scan = explorer.request_scan().expect("a scan to start");
    assert_eq!(explorer.scanned(scan, Ok(listing())).outcome, Ok(true));
    assert_eq!(explorer.working_folder(None), None);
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

#[test]
fn every_folder_closes_at_once_and_the_selected_one_stays_selected() {
    let mut explorer = explorer();
    assert!(!explorer.has_open_folders());
    explorer.reveal(&path("projects/archive/old.md"));
    let archive = Entry {
        path: path("projects/archive"),
        kind: EntryKind::Folder,
        modified: None,
    };
    explorer.select(&archive, None);
    assert!(explorer.has_open_folders());
    assert_eq!(shown(&explorer).len(), 4);

    explorer.collapse_all();
    assert!(!explorer.has_open_folders());
    assert_eq!(shown(&explorer), ["projects", "plan.md"]);
    assert_eq!(explorer.working_folder(None), Some(archive.path));
}

#[test]
fn a_row_is_marked_by_what_its_entry_is() {
    let mut explorer = Explorer::default();
    explorer.reset(tree(&[
        ("pics", EntryKind::Folder),
        ("pics/cat.png", EntryKind::Image),
        ("plan.md", EntryKind::Note),
    ]));
    let marks = |explorer: &Explorer| -> Vec<RowMark> {
        explorer
            .visible()
            .map(|entry| explorer.mark(entry))
            .collect()
    };
    assert_eq!(marks(&explorer), [RowMark::ClosedFolder, RowMark::Note]);
    explorer.toggle(path("pics"));
    assert_eq!(
        marks(&explorer),
        [RowMark::OpenFolder, RowMark::Image, RowMark::Note]
    );
    // A note's place is empty; every other mark is an icon of its own.
    assert_eq!(RowMark::Note.icon_name(), None);
    let icons =
        [RowMark::ClosedFolder, RowMark::OpenFolder, RowMark::Image].map(RowMark::icon_name);
    assert!(icons.iter().all(Option::is_some), "{icons:?}");
    assert!(icons[0] != icons[1] && icons[1] != icons[2], "{icons:?}");
}

/// A note that last changed `seconds` after some moment.
fn changed(text: &str, seconds: u64) -> Entry {
    Entry {
        modified: Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds)),
        ..note(text)
    }
}

#[test]
fn the_tree_shows_the_listing_in_the_order_asked_for() {
    let listing = Tree::from_entries(vec![
        folder("work"),
        changed("work/gamma.md", 20),
        changed("alpha.md", 10),
        changed("beta.md", 30),
    ]);
    let mut explorer = Explorer::default();
    explorer.reset(listing.clone());
    assert_eq!(explorer.order(), TreeOrder::AToZ);
    assert_eq!(shown(&explorer), ["work", "alpha.md", "beta.md"]);

    explorer.set_order(TreeOrder::NewestFirst);
    assert_eq!(explorer.order(), TreeOrder::NewestFirst);
    assert_eq!(shown(&explorer), ["work", "beta.md", "alpha.md"]);
    // The listing itself stays as it came.
    assert_eq!(explorer.tree(), &listing);
    // A row's place follows the order shown.
    let second = explorer
        .entry_at(30.0, 20.0)
        .map(|entry| entry.path.as_str());
    assert_eq!(second, Some("beta.md"));

    // A filter finds in that order too.
    explorer.set_filter("a".to_owned());
    assert_eq!(
        shown(&explorer),
        ["work", "work/gamma.md", "beta.md", "alpha.md"]
    );
    explorer.set_filter(String::new());

    // A new listing and another vault are shown in the order chosen.
    let scan = explorer.request_scan().expect("a scan to start");
    let fresh = Tree::from_entries(vec![changed("alpha.md", 40), changed("beta.md", 30)]);
    assert_eq!(explorer.scanned(scan, Ok(fresh)).outcome, Ok(true));
    assert_eq!(shown(&explorer), ["alpha.md", "beta.md"]);
    explorer.reset(listing);
    assert_eq!(shown(&explorer), ["work", "beta.md", "alpha.md"]);

    explorer.set_order(TreeOrder::ZToA);
    assert_eq!(shown(&explorer), ["work", "beta.md", "alpha.md"]);
    explorer.set_order(TreeOrder::OldestFirst);
    assert_eq!(shown(&explorer), ["work", "alpha.md", "beta.md"]);
    explorer.set_order(TreeOrder::AToZ);
    assert_eq!(shown(&explorer), ["work", "alpha.md", "beta.md"]);
}
