// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `todo_list.rs`.

use super::*;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

/// An index of notes given as (path, text).
fn index(notes: &[(&str, &str)]) -> Index {
    Index::new(notes.iter().map(|&(note, text)| (path(note), text)))
}

#[test]
fn open_tasks_are_listed_under_their_notes() {
    let index = index(&[
        ("b.md", "- [ ] one\n- [x] done\n- [ ] two"),
        ("a.md", "text\n- [ ] first"),
        ("c.md", "- [x] nothing open"),
    ]);
    let list = todo_list(&index);
    let told: Vec<(&str, Vec<(usize, &str)>)> = list
        .notes
        .iter()
        .map(|group| (group.note.as_str(), group.tasks.clone()))
        .collect();
    assert_eq!(
        told,
        [
            ("a.md", vec![(1, "first")]),
            ("b.md", vec![(0, "one"), (2, "two")]),
        ]
    );
    assert_eq!(list.more, 0);
    let empty = Index::default();
    let none = todo_list(&empty);
    assert_eq!((none.notes.len(), none.more), (0, 0));
}

#[test]
fn tasks_past_the_limit_are_counted() {
    let many = "- [ ] task\n".repeat(SHOWN_TASKS - 1);
    let index = index(&[
        ("a.md", many.as_str()),
        ("b.md", "- [ ] x\n- [ ] y\n- [ ] z"),
    ]);
    let list = todo_list(&index);
    let shown: usize = list.notes.iter().map(|group| group.tasks.len()).sum();
    assert_eq!(shown, SHOWN_TASKS);
    assert_eq!(list.notes[1].tasks, [(0, "x")]);
    assert_eq!(list.more, 2);
}

#[test]
fn a_task_is_ticked_where_it_stands_and_nothing_else_changes() {
    let text = "# List\r\n- [ ] one\n  - [ ] nested `[ ]`\n- [x] done\n- [ ] one";
    assert_eq!(
        ticked(text, 1, "one").as_deref(),
        Some("# List\r\n- [x] one\n  - [ ] nested `[ ]`\n- [x] done\n- [ ] one")
    );
    assert_eq!(
        ticked(text, 2, "nested `[ ]`").as_deref(),
        Some("# List\r\n- [ ] one\n  - [x] nested `[ ]`\n- [x] done\n- [ ] one")
    );
    // The same text on another line is another task.
    assert_eq!(
        ticked(text, 4, "one").as_deref(),
        Some("# List\r\n- [ ] one\n  - [ ] nested `[ ]`\n- [x] done\n- [x] one")
    );
    assert_eq!(
        ticked("- [ ] first", 0, "first").as_deref(),
        Some("- [x] first")
    );
}

#[test]
fn a_line_that_no_longer_holds_the_task_is_left_alone() {
    let text = "- [ ] one\n- [x] done\nplain [ ] text";
    // Another text, a task already done, no task, a line past the end.
    assert_eq!(ticked(text, 0, "two"), None);
    assert_eq!(ticked(text, 1, "done"), None);
    assert_eq!(ticked(text, 2, "text"), None);
    assert_eq!(ticked(text, 3, "one"), None);
    assert_eq!(ticked(text, 99, "one"), None);
    assert_eq!(ticked("", 0, ""), None);
}
