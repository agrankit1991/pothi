// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `note_spot.rs`. As its child module they reach its
//! private items.

use super::*;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

/// `document` after the actions that take an editor to `spot`.
fn taken_to(spot: &NoteSpot, text: &str) -> Option<Document> {
    let mut document = Document::new(text);
    let shown = spot.shown_in(&document)?;
    for action in shown.actions {
        document.perform(action);
    }
    Some(document)
}

fn heading(name: &str) -> NoteSpot {
    NoteSpot::Heading(name.to_owned())
}

#[test]
fn a_link_names_the_last_heading_after_its_hashes() {
    assert_eq!(NoteSpot::of_link("Plans"), Some(heading("Plans")));
    assert_eq!(NoteSpot::of_link(" Next week "), Some(heading("Next week")));
    assert_eq!(
        NoteSpot::of_link("Chapter#Section"),
        Some(heading("Section"))
    );
    assert_eq!(NoteSpot::of_link(""), None);
    assert_eq!(NoteSpot::of_link("  "), None);
    assert_eq!(NoteSpot::of_link("Chapter#"), None);
    // A reference to a block names no heading.
    assert_eq!(NoteSpot::of_link("^a1b2"), None);
}

#[test]
fn a_run_is_selected_with_the_caret_at_its_end() {
    let run = NoteSpot::Run {
        line: 1,
        bytes: 2..7,
    };
    let document = taken_to(&run, "gamma\n  alpha and alpha").unwrap();
    assert_eq!(document.selected_text().as_deref(), Some("alpha"));
    assert_eq!(document.head(), Position::new(1, 7));
}

#[test]
fn a_heading_is_found_by_its_name_whatever_its_level_case_and_blanks() {
    let text = "intro\n\n# Plans\n\ntext\n\n### Next   Week\n\nmore\n\nÜber uns\n---\n";
    let at = |name: &str| taken_to(&heading(name), text).map(|document| document.head());
    assert_eq!(at("Plans"), Some(Position::new(2, 0)));
    assert_eq!(at("plans"), Some(Position::new(2, 0)));
    assert_eq!(at("next week"), Some(Position::new(6, 0)));
    assert_eq!(at("NEXT  WEEK"), Some(Position::new(6, 0)));
    assert_eq!(at("über UNS"), Some(Position::new(10, 0)));
    assert_eq!(at("Plan"), None);
    assert_eq!(at("intro"), None);
    assert!(taken_to(&heading("Plans"), "no headings here").is_none());
}

#[test]
fn of_headings_with_one_name_the_first_is_taken() {
    let document = taken_to(&heading("Notes"), "# Notes\n\na\n\n## notes\n").unwrap();
    assert_eq!(document.head(), Position::new(0, 0));
    assert_eq!(document.selection(), None);
}

#[test]
fn a_heading_folded_away_shows_when_the_editor_is_taken_to_it() {
    let mut document = Document::new("# One\n\n## Two\n\ntext\n");
    document.perform(Action::ToggleFold { line: 0 });
    let shown = heading("two").shown_in(&document).unwrap();
    for action in shown.actions {
        document.perform(action);
    }
    assert_eq!(document.head(), Position::new(2, 0));
}

#[test]
fn each_time_a_spot_is_shown_the_editor_gets_a_request_of_its_own() {
    let document = Document::new("# A\n");
    let first = heading("a").shown_in(&document).unwrap();
    let second = heading("a").shown_in(&document).unwrap();
    assert_eq!(first.actions, second.actions);
    assert_ne!(first.reveal, second.reveal);
}

#[test]
fn a_spot_waits_for_its_note_and_is_given_up_when_another_shows() {
    let place = SpotInNote {
        note: path("a.md"),
        spot: heading("A"),
    };
    let (left, notes, other) = (Document::new(""), Document::new(""), Document::new(""));
    let awaited = AwaitedSpot::new(place.clone(), left.id());
    assert_eq!(awaited.place, place);
    let (here, elsewhere) = (path("a.md"), path("b.md"));
    // The editor still shows what it showed, on its way elsewhere.
    assert_eq!(awaited.wait(Some(&elsewhere), left.id(), true), Wait::Going);
    assert_eq!(awaited.wait(None, left.id(), true), Wait::Going);
    // The note could not be read, or the request was taken back.
    assert_eq!(awaited.wait(Some(&elsewhere), left.id(), false), Wait::Lost);
    assert_eq!(awaited.wait(Some(&here), notes.id(), false), Wait::Arrived);
    assert_eq!(awaited.wait(Some(&here), notes.id(), true), Wait::Arrived);
    assert_eq!(
        awaited.wait(Some(&elsewhere), other.id(), false),
        Wait::Lost
    );
    assert_eq!(awaited.wait(None, other.id(), false), Wait::Lost);
}
