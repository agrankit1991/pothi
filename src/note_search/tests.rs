// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;

/// No place shaded.
const NO_MARKS: [Mark; 0] = [];

/// Nothing for the editor to do.
const NO_ACTIONS: [Action; 0] = [];

/// A search for `query` showing over `document`.
fn searching(document: &Document, query: &str) -> NoteSearch {
    let mut search = NoteSearch::default();
    search.show(document, false);
    search.set_query(query.to_owned());
    search.refresh(document);
    search
}

/// Performs `actions` on `document`, as the app does with what a step
/// gives, and tells the search.
fn perform(search: &mut NoteSearch, document: &mut Document, actions: Vec<Action>) {
    for action in actions {
        document.perform(action);
    }
    search.arrived(document);
}

/// Steps through the places of `document` and returns where the
/// selection lands, as line and bytes.
fn stepped(search: &mut NoteSearch, document: &mut Document, step: Step) -> (usize, usize, usize) {
    let actions = search.step(document, step);
    perform(search, document, actions);
    let (start, end) = document.selection().expect("a place is selected");
    assert_eq!(start.line, end.line);
    (start.line, start.byte, end.byte)
}

/// A mark of bytes `start..end` on `line`.
fn mark(line: usize, start: usize, end: usize) -> Mark {
    Mark {
        line,
        bytes: start..end,
    }
}

#[test]
fn the_places_of_the_text_are_shaded_while_the_bar_shows() {
    let document = Document::new("one two\nTwo one\n\ntwo");
    let mut search = NoteSearch::default();
    assert!(!search.is_shown());
    search.set_query("two".to_owned());
    search.refresh(&document);
    assert_eq!(search.marks(), NO_MARKS);

    search.show(&document, false);
    assert!(search.is_shown());
    assert_eq!(
        search.marks(),
        [mark(0, 4, 7), mark(1, 0, 3), mark(3, 0, 3)]
    );

    search.hide();
    assert_eq!(search.marks(), NO_MARKS);
    assert_eq!(search.query(), "two");
}

#[test]
fn text_selected_within_a_line_becomes_the_text_looked_for() {
    let mut document = Document::new("alpha beta\ngamma");
    document.perform(Action::MoveTo {
        position: Position::new(0, 6),
        select: false,
    });
    document.perform(Action::MoveTo {
        position: Position::new(0, 10),
        select: true,
    });
    let mut search = NoteSearch::default();
    search.show(&document, false);
    assert_eq!(search.query(), "beta");
    // The selection is the one place, so the user is at it.
    assert_eq!(search.tally(&document), Tally::At(1, 1));

    document.perform(Action::SelectAll);
    search.show(&document, false);
    assert_eq!(search.query(), "beta", "text of several lines is left");
}

#[test]
fn cells_selected_whole_are_not_looked_for() {
    let mut document = Document::new("| a | b |\n|---|---|\n| one | two |");
    document.perform(Action::MoveTo {
        position: Position::new(2, 2),
        select: false,
    });
    document.perform(Action::MoveTo {
        position: Position::new(2, 8),
        select: true,
    });
    assert!(document.selects_whole_cells());
    let mut search = NoteSearch::default();
    search.show(&document, false);
    assert_eq!(search.query(), "");
}

#[test]
fn the_second_row_shows_once_asked_for_and_hides_by_its_toggle() {
    let document = Document::new("text");
    let mut search = NoteSearch::default();
    search.show(&document, false);
    assert!(!search.replaces());
    search.show(&document, true);
    assert!(search.replaces());
    search.show(&document, false);
    assert!(search.replaces(), "finding again keeps the row");
    search.toggle_replaces();
    assert!(!search.replaces());
    search.toggle_replaces();
    assert!(search.replaces());
}

#[test]
fn steps_go_through_the_places_and_around_the_notes_ends() {
    let mut document = Document::new("one two\ntwo one\n\ntwo");
    let mut search = searching(&document, "two");
    assert_eq!(search.tally(&document), Tally::Found(3));

    assert_eq!(stepped(&mut search, &mut document, Step::Next), (0, 4, 7));
    assert_eq!(search.tally(&document), Tally::At(1, 3));
    assert_eq!(stepped(&mut search, &mut document, Step::Next), (1, 0, 3));
    assert_eq!(stepped(&mut search, &mut document, Step::Next), (3, 0, 3));
    assert_eq!(search.tally(&document), Tally::At(3, 3));
    assert_eq!(stepped(&mut search, &mut document, Step::Next), (0, 4, 7));

    assert_eq!(
        stepped(&mut search, &mut document, Step::Previous),
        (3, 0, 3)
    );
    assert_eq!(
        stepped(&mut search, &mut document, Step::Previous),
        (1, 0, 3)
    );
}

#[test]
fn a_step_from_a_caret_goes_to_the_nearest_place_that_way() {
    let mut document = Document::new("one two\ntwo one\n\ntwo");
    let mut search = searching(&document, "two");
    document.perform(Action::MoveTo {
        position: Position::new(1, 5),
        select: false,
    });
    assert_eq!(search.tally(&document), Tally::Found(3));
    assert_eq!(stepped(&mut search, &mut document, Step::Next), (3, 0, 3));

    document.perform(Action::MoveTo {
        position: Position::new(1, 5),
        select: false,
    });
    assert_eq!(
        stepped(&mut search, &mut document, Step::Previous),
        (1, 0, 3)
    );

    // Before the first place, the way back leads to the last.
    document.perform(Action::MoveTo {
        position: Position::new(0, 0),
        select: false,
    });
    assert_eq!(
        stepped(&mut search, &mut document, Step::Previous),
        (3, 0, 3)
    );
    // After the last one, the way on leads to the first.
    document.perform(Action::MoveTo {
        position: Position::new(3, 3),
        select: false,
    });
    assert_eq!(stepped(&mut search, &mut document, Step::Next), (0, 4, 7));
}

#[test]
fn a_caret_at_a_places_start_steps_onto_it() {
    let mut document = Document::new("two two");
    let mut search = searching(&document, "two");
    assert_eq!(stepped(&mut search, &mut document, Step::Next), (0, 0, 3));
    assert_eq!(stepped(&mut search, &mut document, Step::Next), (0, 4, 7));
}

#[test]
fn nothing_found_leaves_the_selection_alone() {
    let mut document = Document::new("one\ntwo");
    let mut search = searching(&document, "three");
    assert_eq!(search.tally(&document), Tally::Nothing);
    assert_eq!(search.step(&document, Step::Next), NO_ACTIONS);
    assert_eq!(search.step(&document, Step::Previous), NO_ACTIONS);
    assert_eq!(search.seek(&document, Position::new(0, 0)), NO_ACTIONS);
    assert_eq!(search.replace_here(&document), None);
    assert_eq!(search.replace_all(&document), None);

    search.set_query(String::new());
    search.refresh(&document);
    assert_eq!(search.tally(&document), Tally::Idle);
    assert_eq!(search.step(&document, Step::Next), NO_ACTIONS);
    document.perform(Action::SelectAll);
    assert_eq!(search.tally(&document), Tally::Idle);
}

#[test]
fn text_typed_on_goes_on_from_the_place_the_user_is_at() {
    let mut document = Document::new("tea\ntwo teas\ntwo");
    let mut search = searching(&document, "t");
    let actions = search.seek(&document, Position::new(1, 0));
    perform(&mut search, &mut document, actions);
    assert_eq!(document.selected_text().as_deref(), Some("t"));
    assert_eq!(search.tally(&document), Tally::At(2, 4));

    // One more letter: the same place still matches and stays selected.
    search.set_query("tw".to_owned());
    let actions = search.resume(&document);
    perform(&mut search, &mut document, actions);
    assert_eq!(document.head(), Position::new(1, 2));
    assert_eq!(search.tally(&document), Tally::At(1, 2));

    // Text found only before the place: the search starts over at the
    // top.
    search.set_query("tea".to_owned());
    let actions = search.seek(&document, Position::new(1, 5));
    perform(&mut search, &mut document, actions);
    assert_eq!(document.head(), Position::new(0, 3));
}

#[test]
fn the_case_of_letters_counts_once_asked() {
    let document = Document::new("Note note NOTE");
    let mut search = searching(&document, "note");
    assert!(!search.matching().has(MatchSwitch::Case));
    assert_eq!(search.marks().len(), 3);
    search.toggle(MatchSwitch::Case);
    search.refresh(&document);
    assert!(search.matching().has(MatchSwitch::Case));
    assert_eq!(search.marks(), [mark(0, 5, 9)]);
}

#[test]
fn whole_words_and_patterns_narrow_what_is_found() {
    let document = Document::new("note notes\nkeynote note");
    let mut search = searching(&document, "note");
    assert_eq!(search.marks().len(), 4);
    search.toggle(MatchSwitch::WholeWords);
    search.refresh(&document);
    assert_eq!(search.marks(), [mark(0, 0, 4), mark(1, 8, 12)]);
    search.toggle(MatchSwitch::WholeWords);

    search.toggle(MatchSwitch::Pattern);
    search.set_query("notes?$".to_owned());
    search.refresh(&document);
    assert_eq!(search.marks(), [mark(0, 5, 10), mark(1, 8, 12)]);
    assert_eq!(search.tally(&document), Tally::Found(2));
}

#[test]
fn text_that_is_no_pattern_is_told_and_finds_nothing() {
    let mut document = Document::new("f(x) and (y)");
    let mut search = searching(&document, "(");
    assert_eq!(search.tally(&document), Tally::Found(2));
    search.toggle(MatchSwitch::Pattern);
    search.refresh(&document);
    assert_eq!(search.tally(&document), Tally::Invalid);
    assert_eq!(search.marks(), NO_MARKS);
    assert_eq!(search.step(&document, Step::Next), NO_ACTIONS);
    assert_eq!(search.replace_all(&document), None);
    assert!(search.replace_here(&document).is_none());
    // Typing the pattern to its end makes it one.
    search.set_query(r"\((\w)\)".to_owned());
    assert_eq!(stepped(&mut search, &mut document, Step::Next), (0, 1, 4));
    assert_eq!(search.tally(&document), Tally::At(1, 2));
    // An empty field is idle, pattern or not.
    search.set_query(String::new());
    search.refresh(&document);
    assert_eq!(search.tally(&document), Tally::Idle);
}

#[test]
fn a_patterns_groups_are_named_in_the_text_put_in() {
    let mut document = Document::new("Doe, Jane\nRoe, Richard");
    let mut search = searching(&document, r"(\w+), (\w+)");
    search.toggle(MatchSwitch::Pattern);
    search.set_replacement("$2 $1".to_owned());
    assert_eq!(stepped(&mut search, &mut document, Step::Next), (0, 0, 9));
    let (edit, after) = search
        .replace_here(&document)
        .expect("the user is at a place");
    document.perform(edit);
    assert_eq!(document.text(), "Jane Doe\nRoe, Richard");
    assert_eq!(after, Position::new(0, 8));

    let edit = search
        .replace_all(&document)
        .expect("the note holds the pattern");
    document.perform(edit);
    assert_eq!(document.text(), "Jane Doe\nRichard Roe");

    // Taken as typed, the same replacement goes in as written.
    let mut document = Document::new("a b");
    let mut search = searching(&document, "a");
    search.set_replacement("$0$0".to_owned());
    let edit = search.replace_all(&document).expect("the note holds it");
    document.perform(edit);
    assert_eq!(document.text(), "$0$0 b");
}

#[test]
fn the_places_follow_the_notes_text_and_the_note_shown() {
    let mut document = Document::new("one two");
    let mut search = searching(&document, "two");
    assert_eq!(stepped(&mut search, &mut document, Step::Next), (0, 4, 7));

    document.perform(Action::MoveTo {
        position: Position::new(0, 0),
        select: false,
    });
    document.perform(Action::Insert("two ".to_owned()));
    search.refresh(&document);
    assert_eq!(search.marks(), [mark(0, 0, 3), mark(0, 8, 11)]);
    assert_eq!(search.tally(&document), Tally::Found(2));

    let other = Document::new("no such word\nbut two here");
    search.refresh(&other);
    assert_eq!(search.marks(), [mark(1, 4, 7)]);
}

#[test]
fn a_caret_moved_off_a_place_is_at_none() {
    let mut document = Document::new("one two two");
    let mut search = searching(&document, "two");
    assert_eq!(stepped(&mut search, &mut document, Step::Next), (0, 4, 7));
    assert_eq!(search.tally(&document), Tally::At(1, 2));
    document.perform(Action::MoveTo {
        position: Position::new(0, 9),
        select: false,
    });
    assert_eq!(search.tally(&document), Tally::Found(2));
    assert_eq!(search.replace_here(&document), None);
    // The step goes by where the caret is.
    assert_eq!(stepped(&mut search, &mut document, Step::Next), (0, 4, 7));
}

#[test]
fn replacing_changes_the_place_the_user_is_at_and_goes_on_after_it() {
    let mut document = Document::new("a cat, a cat\nand a cat");
    let mut search = searching(&document, "cat");
    search.set_replacement("catcat".to_owned());
    assert_eq!(search.replacement(), "catcat");
    assert_eq!(stepped(&mut search, &mut document, Step::Next), (0, 2, 5));

    let (edit, after) = search
        .replace_here(&document)
        .expect("the user is at a place");
    document.perform(edit);
    assert_eq!(document.text(), "a catcat, a cat\nand a cat");
    assert_eq!(after, Position::new(0, 8));
    // The text put in holds the text looked for; the search goes on
    // after it.
    let actions = search.seek(&document, after);
    perform(&mut search, &mut document, actions);
    assert_eq!(
        document.selection(),
        Some((Position::new(0, 12), Position::new(0, 15)))
    );

    let (edit, after) = search
        .replace_here(&document)
        .expect("the user is at a place");
    document.perform(edit);
    assert_eq!(document.text(), "a catcat, a catcat\nand a cat");
    let actions = search.seek(&document, after);
    perform(&mut search, &mut document, actions);
    assert_eq!(
        document.selection(),
        Some((Position::new(1, 6), Position::new(1, 9)))
    );

    document.perform(Action::Undo);
    assert_eq!(document.text(), "a catcat, a cat\nand a cat");
}

#[test]
fn replacing_everything_is_one_undo_step() {
    let mut document = Document::new("नमस्ते cat\n\nCat and cat");
    let mut search = searching(&document, "cat");
    search.set_replacement("बिल्ली".to_owned());
    let edit = search
        .replace_all(&document)
        .expect("the note holds the text");
    document.perform(edit);
    assert_eq!(document.text(), "नमस्ते बिल्ली\n\nबिल्ली and बिल्ली");
    search.refresh(&document);
    assert_eq!(search.tally(&document), Tally::Nothing);

    document.perform(Action::Undo);
    assert_eq!(document.text(), "नमस्ते cat\n\nCat and cat");
    assert!(!document.can_undo());
}

#[test]
fn text_is_taken_out_by_an_empty_replacement() {
    let mut document = Document::new("a-b-c");
    let mut search = searching(&document, "-");
    let edit = search
        .replace_all(&document)
        .expect("the note holds the text");
    document.perform(edit);
    assert_eq!(document.text(), "abc");
}

#[test]
fn a_place_the_editor_settles_elsewhere_is_still_stepped_past() {
    // The text looked for runs over a cell's edge, where a table's grid
    // lets no selection start: the editor settles it into the cells.
    let mut document = Document::new("| a | b |\n|---|---|\n| a | b |\n\na | b");
    let mut search = searching(&document, "a | b");
    assert_eq!(search.marks().len(), 3);
    let mut seen = Vec::new();
    for _ in 0..4 {
        let actions = search.step(&document, Step::Next);
        perform(&mut search, &mut document, actions);
        let Tally::At(place, 3) = search.tally(&document) else {
            panic!("the user is at a place of three");
        };
        seen.push(place);
    }
    assert_eq!(seen, [1, 2, 3, 1]);

    // And the place itself is what a replacement changes.
    search.set_replacement("c".to_owned());
    let actions = search.step(&document, Step::Next);
    perform(&mut search, &mut document, actions);
    let (edit, _) = search
        .replace_here(&document)
        .expect("the user is at a place");
    document.perform(edit);
    assert_eq!(document.text(), "| a | b |\n|---|---|\n| c |\n\na | b");
}

#[test]
fn text_put_in_ends_where_its_last_line_does() {
    let start = Position::new(2, 5);
    assert_eq!(end_of_text("", start), start);
    assert_eq!(end_of_text("abc", start), Position::new(2, 8));
    assert_eq!(end_of_text("ab\ncd\nefg", start), Position::new(4, 3));
    assert_eq!(end_of_text("ab\n", start), Position::new(3, 0));
}
