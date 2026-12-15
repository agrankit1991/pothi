// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;

/// No place at all.
const NOWHERE: [Range<usize>; 0] = [];

/// One place alone, as a list of places.
fn one_place(place: Range<usize>) -> Vec<Range<usize>> {
    vec![place]
}

/// Text matched as typed, in any case.
const AS_TYPED: Matching = Matching {
    matches_case: false,
    whole_words: false,
    is_pattern: false,
};

/// `AS_TYPED` with `switches` turned on.
fn with(switches: &[MatchSwitch]) -> Matching {
    let mut matching = AS_TYPED;
    for switch in switches {
        matching.toggle(*switch);
    }
    matching
}

/// A query the test knows to be valid.
fn query(text: &str, matching: Matching) -> TextQuery {
    TextQuery::new(text, matching).expect("the text is a valid query")
}

/// The pieces of `line` that `text` is found in.
fn found<'a>(text: &str, matching: Matching, line: &'a str) -> Vec<&'a str> {
    query(text, matching)
        .found_in(line)
        .into_iter()
        .map(|range| &line[range])
        .collect()
}

#[test]
fn each_switch_turns_on_and_off_by_itself() {
    let mut matching = Matching::default();
    assert_eq!(matching, AS_TYPED);
    for switch in [
        MatchSwitch::Case,
        MatchSwitch::WholeWords,
        MatchSwitch::Pattern,
    ] {
        assert!(!matching.has(switch));
        matching.toggle(switch);
        assert!(matching.has(switch));
        assert_eq!(matching, with(&[switch]));
        matching.toggle(switch);
        assert_eq!(matching, AS_TYPED);
    }
}

#[test]
fn text_is_found_whatever_its_case_unless_the_case_counts() {
    let line = "A note, a Note and a NOTE";
    let cased = with(&[MatchSwitch::Case]);
    assert_eq!(found("note", AS_TYPED, line), ["note", "Note", "NOTE"]);
    assert_eq!(found("NoTe", AS_TYPED, line), ["note", "Note", "NOTE"]);
    assert_eq!(found("Note", cased, line), ["Note"]);
    assert_eq!(found("nOTE", cased, line), Vec::<&str>::new());
}

#[test]
fn places_come_in_order_and_share_no_byte() {
    let query = query("aa", AS_TYPED);
    assert_eq!(query.found_in("aaaaa"), [0..2, 2..4]);
    assert_eq!(query.found_in("a aa a"), one_place(2..4));
    assert_eq!(query.found_in(""), NOWHERE);
}

#[test]
fn an_empty_query_finds_nothing() {
    for matching in [
        AS_TYPED,
        with(&[MatchSwitch::Pattern, MatchSwitch::WholeWords]),
    ] {
        let query = query("", matching);
        assert!(query.is_empty());
        assert_eq!(query.found_in("any text"), NOWHERE);
    }
    assert!(!query(" ", AS_TYPED).is_empty());
    assert!(TextQuery::default().is_empty());
}

#[test]
fn spaces_and_marks_are_taken_as_typed() {
    assert_eq!(found("a.c", AS_TYPED, "abc a.c"), ["a.c"]);
    assert_eq!(
        found("two  spaces", AS_TYPED, "two spaces, two  spaces"),
        ["two  spaces"]
    );
    assert_eq!(
        found("[[", with(&[MatchSwitch::Case]), "see [[Home]]"),
        ["[["]
    );
    assert_eq!(found("(", AS_TYPED, "f(x)"), ["("]);
    assert_eq!(found("$1", AS_TYPED, "costs $1"), ["$1"]);
}

#[test]
fn text_beyond_ascii_is_found_at_its_own_bytes() {
    let line = "नमस्ते दुनिया, Ärger und ärger";
    assert_eq!(found("दुनिया", AS_TYPED, line), ["दुनिया"]);
    assert_eq!(found("ÄRGER", AS_TYPED, line), ["Ärger", "ärger"]);
    assert_eq!(found("ärger", with(&[MatchSwitch::Case]), line), ["ärger"]);
    let start = line.find("दुनिया").expect("the word is there");
    assert_eq!(
        query("दुनिया", AS_TYPED).found_in(line),
        one_place(start..start + "दुनिया".len())
    );
}

#[test]
fn whole_words_leave_out_text_inside_a_longer_word() {
    let words = with(&[MatchSwitch::WholeWords]);
    let line = "note notes keynote Note, note-taking";
    assert_eq!(found("note", AS_TYPED, line).len(), 5);
    assert_eq!(found("note", words, line), ["note", "Note", "note"]);
    assert_eq!(found("a note", words, "a note, a notebook"), ["a note"]);
    // Words of other scripts have edges too.
    assert_eq!(found("दुनिया", words, "दुनिया दुनियादारी"), ["दुनिया"]);
}

#[test]
fn a_pattern_finds_what_it_describes() {
    let pattern = with(&[MatchSwitch::Pattern]);
    let line = "due 2026-12-15, done 2026-01-02, id 12";
    assert_eq!(
        found(r"\d{4}-\d{2}-\d{2}", pattern, line),
        ["2026-12-15", "2026-01-02"]
    );
    assert_eq!(found("due|done", pattern, line), ["due", "done"]);
    assert_eq!(found("DUE", pattern, line), ["due"]);
    assert_eq!(
        found(
            "DUE",
            with(&[MatchSwitch::Pattern, MatchSwitch::Case]),
            line
        ),
        Vec::<&str>::new()
    );
    assert_eq!(found("^due", pattern, line), ["due"]);
    assert_eq!(found(r"\d+$", pattern, line), ["12"]);
    // The same characters taken as typed are found only as written.
    assert_eq!(found("due|done", AS_TYPED, line), Vec::<&str>::new());
}

#[test]
fn a_pattern_keeps_to_whole_words_as_one_piece() {
    let both = with(&[MatchSwitch::Pattern, MatchSwitch::WholeWords]);
    assert_eq!(
        found("cat|dog", both, "cat dogs catalog dog"),
        ["cat", "dog"]
    );
}

#[test]
fn a_place_always_holds_text() {
    let pattern = with(&[MatchSwitch::Pattern]);
    assert_eq!(found("x*", pattern, "axxb"), ["xx"]);
    assert_eq!(query("^", pattern).found_in("line"), NOWHERE);
    assert!(!query("^", pattern).is_empty());
}

#[test]
fn text_that_is_no_pattern_is_refused_only_as_a_pattern() {
    let pattern = with(&[MatchSwitch::Pattern]);
    let both = with(&[MatchSwitch::Pattern, MatchSwitch::WholeWords]);
    for text in ["(", "[a", "a{2", r"\", "a)|(b", "(?P<n>"] {
        assert_eq!(
            TextQuery::new(text, pattern).map(|_| ()),
            Err(InvalidPattern),
            "{text}"
        );
        assert_eq!(
            TextQuery::new(text, both).map(|_| ()),
            Err(InvalidPattern),
            "{text}"
        );
        assert!(TextQuery::new(text, AS_TYPED).is_ok(), "{text}");
        assert!(
            TextQuery::new(text, with(&[MatchSwitch::WholeWords])).is_ok(),
            "{text}"
        );
    }
}

#[test]
fn a_pattern_too_large_to_build_is_refused() {
    let pattern = with(&[MatchSwitch::Pattern]);
    let huge = r"\w{1000}".repeat(1000);
    assert_eq!(
        TextQuery::new(&huge, pattern).map(|_| ()),
        Err(InvalidPattern)
    );
}

#[test]
fn text_put_in_a_place_is_taken_as_typed_unless_a_pattern_names_groups() {
    let line = "Roe, Richard and Doe, Jane";
    let typed = query("Richard", AS_TYPED);
    let place = typed.found_in(line).remove(0);
    assert_eq!(typed.replacement_at(line, &place, "$0 $1"), "$0 $1");

    let pattern = query(r"(\w+), (?P<first>\w+)", with(&[MatchSwitch::Pattern]));
    let places = pattern.found_in(line);
    assert_eq!(places.len(), 2);
    assert_eq!(
        pattern.replacement_at(line, &places[0], "${first} $1"),
        "Richard Roe"
    );
    assert_eq!(
        pattern.replacement_at(line, &places[1], "$2 ${1}!"),
        "Jane Doe!"
    );
    assert_eq!(
        pattern.replacement_at(line, &places[1], "[$0] $$5"),
        "[Doe, Jane] $5"
    );
    assert_eq!(pattern.replacement_at(line, &places[0], "plain"), "plain");
}

#[test]
fn a_place_the_query_did_not_find_gets_the_text_as_typed() {
    let line = "one two";
    let pattern = query(r"(\w+)", with(&[MatchSwitch::Pattern]));
    // No place of the pattern is these bytes.
    assert_eq!(pattern.replacement_at(line, &(1..2), "<$1>"), "<$1>");
    assert_eq!(
        TextQuery::default().replacement_at(line, &(0..3), "$1"),
        "$1"
    );
}

#[test]
fn a_documents_places_come_as_marks_in_the_notes_order() {
    let document = Document::new("one two\n\nTwo, two");
    let marks = query("two", AS_TYPED).marks_in(&document);
    let places: Vec<(usize, Range<usize>)> = marks
        .into_iter()
        .map(|mark| (mark.line, mark.bytes))
        .collect();
    assert_eq!(places, [(0, 4..7), (2, 0..3), (2, 5..8)]);
    assert_eq!(TextQuery::default().marks_in(&document).len(), 0);
}
