// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `recent_notes.rs`. As its child module they reach its
//! private items.

use super::*;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

fn listed(recent: &RecentNotes) -> Vec<&str> {
    recent.iter().map(VaultPath::as_str).collect()
}

#[test]
fn the_newest_note_comes_first_and_each_note_once() {
    let mut recent = RecentNotes::default();
    for note in ["a.md", "b.md", "a.md", "c.md"] {
        recent.opened(&path(note));
    }
    assert_eq!(listed(&recent), ["c.md", "a.md", "b.md"]);
}

#[test]
fn the_oldest_note_drops_off_a_full_list() {
    let mut recent = RecentNotes::default();
    for number in 0..=LIMIT {
        recent.opened(&path(&format!("{number}.md")));
    }
    assert_eq!(recent.iter().count(), LIMIT);
    assert_eq!(listed(&recent).last(), Some(&"1.md"));
}

#[test]
fn renamed_notes_move_and_trashed_notes_leave() {
    let mut recent = RecentNotes::default();
    for note in ["old/a.md", "keep.md", "gone/b.md"] {
        recent.opened(&path(note));
    }
    recent.follow(&FileChange::Rename {
        from: path("old"),
        to: path("new"),
    });
    recent.follow(&FileChange::Trash(path("gone")));
    assert_eq!(listed(&recent), ["keep.md", "new/a.md"]);
}
