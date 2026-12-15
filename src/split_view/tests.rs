// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `split_view.rs`. As its child module they reach its
//! private items.

use super::*;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

fn tabs(notes: &[&str]) -> Vec<VaultPath> {
    notes.iter().map(|note| path(note)).collect()
}

/// A split with `a.md` open and `b.md` beside it on the right.
fn split() -> SplitView {
    let mut split = SplitView::default();
    split.follow(Some(&path("a.md")), &tabs(&["a.md", "b.md"]));
    split.show(path("b.md"));
    split.follow(Some(&path("a.md")), &tabs(&["a.md", "b.md"]));
    split
}

/// The note beside and whether it is on the left.
fn beside(split: &SplitView) -> Option<(&str, bool)> {
    split
        .beside()
        .map(|beside| (beside.note.as_str(), beside.is_left))
}

#[test]
fn a_note_shows_beside_the_open_one_on_the_right() {
    let mut split = SplitView::default();
    assert_eq!(split.beside(), None);
    split.follow(Some(&path("a.md")), &tabs(&["a.md", "b.md"]));
    assert_eq!(split.beside(), None);
    split.show(path("b.md"));
    assert_eq!(beside(&split), Some(("b.md", false)));
    split.close();
    assert_eq!(split.beside(), None);
}

#[test]
fn going_to_the_note_beside_leaves_each_note_on_its_side() {
    let mut split = split();
    let both = tabs(&["a.md", "b.md"]);
    // b.md, on the right, becomes the open note: a.md is beside it, on
    // the left, where it was.
    split.follow(Some(&path("b.md")), &both);
    assert_eq!(beside(&split), Some(("a.md", true)));
    split.follow(Some(&path("b.md")), &both);
    assert_eq!(beside(&split), Some(("a.md", true)));
    // And back.
    split.follow(Some(&path("a.md")), &both);
    assert_eq!(beside(&split), Some(("b.md", false)));
}

#[test]
fn another_note_opened_takes_the_open_notes_side() {
    let mut split = split();
    let all = tabs(&["a.md", "b.md", "c.md"]);
    split.follow(Some(&path("c.md")), &all);
    assert_eq!(beside(&split), Some(("b.md", false)));
    // Going beside then leaves c.md where a.md was.
    split.follow(Some(&path("b.md")), &all);
    assert_eq!(beside(&split), Some(("c.md", true)));
}

#[test]
fn the_split_ends_when_a_side_has_no_note_to_show() {
    // The note beside lost its tab.
    let mut gone = split();
    gone.follow(Some(&path("a.md")), &tabs(&["a.md"]));
    assert_eq!(gone.beside(), None);

    // No note is open.
    let mut closed = split();
    closed.follow(None, &tabs(&["b.md"]));
    assert_eq!(closed.beside(), None);

    // The open note's tab closed and the note beside took over: nothing
    // is left for the other side.
    let mut alone = split();
    alone.follow(Some(&path("b.md")), &tabs(&["b.md"]));
    assert_eq!(alone.beside(), None);
}

#[test]
fn a_renamed_note_stays_beside_and_the_note_left_is_found_under_its_new_name() {
    let mut split = split();
    split.follow_change(&FileChange::Rename {
        from: path("b.md"),
        to: path("notes/b.md"),
    });
    assert_eq!(beside(&split), Some(("notes/b.md", false)));
    split.follow_change(&FileChange::Rename {
        from: path("a.md"),
        to: path("first.md"),
    });
    let renamed = tabs(&["first.md", "notes/b.md"]);
    split.follow(Some(&path("first.md")), &renamed);
    split.follow(Some(&path("notes/b.md")), &renamed);
    assert_eq!(beside(&split), Some(("first.md", true)));
    // A trashed note beside keeps its place until its tab is seen gone.
    split.follow_change(&FileChange::Trash(path("first.md")));
    assert_eq!(beside(&split), Some(("first.md", true)));
    split.follow(Some(&path("notes/b.md")), &tabs(&["notes/b.md"]));
    assert_eq!(split.beside(), None);
    SplitView::default().follow_change(&FileChange::Trash(path("x.md")));
}
