// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `quick_switcher.rs`. As its child module they reach its
//! private items.

use super::*;
use crate::recent_notes::RecentNotes;
use pothi_index::Index;
use pothi_vault::{Entry, EntryKind, Tree};

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

/// A tree of the given notes, with their folders.
fn tree(notes: &[&str]) -> Tree {
    let mut entries = Vec::new();
    for note in notes {
        let note = path(note);
        let mut folder = note.parent();
        while let Some(path) = folder {
            folder = path.parent();
            entries.push(Entry {
                path,
                kind: EntryKind::Folder,
            });
        }
        entries.push(Entry {
            path: note,
            kind: EntryKind::Note,
        });
    }
    entries.sort_by(|one, other| one.path.cmp(&other.path));
    entries.dedup();
    Tree::from_entries(entries)
}

fn recent(notes: &[&str]) -> RecentNotes {
    let mut recent = RecentNotes::default();
    for note in notes.iter().rev() {
        recent.opened(&path(note));
    }
    recent
}

/// The choices for `query` as text: a note's path, or "+folder/name" for
/// a note to create.
fn offered(query: &str, tree: &Tree, recent: &RecentNotes, open: Option<&str>) -> Vec<String> {
    let mut switcher = QuickSwitcher::default();
    switcher.set_query(query.into());
    let open = open.map(path);
    let here = path("projects");
    let scope = Scope {
        tree,
        recent,
        open: open.as_ref(),
    };
    switcher
        .choices(scope, &Index::default(), Some(&here))
        .into_iter()
        .map(|choice| match choice.destination {
            Destination::Note(note) => note.as_str().to_owned(),
            Destination::NewNote { folder, name } => format!(
                "+{}{name}",
                folder.map_or_else(String::new, |folder| format!("{}/", folder.as_str()))
            ),
        })
        .collect()
}

#[test]
fn with_nothing_typed_recent_notes_come_first_then_the_rest_by_path() {
    let tree = tree(&["b.md", "a.md", "projects/c.md", "projects/d.md"]);
    let recent = recent(&["projects/d.md", "gone.md", "b.md", "a.md"]);
    assert_eq!(
        offered(" ", &tree, &recent, Some("a.md")),
        ["projects/d.md", "b.md", "projects/c.md"]
    );
}

#[test]
fn a_note_found_by_an_alias_is_offered_with_it() {
    let tree = tree(&["plan.md", "ideas.md"]);
    let names = Index::new([
        (path("plan.md"), "---\naliases: [Road map]\n---\n"),
        (path("ideas.md"), ""),
    ]);
    let recent = RecentNotes::default();
    let scope = Scope {
        tree: &tree,
        recent: &recent,
        open: None,
    };
    let mut switcher = QuickSwitcher::default();
    switcher.set_query("road".into());
    assert_eq!(
        switcher.choices(scope, &names, None),
        [Choice {
            destination: Destination::Note(path("plan.md")),
            alias: Some("Road map".to_owned()),
        }]
    );
    switcher.set_query("plan".into());
    assert_eq!(
        switcher.choices(scope, &names, None),
        [Choice {
            destination: Destination::Note(path("plan.md")),
            alias: None,
        }]
    );
    // A name no note or alias matches is offered as a new note.
    switcher.set_query("fresh".into());
    assert_eq!(
        switcher.choices(scope, &names, None),
        [Choice {
            destination: Destination::NewNote {
                folder: None,
                name: "fresh".to_owned(),
            },
            alias: None,
        }]
    );
}

#[test]
fn at_most_a_screenful_is_offered() {
    let names: Vec<String> = (0..20)
        .map(|number| format!("note {number:02}.md"))
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let tree = tree(&names);
    let recent = recent(&names);
    assert_eq!(offered("", &tree, &recent, None).len(), SHOWN);
    assert_eq!(offered("note", &tree, &recent, None).len(), SHOWN);
}

#[test]
fn typed_letters_rank_matches_and_ties_go_to_the_shorter_path() {
    let tree = tree(&[
        "projects/roadmap.md",
        "daily/broad.md",
        "roadmap.md",
        "ideas.md",
    ]);
    let recent = RecentNotes::default();
    assert_eq!(
        offered("road", &tree, &recent, None),
        ["roadmap.md", "projects/roadmap.md", "daily/broad.md"]
    );
    // The open note stays findable by name.
    assert_eq!(
        offered("ideas", &tree, &recent, Some("ideas.md")),
        ["ideas.md"]
    );
}

#[test]
fn when_nothing_matches_the_typed_note_is_offered_for_creating() {
    let tree = tree(&["plan.md", "projects/old.md", "daily/day.md"]);
    let recent = RecentNotes::default();
    assert_eq!(
        offered("New idea", &tree, &recent, None),
        ["+projects/New idea"]
    );
    assert_eq!(
        offered("daily/Zest.md", &tree, &recent, None),
        ["+daily/Zest"]
    );
    // A folder's path lists its notes; one that matches nothing names no note.
    assert_eq!(offered("daily/", &tree, &recent, None), ["daily/day.md"]);
    assert_eq!(offered("zzz/", &tree, &recent, None), [] as [&str; 0]);
}

#[test]
fn the_selection_moves_round_the_choices_and_resets_on_typing() {
    let mut switcher = QuickSwitcher::default();
    assert_eq!(switcher.selected(0), None);
    switcher.select_next(0);
    switcher.select_previous(0);
    assert_eq!(switcher.selected(3), Some(0));
    switcher.select_previous(3);
    assert_eq!(switcher.selected(3), Some(2));
    switcher.select_next(3);
    assert_eq!(switcher.selected(3), Some(0));
    switcher.select_next(3);
    switcher.select_next(3);
    // Fewer choices keep the selection within them.
    assert_eq!(switcher.selected(1), Some(0));
    switcher.set_query("x".into());
    assert_eq!(switcher.query(), "x");
    assert_eq!(switcher.selected(3), Some(0));
}

#[test]
fn a_press_is_outside_unless_the_switcher_reported_it_first() {
    let mut switcher = QuickSwitcher::default();
    assert!(switcher.press_landed_outside());
    switcher.pressed_inside();
    assert!(!switcher.press_landed_outside());
    // The report covers one press only.
    assert!(switcher.press_landed_outside());
}
