// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `note_folds.rs`. As its child module they reach its
//! private items.

use super::*;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

#[test]
fn a_notes_folds_are_kept_until_it_is_left_unfolded() {
    let mut folds = NoteFolds::default();
    assert_eq!(folds.of(&path("a.md")), [0_usize; 0]);
    folds.remember(&path("a.md"), &[2, 9]);
    folds.remember(&path("b.md"), &[0]);
    assert_eq!(folds.of(&path("a.md")), [2, 9]);
    assert_eq!(folds.of(&path("b.md")), [0]);
    folds.remember(&path("a.md"), &[4]);
    assert_eq!(folds.of(&path("a.md")), [4]);
    folds.remember(&path("a.md"), &[]);
    assert_eq!(folds.of(&path("a.md")), [0_usize; 0]);
    assert_eq!(folds, {
        let mut only_b = NoteFolds::default();
        only_b.remember(&path("b.md"), &[0]);
        only_b
    });
}

#[test]
fn folds_move_with_a_renamed_note_and_go_with_a_trashed_one() {
    let mut folds = NoteFolds::default();
    folds.remember(&path("old/a.md"), &[1]);
    folds.remember(&path("keep.md"), &[2]);
    folds.remember(&path("gone/b.md"), &[3]);
    folds.follow(&FileChange::Rename {
        from: path("old"),
        to: path("new"),
    });
    folds.follow(&FileChange::Trash(path("gone")));
    assert_eq!(folds.of(&path("new/a.md")), [1]);
    assert_eq!(folds.of(&path("old/a.md")), [0_usize; 0]);
    assert_eq!(folds.of(&path("keep.md")), [2]);
    assert_eq!(folds.of(&path("gone/b.md")), [0_usize; 0]);
}
