// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `note_tabs.rs`. As its child module they reach its
//! private items.

use super::*;
use pothi_vault::Vault;
use std::fs;
use tempfile::TempDir;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

/// The fingerprint of a note holding `text`, as a vault reads it.
fn fingerprint(text: &str) -> Fingerprint {
    let folder = TempDir::new().unwrap();
    fs::write(folder.path().join("note.md"), text).unwrap();
    let vault = Vault::open(folder.path()).unwrap();
    vault.read(&path("note.md")).unwrap().fingerprint
}

/// Tabs for `notes`, in that order.
fn tabs_of(notes: &[&str]) -> NoteTabs {
    let mut tabs = NoteTabs::default();
    for note in notes {
        tabs.opened(&path(note));
    }
    tabs
}

fn names(tabs: &NoteTabs) -> Vec<&str> {
    tabs.notes().iter().map(VaultPath::as_str).collect()
}

#[test]
fn a_note_gets_one_tab_after_the_others() {
    let mut tabs = tabs_of(&["a.md", "b.md"]);
    tabs.opened(&path("a.md"));
    tabs.opened(&path("c.md"));
    assert_eq!(names(&tabs), ["a.md", "b.md", "c.md"]);
}

#[test]
fn a_document_is_kept_for_a_tab_and_taken_once() {
    let mut tabs = tabs_of(&["a.md", "b.md"]);
    tabs.keep(&path("a.md"), Document::new("one"), fingerprint("one"));
    // A second leave replaces what was kept.
    tabs.keep(&path("a.md"), Document::new("two"), fingerprint("two"));
    // A note without a tab keeps nothing.
    tabs.keep(&path("c.md"), Document::new("three"), fingerprint("three"));
    assert!(tabs.take(&path("c.md")).is_none());
    assert!(tabs.take(&path("b.md")).is_none());
    // What is kept can be looked at without taking it.
    assert_eq!(
        tabs.kept(&path("a.md")).map(Document::text),
        Some("two".to_owned())
    );
    assert!(tabs.kept(&path("b.md")).is_none());
    let (document, kept_at) = tabs.take(&path("a.md")).expect("a document is kept");
    assert_eq!(document.text(), "two");
    assert_eq!(kept_at, fingerprint("two"));
    assert!(tabs.take(&path("a.md")).is_none());
}

#[test]
fn the_document_left_longest_ago_is_dropped_past_the_limit() {
    let notes: Vec<String> = (0..=KEPT_DOCUMENTS)
        .map(|number| format!("n{number:02}.md"))
        .collect();
    let mut tabs = NoteTabs::default();
    for note in &notes {
        tabs.opened(&path(note));
        tabs.keep(&path(note), Document::new(note), fingerprint(note));
    }
    assert!(tabs.take(&path("n00.md")).is_none());
    assert!(tabs.take(&path("n01.md")).is_some());
    // Its tab stays in the strip.
    assert_eq!(tabs.notes().len(), KEPT_DOCUMENTS + 1);
}

#[test]
fn closing_a_tab_drops_its_document_and_names_its_heir() {
    let mut tabs = tabs_of(&["a.md", "b.md", "c.md"]);
    tabs.keep(&path("b.md"), Document::new("b"), fingerprint("b"));
    assert_eq!(tabs.heir_of(&path("a.md")), Some(&path("b.md")));
    assert_eq!(tabs.heir_of(&path("b.md")), Some(&path("c.md")));
    assert_eq!(tabs.heir_of(&path("c.md")), Some(&path("b.md")));
    assert_eq!(tabs.heir_of(&path("nowhere.md")), None);
    tabs.close(&path("b.md"));
    assert_eq!(names(&tabs), ["a.md", "c.md"]);
    assert!(tabs.take(&path("b.md")).is_none());
    tabs.close(&path("c.md"));
    assert_eq!(tabs.heir_of(&path("a.md")), None);
}

#[test]
fn steps_along_the_strip_go_round_at_its_ends() {
    let tabs = tabs_of(&["a.md", "b.md", "c.md"]);
    assert_eq!(tabs.beside(&path("a.md"), true), Some(&path("b.md")));
    assert_eq!(tabs.beside(&path("c.md"), true), Some(&path("a.md")));
    assert_eq!(tabs.beside(&path("a.md"), false), Some(&path("c.md")));
    assert_eq!(tabs.beside(&path("b.md"), false), Some(&path("a.md")));
    assert_eq!(tabs.beside(&path("nowhere.md"), true), None);
    assert_eq!(tabs_of(&["a.md"]).beside(&path("a.md"), true), None);
    assert_eq!(NoteTabs::default().beside(&path("a.md"), false), None);
}

#[test]
fn tabs_follow_renames_and_leave_with_the_trash() {
    let mut tabs = tabs_of(&["a.md", "old/b.md", "c.md"]);
    tabs.keep(&path("old/b.md"), Document::new("b"), fingerprint("b"));
    tabs.keep(&path("c.md"), Document::new("c"), fingerprint("c"));
    tabs.follow(&FileChange::Rename {
        from: path("old"),
        to: path("new"),
    });
    assert_eq!(names(&tabs), ["a.md", "new/b.md", "c.md"]);
    tabs.follow(&FileChange::Trash(path("c.md")));
    assert_eq!(names(&tabs), ["a.md", "new/b.md"]);
    assert!(tabs.take(&path("c.md")).is_none());
    assert!(tabs.take(&path("old/b.md")).is_none());
    assert_eq!(
        tabs.take(&path("new/b.md"))
            .map(|(document, _)| document.text()),
        Some("b".to_owned())
    );
}

#[test]
fn missing_notes_lose_their_tabs() {
    let mut tabs = tabs_of(&["a.md", "b.md"]);
    tabs.keep(&path("a.md"), Document::new("a"), fingerprint("a"));
    tabs.keep(&path("b.md"), Document::new("b"), fingerprint("b"));
    tabs.forget_missing(|note| note.as_str() != "a.md");
    assert_eq!(names(&tabs), ["b.md"]);
    assert!(tabs.take(&path("a.md")).is_none());
    assert!(tabs.take(&path("b.md")).is_some());
}
