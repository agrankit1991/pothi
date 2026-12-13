// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `navigation_history.rs`. As its child module they reach
//! its private items.

use super::*;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

fn listed(list: &[VaultPath]) -> Vec<&str> {
    list.iter().map(VaultPath::as_str).collect()
}

/// A history after showing `notes` one after another, with the last open.
fn visited(notes: &[&str]) -> NavigationHistory {
    let mut history = NavigationHistory::default();
    let mut open: Option<VaultPath> = None;
    for note in notes {
        let note = path(note);
        history.shown(open.as_ref(), &note);
        open = Some(note);
    }
    history
}

/// Steps in `direction` from `open` and shows where it leads.
fn go(history: &mut NavigationHistory, direction: Direction, open: &str) -> Option<String> {
    let to = history.step(direction, Some(&path(open)))?;
    history.shown(Some(&path(open)), &to);
    Some(to.as_str().to_owned())
}

#[test]
fn going_back_and_forward_retraces_the_notes_shown() {
    let mut history = visited(&["a.md", "b.md", "c.md"]);
    assert!(history.can_go(Direction::Back));
    assert!(!history.can_go(Direction::Forward));
    assert_eq!(
        go(&mut history, Direction::Back, "c.md").as_deref(),
        Some("b.md")
    );
    assert_eq!(
        go(&mut history, Direction::Back, "b.md").as_deref(),
        Some("a.md")
    );
    assert_eq!(go(&mut history, Direction::Back, "a.md"), None);
    assert_eq!(
        go(&mut history, Direction::Forward, "a.md").as_deref(),
        Some("b.md")
    );
    assert_eq!(listed(&history.back), ["a.md"]);
    assert_eq!(listed(&history.forward), ["c.md"]);
}

#[test]
fn a_new_visit_after_going_back_clears_the_way_forward() {
    let mut history = visited(&["a.md", "b.md", "c.md"]);
    go(&mut history, Direction::Back, "c.md");
    history.shown(Some(&path("b.md")), &path("d.md"));
    assert!(!history.can_go(Direction::Forward));
    assert_eq!(listed(&history.back), ["a.md", "b.md"]);
}

#[test]
fn a_step_counts_only_once_its_note_shows() {
    let mut history = visited(&["a.md", "b.md"]);
    // The step is cancelled at the unsaved-changes question, and the user
    // opens another note instead: that is a new visit.
    assert_eq!(
        history.step(Direction::Back, Some(&path("b.md"))),
        Some(path("a.md"))
    );
    history.shown(Some(&path("b.md")), &path("c.md"));
    assert_eq!(listed(&history.back), ["a.md", "b.md"]);
    assert!(!history.can_go(Direction::Forward));
    // The same note shown again, as a reload, changes nothing.
    history.shown(Some(&path("c.md")), &path("c.md"));
    assert_eq!(listed(&history.back), ["a.md", "b.md"]);
}

#[test]
fn notes_shown_with_none_open_go_on_no_list() {
    let mut history = visited(&["a.md"]);
    assert!(!history.can_go(Direction::Back));
    history.shown(None, &path("b.md"));
    assert!(!history.can_go(Direction::Back));
    let mut history = visited(&["a.md", "b.md"]);
    let to = history.step(Direction::Back, None).unwrap();
    history.shown(None, &to);
    assert!(!history.can_go(Direction::Back));
    assert!(!history.can_go(Direction::Forward));
}

#[test]
fn renames_move_entries_and_trashed_notes_leave() {
    let mut history = visited(&["a.md", "b.md", "a.md", "c.md"]);
    history.follow(&FileChange::Trash(path("b.md")));
    // With b gone, the two visits to a meet and become one.
    assert_eq!(listed(&history.back), ["a.md"]);
    history.follow(&FileChange::Rename {
        from: path("a.md"),
        to: path("d/a.md"),
    });
    assert_eq!(listed(&history.back), ["d/a.md"]);
    // A step under way follows its note too.
    assert_eq!(
        history.step(Direction::Back, Some(&path("c.md"))),
        Some(path("d/a.md"))
    );
    history.follow(&FileChange::Rename {
        from: path("d/a.md"),
        to: path("e.md"),
    });
    history.shown(Some(&path("c.md")), &path("e.md"));
    assert_eq!(listed(&history.forward), ["c.md"]);
    history.step(Direction::Forward, Some(&path("e.md")));
    history.follow(&FileChange::Trash(path("c.md")));
    assert_eq!(history.step, None);
}

#[test]
fn notes_gone_from_the_vault_are_dropped_and_the_open_note_passed_over() {
    let mut history = visited(&["a.md", "b.md", "a.md", "c.md", "d.md"]);
    history.retain(|note| note.as_str() != "b.md");
    assert_eq!(listed(&history.back), ["a.md", "c.md"]);
    history.back.push(path("d.md"));
    assert_eq!(
        history.step(Direction::Back, Some(&path("d.md"))),
        Some(path("c.md"))
    );
}

#[test]
fn each_list_keeps_its_nearest_notes() {
    let mut history = NavigationHistory::default();
    let mut open = path("0.md");
    for number in 1..=LIMIT + 5 {
        let note = path(&format!("{number}.md"));
        history.shown(Some(&open), &note);
        open = note;
    }
    assert_eq!(history.back.len(), LIMIT);
    assert_eq!(history.back[0].as_str(), "5.md");
}
