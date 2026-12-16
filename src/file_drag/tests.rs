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
    let mut drag = FileDrag::pressed(path("plan.md"));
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

fn entry(text: &str, kind: EntryKind) -> Entry {
    Entry {
        path: path(text),
        kind,
        modified: None,
    }
}

/// `projects/old.md`, `projects/pics/a.png` and `plan.md`.
fn tree() -> Tree {
    Tree::from_entries(vec![
        entry("projects", EntryKind::Folder),
        entry("projects/pics", EntryKind::Folder),
        entry("projects/pics/a.png", EntryKind::Image),
        entry("projects/old.md", EntryKind::Note),
        entry("plan.md", EntryKind::Note),
    ])
}

/// A drag of `file` under way, the pointer not yet over the tree.
fn dragging(file: &str) -> FileDrag {
    let mut drag = FileDrag::pressed(path(file));
    drag.moved((0.0, 0.0));
    drag.moved((0.0, THRESHOLD));
    drag
}

fn within(folder: &str) -> DropFolder {
    DropFolder::Within(path(folder))
}

#[test]
fn a_row_stands_for_the_folder_a_drop_on_it_goes_into() {
    let under = |text, kind| DropFolder::under(Some(&entry(text, kind)));
    assert_eq!(under("projects", EntryKind::Folder), within("projects"));
    assert_eq!(
        under("projects/old.md", EntryKind::Note),
        within("projects")
    );
    assert_eq!(
        under("projects/pics/a.png", EntryKind::Image),
        within("projects/pics")
    );
    assert_eq!(under("plan.md", EntryKind::Note), DropFolder::TopLevel);
    assert_eq!(DropFolder::under(None), DropFolder::TopLevel);
}

#[test]
fn letting_go_over_a_folder_moves_the_file_there_under_its_own_name() {
    let mut drag = dragging("plan.md");
    drag.over(within("projects/pics"));
    assert_eq!(drag.drop_folder(), Some(&within("projects/pics")));
    assert_eq!(
        drag.released(&tree()),
        Some(TreeDrop::Move(FileChange::Rename {
            from: path("plan.md"),
            to: path("projects/pics/plan.md"),
        }))
    );
    let mut drag = dragging("projects/pics/a.png");
    drag.over(DropFolder::TopLevel);
    assert_eq!(
        drag.released(&tree()),
        Some(TreeDrop::Move(FileChange::Rename {
            from: path("projects/pics/a.png"),
            to: path("a.png"),
        }))
    );
}

#[test]
fn letting_go_moves_nothing_without_a_drag_away_from_the_tree_or_in_the_files_folder() {
    let mut pressed = FileDrag::pressed(path("plan.md"));
    pressed.over(within("projects"));
    assert_eq!(pressed.drop_folder(), None, "a press is no drag yet");
    assert_eq!(pressed.released(&tree()), None);

    let mut drag = dragging("plan.md");
    assert_eq!(drag.released(&tree()), None, "not over the tree");
    drag.over(within("projects"));
    drag.left_tree();
    assert_eq!(drag.drop_folder(), None);
    assert_eq!(drag.released(&tree()), None, "the pointer left the tree");

    drag.over(DropFolder::TopLevel);
    assert_eq!(drag.drop_folder(), None, "plan.md is at the top already");
    assert_eq!(drag.released(&tree()), None);
    let mut drag = dragging("projects/old.md");
    drag.over(within("projects"));
    assert_eq!(drag.released(&tree()), None);
}

#[test]
fn a_folder_that_has_an_entry_of_that_name_keeps_the_file_out() {
    let mut drag = dragging("projects/old.md");
    drag.over(within("projects/pics"));
    let mut entries = tree().entries().to_vec();
    entries.push(entry("projects/pics/old.md", EntryKind::Note));
    assert_eq!(
        drag.released(&Tree::from_entries(entries)),
        Some(TreeDrop::Taken(path("projects/pics/old.md")))
    );
}

#[test]
fn a_dragged_file_is_held_where_the_pointer_last_was() {
    let mut drag = FileDrag::pressed(path("plan.md"));
    assert_eq!(drag.held(), None);
    drag.moved((100.0, 50.0));
    assert_eq!(drag.held(), None, "a press is no drag yet");
    drag.moved((100.0, 50.0 + THRESHOLD));
    assert_eq!(drag.held(), Some((&path("plan.md"), (100.0, 58.0))));
    drag.moved((300.0, 200.0));
    assert_eq!(drag.held(), Some((&path("plan.md"), (300.0, 200.0))));
}
