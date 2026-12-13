// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `file_moves.rs`. As its child module they reach its
//! private items.

use super::*;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

/// The moves of `notes` (paths before) when `from` goes to `to`, a note or
/// a folder with everything in it.
fn moves(notes: &[&str], from: &str, to: &str) -> FileMoves {
    let (from, to) = (path(from), path(to));
    FileMoves::new(notes.iter().map(|note| path(note)), |note| {
        note.rebased(&from, &to).unwrap_or_else(|| note.clone())
    })
}

/// `text`, the note at `note` before the move, as the move rewrites it,
/// and how many links it leaves pointing elsewhere.
fn rewritten(moves: &FileMoves, text: &str, note: &str) -> (String, usize) {
    let retargeted = moves.retarget(text, &path(note));
    (apply(text, &retargeted.edits), retargeted.left)
}

#[test]
fn links_to_a_renamed_note_name_its_new_path_and_keep_the_rest() {
    let moves = moves(&["Plan.md", "a.md"], "Plan.md", "Roadmap.md");
    let text = "[[Plan]], [[Plan#Steps|the steps]], ![[plan]] and [p](Plan.md#Steps)";
    assert_eq!(
        rewritten(&moves, text, "a.md"),
        (
            "[[Roadmap]], [[Roadmap#Steps|the steps]], ![[Roadmap]] and \
             [p](Roadmap.md#Steps)"
                .into(),
            0
        )
    );
    assert_eq!(moves.path_after(&path("Plan.md")), &path("Roadmap.md"));
    assert_eq!(moves.path_after(&path("a.md")), &path("a.md"));
}

#[test]
fn markdown_links_are_percent_encoded_and_keep_or_drop_md_as_written() {
    let moves = moves(&["Plan.md", "a.md"], "Plan.md", "My Plan.md");
    let text = "[with](Plan.md) and [without](Plan)";
    assert_eq!(
        rewritten(&moves, text, "a.md").0,
        "[with](My%20Plan.md) and [without](My%20Plan)"
    );
}

#[test]
fn links_that_still_point_right_or_pointed_nowhere_stay() {
    // The name alone still finds the note in its new folder.
    let moves = moves(&["Plan.md", "a.md"], "Plan.md", "projects/Plan.md");
    let text = "[[Plan]], [[Missing]] and [[#Top]]";
    assert_eq!(rewritten(&moves, text, "a.md"), (text.into(), 0));
}

#[test]
fn a_name_shared_with_another_note_is_written_with_enough_folders() {
    let notes = ["Plan.md", "projects/Plan.md", "a.md"];
    let moves = moves(&notes, "Plan.md", "zeta/Plan.md");
    assert_eq!(rewritten(&moves, "[[Plan]]", "a.md").0, "[[zeta/Plan]]");
}

#[test]
fn links_a_new_name_would_capture_keep_their_note() {
    let notes = ["projects/Plan.md", "Draft.md", "a.md"];
    let moves = moves(&notes, "Draft.md", "Plan.md");
    assert_eq!(
        rewritten(&moves, "[[Plan]] and [[Draft]]", "a.md").0,
        "[[projects/Plan]] and [[Plan]]"
    );
}

#[test]
fn a_moved_notes_own_links_follow_from_its_new_folder() {
    let notes = ["notes/a.md", "notes/b.md", "Plan.md"];
    let moves = moves(&notes, "notes", "archive/2024/notes");
    let text = "[up](../Plan.md) and [[b]]";
    let (text, left) = rewritten(&moves, text, "notes/a.md");
    assert_eq!(left, 0);
    let from = path("archive/2024/notes/a.md");
    let targets: Vec<_> = outline(&text)
        .links
        .iter()
        .map(|link| moves.after.resolve(&link.target, &from).cloned())
        .collect();
    assert_eq!(
        targets,
        [Some(path("Plan.md")), Some(path("archive/2024/notes/b.md"))]
    );
}

#[test]
fn links_that_cant_be_rewritten_in_place_are_counted() {
    let moves = moves(&["Plan.md", "a.md"], "Plan.md", "Plan [old].md");
    // A reference link's destination is elsewhere, and no wikilink can
    // hold `[`; a markdown link can.
    let text = "[r][ref], [[Plan]] and [m](Plan.md)\n\n[ref]: Plan.md\n";
    assert_eq!(
        rewritten(&moves, text, "a.md"),
        (
            "[r][ref], [[Plan]] and [m](Plan%20%5Bold%5D.md)\n\n[ref]: Plan.md\n".into(),
            2
        )
    );
}

#[test]
fn a_rewrite_that_reads_back_wrong_leaves_the_note_as_it_is() {
    // A wikilink's target loses its spaces at the ends, so a note whose
    // name starts with one can't be named by a wikilink.
    let moves = moves(&["Plan.md", "a.md"], "Plan.md", " Plan.md");
    let text = "[[Plan]] and [[Plan#Steps]]";
    assert_eq!(rewritten(&moves, text, "a.md"), (text.into(), 2));
}

#[test]
fn edits_are_made_in_order_around_the_text_between() {
    let edits = [
        TargetEdit {
            range: 2..4,
            text: "XY".into(),
        },
        TargetEdit {
            range: 6..6,
            text: "+".into(),
        },
    ];
    assert_eq!(apply("abcdefgh", &edits), "abXYef+gh");
    assert_eq!(apply("abc", &[]), "abc");
}
