// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `note_outline.rs`. As its child module they reach its
//! private items.

use super::*;
use pothi_editor::{Action, Motion, Position};

fn outline_of(document: &Document) -> NoteOutline {
    let mut outline = NoteOutline::default();
    outline.refresh(document);
    outline
}

/// Each entry of `document` as `depth:line:text`.
fn listed(outline: &NoteOutline, document: &Document) -> Vec<String> {
    outline
        .entries(document)
        .iter()
        .map(|entry| format!("{}:{}:{}", entry.depth, entry.line, entry.text))
        .collect()
}

#[test]
fn headings_are_listed_with_their_lines_and_depths() {
    let document = Document::new(
        "intro\n## Plan\ntext\n\n### Steps *now*\n- a\n\n#### Deep\n## Next\nUnder\n---\nend",
    );
    assert_eq!(
        listed(&outline_of(&document), &document),
        [
            "0:1:Plan",
            "1:4:Steps now",
            "2:7:Deep",
            "0:8:Next",
            "0:9:Under"
        ]
    );
}

#[test]
fn a_note_without_headings_has_an_empty_outline() {
    let document = Document::new("just text\n\nand more");
    let outline = outline_of(&document);
    assert_eq!(outline.entries(&document), []);
    assert_eq!(outline.section_of_caret(&document), None);
}

#[test]
fn headings_inside_lists_and_quotes_sit_on_their_own_lines() {
    let document = Document::new("# Top\n\n- # In a list\n\n> ## Quoted\n\n#\n");
    assert_eq!(
        listed(&outline_of(&document), &document),
        ["0:0:Top", "0:2:In a list", "1:4:Quoted", "0:6:"]
    );
}

#[test]
fn the_caret_is_under_the_last_heading_above_it() {
    let mut document = Document::new("intro\n# One\nalpha\n## Two\nbeta\n# Three");
    let outline = outline_of(&document);
    for (line, section) in [
        (0, None),
        (1, Some(0)),
        (2, Some(0)),
        (3, Some(1)),
        (4, Some(1)),
        (5, Some(2)),
    ] {
        document.perform(Action::MoveTo {
            position: Position::new(line, 0),
            select: false,
        });
        assert_eq!(outline.section_of_caret(&document), section, "line {line}");
    }
}

#[test]
fn the_outline_follows_edits_once_read_again() {
    let mut document = Document::new("# One\ntext");
    let mut outline = outline_of(&document);
    document.perform(Action::Move {
        motion: Motion::DocumentEnd,
        select: false,
    });
    assert_eq!(
        listed(&outline, &document),
        ["0:0:One"],
        "a caret move changes no heading"
    );
    document.perform(Action::Insert("\n## Two".into()));
    assert_eq!(
        outline.entries(&document),
        [],
        "headings of an earlier text are not shown for this one"
    );
    assert_eq!(outline.section_of_caret(&document), None);
    outline.refresh(&document);
    assert_eq!(listed(&outline, &document), ["0:0:One", "1:2:Two"]);
}

#[test]
fn another_documents_outline_is_never_shown_for_this_one() {
    let document = Document::new("# One");
    let other = Document::new("# One");
    let mut outline = outline_of(&document);
    assert_eq!(outline.entries(&other), []);
    outline.refresh(&other);
    assert_eq!(listed(&outline, &other), ["0:0:One"]);
    assert_eq!(outline.entries(&document), []);
}

#[test]
fn an_outline_already_read_is_not_read_again() {
    let document = Document::new("# One");
    let mut outline = outline_of(&document);
    // Entries changed behind its back stay: nothing was read again.
    outline.entries.clear();
    outline.refresh(&document);
    assert_eq!(outline.entries(&document), []);
}
