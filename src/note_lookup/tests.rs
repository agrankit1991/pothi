// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `note_lookup.rs`. As its child module they reach its
//! private items. The quick switcher's tests cover the ranking in more
//! cases through its choices.

use super::*;
use pothi_vault::Entry;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

/// A tree of the given notes (folders are left out: the lookup skips them).
fn tree(notes: &[&str]) -> Tree {
    let mut entries: Vec<Entry> = notes
        .iter()
        .map(|note| Entry {
            path: path(note),
            kind: EntryKind::Note,
        })
        .collect();
    entries.sort_by(|one, other| one.path.cmp(&other.path));
    Tree::from_entries(entries)
}

fn found(
    query: &str,
    tree: &Tree,
    recent: &RecentNotes,
    open: Option<&VaultPath>,
    limit: usize,
) -> Vec<String> {
    lookup(query, Scope { tree, recent, open }, limit)
        .into_iter()
        .map(|note| note.as_str().to_owned())
        .collect()
}

#[test]
fn nothing_typed_lists_recent_notes_then_the_rest_without_the_open_one() {
    let tree = tree(&["a.md", "b.md", "c.md", "d.md"]);
    let mut recent = RecentNotes::default();
    recent.opened(&path("c.md"));
    recent.opened(&path("gone.md"));
    let open = path("b.md");
    assert_eq!(
        found("  ", &tree, &recent, Some(&open), 10),
        ["c.md", "a.md", "d.md"]
    );
    assert_eq!(found("", &tree, &recent, Some(&open), 2), ["c.md", "a.md"]);
}

#[test]
fn typed_letters_rank_by_score_then_shorter_path_and_stop_at_the_limit() {
    let tree = tree(&["projects/plan.md", "plan.md", "planets.md", "other.md"]);
    let recent = RecentNotes::default();
    assert_eq!(
        found("plan", &tree, &recent, None, 10),
        ["plan.md", "planets.md", "projects/plan.md"]
    );
    assert_eq!(found("plan", &tree, &recent, None, 1), ["plan.md"]);
    assert_eq!(found("zzz", &tree, &recent, None, 10), Vec::<String>::new());
}
