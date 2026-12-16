// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;

const NOTE: &str = "A claim[^1] and another[^Long Name], again[^1].\n\n[^1]: The source.\n    More of it.\n\n[^long name]: Second.\n\n[^unused]: Never referred to.\n";

fn mark(label: &str, start: usize) -> FootnoteMark {
    FootnoteMark {
        label: label.to_owned(),
        range: start..start + label.len() + 3,
    }
}

#[test]
fn references_and_definitions_are_found_where_they_are_written() {
    let found = footnotes(NOTE);
    assert_eq!(
        found.references,
        [mark("1", 7), mark("Long Name", 23), mark("1", 42)]
    );
    let long_name = NOTE.find("[^long name]").unwrap();
    let unused = NOTE.find("[^unused]").unwrap();
    assert_eq!(
        found.definitions,
        [
            mark("1", 49),
            mark("long name", long_name),
            mark("unused", unused)
        ]
    );
    for mark in found.references.iter().chain(&found.definitions) {
        assert_eq!(NOTE[mark.range.clone()], format!("[^{}]", mark.label));
    }
}

#[test]
fn a_label_no_definition_answers_is_text() {
    assert_eq!(footnotes("Nothing[^1] here."), Footnotes::default());
    assert_eq!(footnotes("No footnotes at all."), Footnotes::default());
}

#[test]
fn each_end_of_a_footnote_leads_to_the_other() {
    let found = footnotes(NOTE);
    // Anywhere in a reference, to its definition.
    for at in [7, 8, 10] {
        assert_eq!(found.other_end(at), Some(49), "from {at}");
    }
    assert_eq!(found.other_end(42), Some(49));
    // A label is the same whatever its letters' case.
    let long_name = NOTE.find("[^long name]").unwrap();
    assert_eq!(found.other_end(23), Some(long_name));
    // A definition leads to the first reference to it.
    assert_eq!(found.other_end(50), Some(7));
    assert_eq!(found.other_end(long_name), Some(23));
    // Its text is not its mark, and nothing refers to the last one.
    assert_eq!(found.other_end(55), None);
    let unused = NOTE.find("[^unused]").unwrap();
    assert_eq!(found.other_end(unused + 1), None);
    assert_eq!(found.other_end(0), None);
    assert_eq!(found.other_end(11), None);
}

#[test]
fn a_definitions_mark_ends_at_its_bracket() {
    assert_eq!(footnote_definition_mark("[^ab]: x\n", &(0..9)), 0..5);
    // A range that is no definition is taken whole.
    assert_eq!(footnote_definition_mark("plain", &(0..5)), 0..5);
}
