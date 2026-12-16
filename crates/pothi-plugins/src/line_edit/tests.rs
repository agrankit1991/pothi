// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;

const NOTE: &str = "# Home\n- [ ] Buy milk\n- [ ] Call \u{e9}mile\n- [x] Done";

fn edit(line: u32, expected: &str, replacement: &str) -> LineEdit {
    let note = VaultPath::new("home.md").expect("a path");
    LineEdit::new(note, line, expected, replacement).expect("an edit of one line")
}

#[test]
fn an_edit_tells_its_note_and_its_replacement() {
    let edit = edit(1, "[ ]", "[x]");
    assert_eq!(edit.note().as_str(), "home.md");
    assert_eq!(edit.replacement(), "[x]");
}

#[test]
fn an_edit_is_of_one_line_or_none() {
    let note = || VaultPath::new("home.md").expect("a path");
    assert_eq!(LineEdit::new(note(), 0, "", "text"), None);
    assert_eq!(LineEdit::new(note(), 0, "a\nb", "text"), None);
    assert_eq!(LineEdit::new(note(), 0, "a", "text\n"), None);
    assert_eq!(LineEdit::new(note(), 0, "a\r", "text"), None);
    assert_eq!(LineEdit::new(note(), 0, "a", "\rtext"), None);
    assert!(LineEdit::new(note(), 0, "a", "").is_some());
}

#[test]
fn the_expected_text_is_replaced_on_its_line() {
    assert_eq!(
        edit(1, "[ ] Buy milk", "[x] Buy milk")
            .applied_to(NOTE)
            .as_deref(),
        Some("# Home\n- [x] Buy milk\n- [ ] Call \u{e9}mile\n- [x] Done")
    );
    assert_eq!(edit(0, "Home", "Away").place_in(NOTE), Some(2..6));
}

#[test]
fn the_last_line_needs_no_line_break_after_it() {
    assert_eq!(
        edit(3, "Done", "Over").applied_to(NOTE).as_deref(),
        Some("# Home\n- [ ] Buy milk\n- [ ] Call \u{e9}mile\n- [x] Over")
    );
}

#[test]
fn a_place_after_wider_characters_is_counted_in_bytes() {
    let place = edit(2, "mile", "milie").place_in(NOTE).expect("a place");
    assert_eq!(&NOTE[place], "mile");
}

#[test]
fn a_line_ending_in_a_carriage_return_keeps_it() {
    assert_eq!(
        edit(1, "two", "2")
            .applied_to("one\r\ntwo\r\nthree")
            .as_deref(),
        Some("one\r\n2\r\nthree")
    );
}

#[test]
fn text_on_another_line_is_left_alone() {
    assert_eq!(edit(2, "Buy milk", "Buy tea").applied_to(NOTE), None);
    assert_eq!(edit(0, "[ ]", "[x]").place_in(NOTE), None);
}

#[test]
fn a_line_the_note_does_not_have_is_no_place() {
    assert_eq!(edit(4, "Done", "Over").place_in(NOTE), None);
    assert_eq!(edit(u32::MAX, "Done", "Over").place_in(NOTE), None);
    assert_eq!(edit(0, "a", "b").place_in(""), None);
}

#[test]
fn text_a_line_holds_twice_is_not_replaced() {
    assert_eq!(edit(0, "ab", "x").place_in("ab ab"), None);
    assert_eq!(edit(0, "aa", "x").place_in("aaa"), None);
    assert_eq!(
        edit(0, "\u{e9}\u{e9}", "x").place_in("\u{e9}\u{e9}\u{e9}"),
        None
    );
    assert_eq!(
        edit(0, "ab", "x").applied_to("ab cd").as_deref(),
        Some("x cd")
    );
}
