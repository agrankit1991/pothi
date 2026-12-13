// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `list_edits.rs`. As its child module they reach its
//! private items.

use super::*;
use crate::markdown::style_lines;
use pothi_highlight::CodeHighlights;

fn lines_of(note: &str) -> Vec<String> {
    note.split('\n').map(str::to_owned).collect()
}

fn items_of(lines: &[String]) -> Vec<Option<ListItem>> {
    style_lines(lines, &mut CodeHighlights::default()).items
}

const fn at(line: usize, byte: usize) -> Position {
    Position::new(line, byte)
}

/// `note` after `edit` with the selection from `anchor` to `head`, and the
/// selection after it; `None` when the edit doesn't apply.
fn run(
    edit: ListEdit,
    note: &str,
    anchor: Position,
    head: Position,
) -> Option<(String, (Position, Position))> {
    let lines = lines_of(note);
    let replacement = edit(&lines, &items_of(&lines), (anchor, head))?;
    Some((applied(note, &replacement), replacement.selection))
}

/// `run` with a caret and no selection, giving the text and the caret.
fn at_caret(edit: ListEdit, note: &str, caret: Position) -> Option<(String, Position)> {
    run(edit, note, caret, caret).map(|(text, (_, head))| (text, head))
}

fn applied(note: &str, replacement: &Replacement) -> String {
    let lines = lines_of(note);
    let offset = |position: Position| {
        lines[..position.line]
            .iter()
            .map(|line| line.len() + 1)
            .sum::<usize>()
            + position.byte
    };
    let mut text = note.to_owned();
    text.replace_range(
        offset(replacement.start)..offset(replacement.end),
        &replacement.text,
    );
    text
}

fn caret(text: &str, position: Position) -> (String, Position) {
    (text.to_owned(), position)
}

#[test]
fn enter_starts_the_next_item_of_every_kind_of_list() {
    assert_eq!(
        at_caret(enter, "- milk", at(0, 6)),
        Some(caret("- milk\n- ", at(1, 2)))
    );
    assert_eq!(
        at_caret(enter, "9. nine", at(0, 7)),
        Some(caret("9. nine\n10. ", at(1, 4)))
    );
    assert_eq!(
        at_caret(enter, "3) x", at(0, 4)),
        Some(caret("3) x\n4) ", at(1, 3)))
    );
    assert_eq!(
        at_caret(enter, "- [x] done", at(0, 10)),
        Some(caret("- [x] done\n- [ ] ", at(1, 6)))
    );
    assert_eq!(
        at_caret(enter, "> * quoted", at(0, 10)),
        Some(caret("> * quoted\n> * ", at(1, 4)))
    );
    assert_eq!(
        at_caret(enter, "- a\n    + nested", at(1, 12)),
        Some(caret("- a\n    + nested\n    + ", at(2, 6)))
    );
}

#[test]
fn enter_inside_an_items_text_moves_the_rest_to_the_next_item() {
    assert_eq!(
        at_caret(enter, "- milk", at(0, 4)),
        Some(caret("- mi\n- lk", at(1, 2)))
    );
    assert_eq!(
        run(enter, "- abc", at(0, 3), at(0, 4)),
        Some(("- a\n- c".to_owned(), (at(1, 2), at(1, 2))))
    );
}

#[test]
fn enter_on_an_empty_item_ends_the_list_or_moves_it_out() {
    assert_eq!(
        at_caret(enter, "- a\n- ", at(1, 2)),
        Some(caret("- a\n", at(1, 0)))
    );
    assert_eq!(
        at_caret(enter, "- [ ] ", at(0, 6)),
        Some(caret("", at(0, 0)))
    );
    assert_eq!(
        at_caret(enter, "> - ", at(0, 4)),
        Some(caret("> ", at(0, 2)))
    );
    assert_eq!(
        at_caret(enter, "- a\n    - ", at(1, 6)),
        Some(caret("- a\n- ", at(1, 2)))
    );
    assert_eq!(
        at_caret(enter, "- a\n\t- ", at(1, 3)),
        Some(caret("- a\n- ", at(1, 2)))
    );
}

#[test]
fn enter_on_an_empty_numbered_sub_item_counts_on_in_the_list_it_joins() {
    let note = "1. First\n2. Second\n    1. sd\n    2. asd \n    3. asd\n    4. asd\n    5. ";
    assert_eq!(
        at_caret(enter, note, at(6, 7)),
        Some(caret(
            "1. First\n2. Second\n    1. sd\n    2. asd \n    3. asd\n    4. asd\n3. ",
            at(6, 3)
        ))
    );
    // The sub items after it start a list of their own under it.
    assert_eq!(
        at_caret(enter, "1. a\n    1. x\n    2. \n    3. z\n2. b", at(2, 7)),
        Some(caret("1. a\n    1. x\n2. \n    1. z\n3. b", at(2, 3)))
    );
}

#[test]
fn enter_in_a_numbered_list_counts_the_items_after_it_on() {
    assert_eq!(
        at_caret(enter, "1. a\n2. b\n3. c", at(0, 4)),
        Some(caret("1. a\n2. \n3. b\n4. c", at(1, 3)))
    );
    // Splitting an item, with its nested lines left under the new one.
    assert_eq!(
        at_caret(enter, "1. ab\n    - x\n2. c\n\ntext", at(0, 4)),
        Some(caret("1. a\n2. b\n    - x\n3. c\n\ntext", at(1, 3)))
    );
    // A selection across lines goes, and the list counts on past it.
    assert_eq!(
        run(enter, "1. ab\n2. cd\n3. e", at(0, 4), at(1, 4)),
        Some(("1. a\n2. d\n3. e".to_owned(), (at(1, 3), at(1, 3))))
    );
    // A number that grows a digit moves the caret with it.
    assert_eq!(
        at_caret(enter, "8. a\n9. b\n10. c", at(1, 4)),
        Some(caret("8. a\n9. b\n10. \n11. c", at(2, 4)))
    );
    // A nested list counts from 1 whatever it said.
    assert_eq!(
        at_caret(enter, "- a\n    1. x\n    1. y", at(1, 8)),
        Some(caret("- a\n    1. x\n    2. \n    3. y", at(2, 7)))
    );
}

#[test]
fn enter_outside_an_items_text_is_a_plain_line_break() {
    assert_eq!(at_caret(enter, "- a", at(0, 1)), None);
    assert_eq!(at_caret(enter, "plain", at(0, 5)), None);
    assert_eq!(run(enter, "- abc", at(0, 1), at(0, 4)), None);
    // Past the last line.
    assert_eq!(enter(&[], &[], (at(3, 0), at(3, 0))), None);
}

#[test]
fn the_next_marker_counts_on_and_keeps_its_delimiter() {
    assert_eq!(next_marker("-"), "-");
    assert_eq!(next_marker("+"), "+");
    assert_eq!(next_marker("1."), "2.");
    assert_eq!(next_marker("41)"), "42)");
    assert_eq!(
        next_marker("18446744073709551615."),
        "18446744073709551615."
    );
}

#[test]
fn tab_nests_an_item_and_its_lines_under_the_item_before() {
    assert_eq!(
        at_caret(indent, "- a\n- b\n    - c\n  more\n\n- d", at(1, 3)),
        Some(caret(
            "- a\n    - b\n        - c\n      more\n\n- d",
            at(1, 7)
        ))
    );
    // A list's first item has nothing to nest under.
    assert_eq!(at_caret(indent, "- a\n- b", at(0, 2)), None);
    // In a quote the level goes after the quote's marker.
    assert_eq!(
        at_caret(indent, "> - a\n> - b", at(1, 4)),
        Some(caret("> - a\n>     - b", at(1, 8)))
    );
}

#[test]
fn a_numbered_item_nested_by_tab_starts_its_sub_list_at_one() {
    // Markdown reads a numbered list under an item's text only when it
    // starts at 1: a nested `2.` would be more of the item's text, and
    // Enter on it would only break the line.
    assert_eq!(at_caret(enter, "1. First\n    2. Second", at(1, 13)), None);
    assert_eq!(
        at_caret(indent, "1. First\n2. Second", at(1, 9)),
        Some(caret("1. First\n    1. Second", at(1, 13)))
    );
    assert_eq!(
        at_caret(enter, "1. First\n    1. Second", at(1, 13)),
        Some(caret("1. First\n    1. Second\n    2. ", at(2, 7)))
    );
    // The items after it count on from the item it nests under.
    assert_eq!(
        at_caret(indent, "1. a\n2. b\n3. c\n4. d", at(1, 4)),
        Some(caret("1. a\n    1. b\n2. c\n3. d", at(1, 8)))
    );
    // Joining a sub list, it takes the next number there.
    assert_eq!(
        at_caret(indent, "1. a\n    1. x\n2. b\n3. c", at(2, 4)),
        Some(caret("1. a\n    1. x\n    2. b\n2. c", at(2, 8)))
    );
    // A shorter number moves the caret with the text after it.
    assert_eq!(
        at_caret(indent, "9. a\n10. b", at(1, 5)),
        Some(caret("9. a\n    1. b", at(1, 8)))
    );
    // A selection nests its items as one sub list.
    assert_eq!(
        run(indent, "1. a\n2. b\n3. c", at(1, 0), at(2, 4)),
        Some(("1. a\n    1. b\n    2. c".to_owned(), (at(1, 4), at(2, 8))))
    );
    // A list that starts above 1 keeps its start.
    assert_eq!(
        at_caret(indent, "5. a\n6. b\n7. c", at(1, 4)),
        Some(caret("5. a\n    1. b\n6. c", at(1, 8)))
    );
}

#[test]
fn a_new_item_nested_by_tab_and_typed_into_continues_on_enter() {
    let (note, at_end) = at_caret(enter, "1. First", at(0, 8)).unwrap();
    assert_eq!((note.as_str(), at_end), ("1. First\n2. ", at(1, 3)));
    let (note, nested) = at_caret(indent, &note, at_end).unwrap();
    assert_eq!((note.as_str(), nested), ("1. First\n    1. ", at(1, 7)));
    let typed = format!("{note}Second");
    assert_eq!(
        at_caret(enter, &typed, at(1, 13)),
        Some(caret("1. First\n    1. Second\n    2. ", at(2, 7)))
    );
}

#[test]
fn nesting_a_long_selection_counts_each_list_once() {
    let note = (1..=5000)
        .map(|number| format!("{number}. item"))
        .collect::<Vec<_>>()
        .join("\n");
    let (text, _) = run(indent, &note, at(1, 0), at(4999, 9)).unwrap();
    let expected = std::iter::once("1. item".to_owned())
        .chain((1..5000).map(|number| format!("    {number}. item")))
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(text, expected);
}

#[test]
fn a_numbered_item_moved_out_by_shift_tab_counts_on_in_its_new_list() {
    assert_eq!(
        at_caret(
            outdent,
            "1. a\n    1. b\n    2. c\n    3. d\n2. e",
            at(2, 8)
        ),
        Some(caret("1. a\n    1. b\n2. c\n    1. d\n3. e", at(2, 4)))
    );
    // Moving out two of them counts both lists once.
    assert_eq!(
        run(
            outdent,
            "1. a\n    1. b\n    2. c\n    3. d\n2. e",
            at(1, 5),
            at(2, 5)
        ),
        Some((
            "1. a\n2. b\n3. c\n    1. d\n4. e".to_owned(),
            (at(1, 1), at(2, 1))
        ))
    );
    // Bullets and other lists around it keep their text.
    assert_eq!(
        at_caret(outdent, "- a\n    1. b\n- c", at(1, 8)),
        Some(caret("- a\n1. b\n- c", at(1, 4)))
    );
}

#[test]
fn tab_on_a_selection_nests_every_item_it_touches() {
    let note = "- a\n- b\n- c";
    assert_eq!(
        run(indent, note, at(2, 1), at(1, 0)),
        Some(("- a\n    - b\n    - c".to_owned(), (at(2, 5), at(1, 4))))
    );
}

#[test]
fn tab_outside_lists_puts_in_spaces_or_indents_the_selected_lines() {
    assert_eq!(
        at_caret(indent, "text", at(0, 2)),
        Some(caret("te    xt", at(0, 6)))
    );
    assert_eq!(
        run(indent, "text", at(0, 1), at(0, 3)),
        Some(("t    t".to_owned(), (at(0, 5), at(0, 5))))
    );
    assert_eq!(
        run(indent, "one\n\ntwo", at(0, 1), at(2, 1)),
        Some(("    one\n\n    two".to_owned(), (at(0, 5), at(2, 5))))
    );
    // A selection ending at a line's start leaves that line be.
    assert_eq!(
        run(indent, "one\ntwo", at(0, 0), at(1, 0)),
        Some(("    one\ntwo".to_owned(), (at(0, 4), at(1, 0))))
    );
}

#[test]
fn shift_tab_moves_an_item_and_its_lines_out_a_level() {
    assert_eq!(
        at_caret(outdent, "- a\n    - b\n        - c", at(1, 6)),
        Some(caret("- a\n- b\n    - c", at(1, 2)))
    );
    assert_eq!(
        at_caret(outdent, "- a\n\t- b", at(1, 1)),
        Some(caret("- a\n- b", at(1, 0)))
    );
    // An item at the left stays, and so does a line with nothing to take.
    assert_eq!(at_caret(outdent, "- a\n- b", at(1, 2)), None);
    assert_eq!(at_caret(outdent, "plain", at(0, 2)), None);
}

#[test]
fn shift_tab_outside_lists_takes_a_level_off_each_selected_line() {
    assert_eq!(
        run(outdent, "      one\n  two\n", at(0, 7), at(1, 3)),
        Some(("  one\ntwo\n".to_owned(), (at(0, 3), at(1, 1))))
    );
}

#[test]
fn backspace_in_an_items_indentation_steps_back_a_level() {
    let note = "- a\n    - b\n        - c\n- d\n\t- e";
    let stepped = |caret| {
        let lines = lines_of(note);
        backspace(&lines, &items_of(&lines), caret)
            .map(|replacement| (applied(note, &replacement), replacement.selection.1))
    };
    assert_eq!(
        stepped(at(2, 8)),
        Some(caret("- a\n    - b\n    - c\n- d\n\t- e", at(2, 4)))
    );
    assert_eq!(
        stepped(at(2, 6)),
        Some(caret("- a\n    - b\n      - c\n- d\n\t- e", at(2, 4)))
    );
    assert_eq!(stepped(at(2, 5)), None);
    // Elsewhere Backspace takes one character as usual.
    assert_eq!(stepped(at(4, 1)), None);
    assert_eq!(stepped(at(2, 9)), None);
    assert_eq!(stepped(at(0, 0)), None);
    assert_eq!(stepped(at(9, 0)), None);
}

#[test]
fn backspace_moving_a_numbered_item_out_counts_both_lists_on() {
    let note = "1. a\n2. b\n    1. x\n    2. y\n    3. z";
    let lines = lines_of(note);
    let replacement = backspace(&lines, &items_of(&lines), at(3, 4)).unwrap();
    assert_eq!(
        (applied(note, &replacement), replacement.selection),
        (
            "1. a\n2. b\n    1. x\n3. y\n    1. z".to_owned(),
            (at(3, 0), at(3, 0))
        )
    );
}

#[test]
fn ticking_flips_a_checkbox_adds_one_or_starts_a_task() {
    let tick = |note: &str, line: usize, caret: Position| {
        let lines = lines_of(note);
        toggle_task(&lines, &items_of(&lines), line, false, (caret, caret))
            .map(|replacement| (applied(note, &replacement), replacement.selection.1))
    };
    assert_eq!(
        tick("- [ ] a", 0, at(0, 0)),
        Some(caret("- [x] a", at(0, 0)))
    );
    assert_eq!(
        tick("- [X] a", 0, at(0, 7)),
        Some(caret("- [ ] a", at(0, 7)))
    );
    assert_eq!(tick("- a", 0, at(0, 3)), Some(caret("- [ ] a", at(0, 7))));
    assert_eq!(tick("1. a", 0, at(0, 0)), Some(caret("1. [ ] a", at(0, 0))));
    assert_eq!(tick("-", 0, at(0, 1)), Some(caret("- [ ] ", at(0, 6))));
    assert_eq!(
        tick("text", 0, at(0, 4)),
        Some(caret("- [ ] text", at(0, 10)))
    );
    assert_eq!(
        tick("> quote", 0, at(0, 0)),
        Some(caret("> - [ ] quote", at(0, 0)))
    );
    // The caret on another line stays put.
    assert_eq!(
        tick("x\n- [ ] a", 1, at(0, 1)),
        Some(caret("x\n- [x] a", at(0, 1)))
    );
    assert_eq!(tick("a", 4, at(0, 0)), None);
    let lines = lines_of("code");
    assert_eq!(
        toggle_task(&lines, &items_of(&lines), 0, true, (at(0, 0), at(0, 0))),
        None
    );
}

#[test]
fn the_last_level_is_a_tab_or_up_to_four_spaces() {
    assert_eq!(last_level("\t\t- a", 0..2), 1..2);
    assert_eq!(last_level("      - a", 0..6), 2..6);
    assert_eq!(last_level("  - a", 0..2), 0..2);
}

#[test]
fn an_empty_item_tab_nested_under_text_still_moves_out_on_enter() {
    assert_eq!(
        at_caret(enter, "- a\n    - ", at(1, 6)),
        Some(caret("- a\n- ", at(1, 2)))
    );
    assert_eq!(
        at_caret(enter, "- a\n    - [ ] ", at(1, 10)),
        Some(caret("- a\n- [ ] ", at(1, 6)))
    );
    // Tab goes no deeper: nothing at that level to nest under.
    assert_eq!(at_caret(indent, "- a\n    - ", at(1, 6)), None);
}
