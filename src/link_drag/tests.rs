// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use pothi_editor::Document;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).expect("a valid vault path")
}

/// The open note's text after `note` is dropped at `at`.
fn dropped(text: &str, note: &str, at: Position, index: &Index) -> Document {
    let mut document = Document::new(text);
    for action in link_drop(&path(note), at, &path("daily/today.md"), index) {
        document.perform(action);
    }
    document
}

#[test]
fn a_dropped_note_is_linked_where_the_pointer_let_go_and_the_caret_follows() {
    let index = Index::new([(path("projects/plan.md"), ""), (path("daily/today.md"), "")]);
    let document = dropped(
        "see  here\nnext",
        "projects/plan.md",
        Position::new(0, 4),
        &index,
    );
    assert_eq!(document.text(), "see [[plan]] here\nnext");
    assert_eq!(document.head(), Position::new(0, 12));
}

#[test]
fn a_dropped_image_is_embedded_by_its_name_and_extension() {
    let index = Index::new([(path("pics/shot.png"), ""), (path("daily/today.md"), "")]);
    let document = dropped("a b", "pics/shot.png", Position::new(0, 2), &index);
    assert_eq!(document.text(), "a ![[shot.png]]b");
}

#[test]
fn notes_of_the_same_name_are_told_apart_by_their_folders() {
    let index = Index::new([
        (path("projects/plan.md"), ""),
        (path("archive/plan.md"), ""),
        (path("daily/today.md"), ""),
    ]);
    let document = dropped("", "archive/plan.md", Position::new(0, 0), &index);
    assert_eq!(document.text(), "[[archive/plan]]");
}

#[test]
fn a_drop_undoes_in_one_step() {
    let index = Index::new([(path("plan.md"), ""), (path("daily/today.md"), "")]);
    let mut document = dropped("ab", "plan.md", Position::new(0, 1), &index);
    assert_eq!(document.text(), "a[[plan]]b");
    document.perform(Action::Undo);
    assert_eq!(document.text(), "ab");
}

#[test]
fn a_press_becomes_a_drag_once_the_pointer_moves_the_threshold() {
    let mut drag = LinkDrag::pressed(path("plan.md"));
    assert_eq!(drag.dragged(), None);
    drag.moved((100.0, 50.0));
    drag.moved((104.0, 54.0));
    assert_eq!(drag.dragged(), None, "a shaky click stays a click");
    drag.moved((100.0, 50.0 + THRESHOLD));
    assert_eq!(drag.dragged(), Some(&path("plan.md")));
    drag.moved((100.0, 50.0));
    assert_eq!(
        drag.dragged(),
        Some(&path("plan.md")),
        "coming back keeps the drag"
    );
}
