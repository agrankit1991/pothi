// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `folds.rs`. As its child module they reach its private
//! items.

use super::*;

/// Headings from one character per line: a digit is a heading of that
/// level on its own line, `=` the second line of the heading above, and
/// anything else text.
fn headings(lines: &str) -> Vec<Option<Heading>> {
    let levels: Vec<char> = lines.chars().collect();
    levels
        .iter()
        .enumerate()
        .map(|(line, level)| {
            let level = u8::try_from(level.to_digit(10)?).ok()?;
            let underlined = levels.get(line + 1) == Some(&'=');
            Some(Heading {
                level,
                last_line: line + usize::from(underlined),
            })
        })
        .collect()
}

/// Folds over `lines` with the headings on `folded` folded.
fn folds(lines: &str, folded: &[usize]) -> Folds {
    let mut folds = Folds::default();
    folds.set(folded, &headings(lines));
    folds
}

/// The lines of `lines` that are hidden, as a string of `x` (hidden) and
/// `.` (shown).
fn hidden(folds: &Folds, line_count: usize) -> String {
    (0..line_count)
        .map(|line| {
            if folds.hidden_run(line).is_some() {
                'x'
            } else {
                '.'
            }
        })
        .collect()
}

#[test]
fn a_section_runs_to_the_next_heading_of_its_level_or_higher() {
    let note = headings("1..2.3.2.1.");
    assert_eq!(section(&note, 0), Some(1..9));
    assert_eq!(section(&note, 3), Some(4..7));
    assert_eq!(section(&note, 5), Some(6..7));
    assert_eq!(section(&note, 7), Some(8..9));
    assert_eq!(section(&note, 9), Some(10..11), "to the end of the note");
    assert_eq!(section(&note, 1), None, "a line of text starts no section");
    assert_eq!(section(&note, 99), None);
}

#[test]
fn a_heading_with_nothing_under_it_has_no_section() {
    let note = headings("12.1");
    assert_eq!(section(&note, 0), Some(1..3));
    assert_eq!(section(&note, 1), Some(2..3));
    assert_eq!(
        section(&headings("22"), 0),
        None,
        "the next heading follows at once"
    );
    assert_eq!(section(&note, 3), None, "the note ends with it");
}

#[test]
fn an_underlined_headings_section_starts_after_its_underline() {
    let note = headings("1=.2=");
    assert_eq!(section(&note, 0), Some(2..5));
    assert_eq!(section(&note, 3), None);
    assert_eq!(section(&note, 1), None, "the underline starts no heading");
}

#[test]
fn folding_hides_the_section_and_toggling_again_shows_it() {
    let note = headings("1..2..1.");
    let mut folds = Folds::default();
    assert!(folds.is_empty());
    folds.toggle(3, &note);
    assert_eq!(hidden(&folds, 8), "....xx..");
    assert!(folds.is_folded(3));
    assert!(!folds.is_folded(0));
    assert_eq!(folds.folded(), [3]);
    assert_eq!(folds.hidden_run(4), Some(4..6));
    assert_eq!(folds.hidden_run(3), None);
    assert_eq!(folds.hidden_run(6), None);
    folds.toggle(3, &note);
    assert_eq!(hidden(&folds, 8), "........");
    assert!(folds.is_empty());
}

#[test]
fn only_a_heading_with_lines_under_it_folds() {
    let note = headings("1.21");
    let mut folds = Folds::default();
    folds.toggle(1, &note);
    folds.toggle(2, &note);
    folds.toggle(3, &note);
    folds.toggle(7, &note);
    assert!(folds.is_empty());
}

#[test]
fn a_fold_inside_a_folded_section_is_kept_for_when_the_outer_one_opens() {
    let note = headings("1.2..2.1.");
    let mut folds = folds("1.2..2.1.", &[2, 0]);
    assert_eq!(folds.folded(), [0, 2]);
    assert_eq!(hidden(&folds, 9), ".xxxxxx..");
    assert_eq!(folds.hidden_run(3), Some(1..7), "one run, the outer fold's");
    folds.toggle(0, &note);
    assert_eq!(hidden(&folds, 9), "...xx....");
    // Several folds side by side each hide their own run.
    folds.set(&[5, 2, 7, 2], &note);
    assert_eq!(folds.folded(), [2, 5, 7]);
    assert_eq!(hidden(&folds, 9), "...xx.x.x");
}

#[test]
fn revealing_a_line_unfolds_every_heading_hiding_it() {
    let note = headings("1.2.3..1.");
    let mut folds = folds("1.2.3..1.", &[0, 2, 4, 7]);
    folds.reveal(5, &note);
    assert_eq!(folds.folded(), [7], "the three around line 5 opened");
    assert_eq!(hidden(&folds, 9), "........x");
    folds.reveal(5, &note);
    folds.reveal(7, &note);
    assert_eq!(folds.folded(), [7], "a shown line reveals nothing");
    // Only the folds hiding the line open: one beside it stays.
    let mut folds = Folds::default();
    folds.set(&[0, 2], &headings("1.2.2."));
    folds.reveal(1, &headings("1.2.2."));
    assert_eq!(folds.folded(), [2]);
}

#[test]
fn folds_follow_their_headings_through_removals() {
    // Lines 1 to 2 go, wholly: everything below moves up two.
    let mut folds = folds("1..2.2.", &[0, 3, 5]);
    folds.removed(0, 2, 0);
    assert_eq!(folds.folded(), [0, 1, 3]);
    // A removal inside one line moves nothing.
    folds.removed(1, 1, 0);
    assert_eq!(folds.folded(), [0, 1, 3]);
}

#[test]
fn a_removal_takes_the_folds_of_the_lines_it_swallows() {
    // From inside line 1 to inside line 5: the headings on 3 and 5 are gone.
    let mut swallowed = folds("1..2.2.2.", &[0, 3, 5, 7]);
    swallowed.removed(1, 5, 2);
    assert_eq!(swallowed.folded(), [0, 3]);
    // Up to the very start of line 5: that heading's line moves up whole.
    let mut kept = folds("1..2.2.2.", &[0, 3, 5, 7]);
    kept.removed(1, 5, 0);
    assert_eq!(kept.folded(), [0, 1, 3]);
    // A heading's line moved up onto a folded line counts once.
    let mut joined = folds("2.2.", &[0, 2]);
    joined.removed(0, 2, 0);
    assert_eq!(joined.folded(), [0]);
}

#[test]
fn folds_follow_their_headings_through_insertions() {
    let mut folds = folds("1.2.2.", &[0, 2, 4]);
    folds.inserted(2, false, 3);
    assert_eq!(
        folds.folded(),
        [0, 2, 7],
        "text put inside line 2 leaves it in place"
    );
    folds.inserted(2, true, 1);
    assert_eq!(
        folds.folded(),
        [0, 3, 8],
        "text put before line 2 moves it down"
    );
    folds.inserted(5, true, 0);
    assert_eq!(folds.folded(), [0, 3, 8], "no line break moves nothing");
}

#[test]
fn settling_lets_go_of_folds_whose_heading_is_gone() {
    let mut folds = folds("1.2.2.", &[0, 2, 4]);
    folds.settle(&headings("1...2."));
    assert_eq!(folds.folded(), [0, 4]);
    assert_eq!(hidden(&folds, 6), ".xxxxx");
    folds.settle(&headings("......"));
    assert!(folds.is_empty());
    assert_eq!(hidden(&folds, 6), "......");
    folds.settle(&[]);
    assert!(folds.is_empty());
}
