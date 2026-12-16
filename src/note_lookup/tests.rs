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
            modified: None,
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
    lookup(
        query,
        Scope { tree, recent, open },
        &Index::default(),
        limit,
    )
    .into_iter()
    .map(|found| found.note.as_str().to_owned())
    .collect()
}

/// The notes `query` finds among `notes`, each a path and its text, with
/// the alias each was found by.
fn found_by_name(query: &str, notes: &[(&str, &str)]) -> Vec<(String, Option<String>)> {
    let paths: Vec<&str> = notes.iter().map(|&(note, _)| note).collect();
    let tree = tree(&paths);
    let names = Index::new(notes.iter().map(|&(note, text)| (path(note), text)));
    let recent = RecentNotes::default();
    let scope = Scope {
        tree: &tree,
        recent: &recent,
        open: None,
    };
    lookup(query, scope, &names, 8)
        .into_iter()
        .map(|found| {
            (
                found.note.as_str().to_owned(),
                found.alias.map(str::to_owned),
            )
        })
        .collect()
}

#[test]
fn a_note_is_found_by_an_alias_when_that_matches_better_than_its_path() {
    let notes = [
        ("plan.md", "---\naliases: [Road map, Roadster]\n---\n"),
        ("roads.md", "about roads"),
        ("other.md", "---\naliases: [Plan B]\n---\n"),
    ];
    let named = |note: &str, alias: Option<&str>| (note.to_owned(), alias.map(str::to_owned));
    // Only an alias matches: the note is found by it, the first written
    // of two that match alike.
    assert_eq!(
        found_by_name("road map", &notes),
        [named("plan.md", Some("Road map"))]
    );
    assert_eq!(
        found_by_name("roadster", &notes),
        [named("plan.md", Some("Roadster"))]
    );
    // The path matches at least as well: the note is found as itself.
    assert_eq!(found_by_name("plan", &notes)[0], named("plan.md", None));
    assert!(found_by_name("plan", &notes).contains(&named("other.md", Some("Plan B"))));
    assert_eq!(found_by_name("other", &notes), [named("other.md", None)]);
    assert_eq!(found_by_name("nowhere", &notes).len(), 0);
    // With nothing typed every note is listed as itself.
    assert!(
        found_by_name("", &notes)
            .iter()
            .all(|(_, alias)| alias.is_none())
    );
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
