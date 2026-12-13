// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `link_suggestions.rs`. As its child module they reach its
//! private items.

use super::*;
use crate::recent_notes::RecentNotes;
use pothi_vault::{Entry, EntryKind, Tree};

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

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

/// A document holding `text`, with the caret where `@` is written.
fn at_caret(text: &str) -> Document {
    let (line, before) = text
        .split('\n')
        .enumerate()
        .find_map(|(line, part)| part.find('@').map(|byte| (line, byte)))
        .expect("the text marks the caret");
    let mut document = Document::new(&text.replacen('@', "", 1));
    document.perform(Action::MoveTo {
        position: Position::new(line, before),
        select: false,
    });
    document
}

fn name(text: &str) -> Option<String> {
    typed_link(&at_caret(text)).map(|link| link.name.to_owned())
}

/// The text `completion` leaves when `target` is picked, the caret marked
/// with `@`.
fn completed(text: &str, target: &str) -> Option<String> {
    let mut document = at_caret(text);
    for action in completion(&document, target)? {
        document.perform(action);
    }
    let head = document.head();
    let mut lines: Vec<String> = (0..document.line_count())
        .map(|line| document.line(line).to_owned())
        .collect();
    lines[head.line].insert(head.byte, '@');
    Some(lines.join("\n"))
}

#[test]
fn a_link_is_typed_from_its_open_brackets_to_the_caret() {
    assert_eq!(name("see [[@").as_deref(), Some(""));
    assert_eq!(name("see [[Pla@").as_deref(), Some("Pla"));
    assert_eq!(name("[[a]] then [[Ro@adm").as_deref(), Some("Ro"));
    assert_eq!(name("first\n[[next/Pl@").as_deref(), Some("next/Pl"));
    assert_eq!(name("![[embed@").as_deref(), Some("embed"));
}

#[test]
fn no_link_is_typed_once_closed_labelled_or_away() {
    assert_eq!(name("plain text@"), None);
    assert_eq!(name("[[Plan]] after@"), None);
    assert_eq!(name("[[Plan|label@"), None);
    assert_eq!(name("[[Plan#Head@"), None);
    assert_eq!(name("[single [@"), None);
    assert_eq!(name("[[Pla\nnext@"), None);
    let mut selected = at_caret("[[Pla@");
    selected.perform(Action::MoveTo {
        position: Position::new(0, 2),
        select: true,
    });
    assert_eq!(typed_link(&selected), None);
}

#[test]
fn a_pick_closes_the_link_and_puts_the_caret_after_it() {
    assert_eq!(
        completed("see [[Pla@", "Plan").as_deref(),
        Some("see [[Plan]]@")
    );
    assert_eq!(
        completed("see [[@", "a/Plan").as_deref(),
        Some("see [[a/Plan]]@")
    );
    // Text after the caret that is not part of a link stays.
    assert_eq!(
        completed("[[Pla@ more words", "Plan").as_deref(),
        Some("[[Plan]]@ more words")
    );
    assert_eq!(completed("no link@", "Plan"), None);
}

#[test]
fn a_pick_inside_an_existing_link_replaces_its_name_and_keeps_its_label() {
    assert_eq!(
        completed("[[Pl@an]] x", "Roadmap").as_deref(),
        Some("[[Roadmap]]@ x")
    );
    assert_eq!(completed("[[Pl@]]", "Plan").as_deref(), Some("[[Plan]]@"));
    assert_eq!(
        completed("[[Pl@an|the plan]]", "Plan").as_deref(),
        Some("[[Plan@|the plan]]")
    );
    assert_eq!(
        completed("[[Pl@an#Goals]]", "Plan").as_deref(),
        Some("[[Plan@#Goals]]")
    );
}

#[test]
fn a_pick_is_one_undo_step() {
    let mut document = at_caret("see [[Pla@");
    for action in completion(&document, "Plan").unwrap() {
        document.perform(action);
    }
    document.perform(Action::Undo);
    assert_eq!(document.line(0), "see [[Pla");
}

fn scope<'a>(tree: &'a Tree, recent: &'a RecentNotes) -> Scope<'a> {
    Scope {
        tree,
        recent,
        open: None,
    }
}

fn labels(suggestions: &LinkSuggestions, document: &Document) -> Vec<String> {
    suggestions
        .items(document)
        .iter()
        .map(|item| match &item.detail {
            Some(folder) => format!("{} ({folder})", item.label),
            None => item.label.clone(),
        })
        .collect()
}

/// Types `text` into `document` one character at a time, updating
/// `suggestions` after each as the app does.
fn type_in(
    document: &mut Document,
    suggestions: &mut LinkSuggestions,
    text: &str,
    scope: Scope<'_>,
) {
    for character in text.chars() {
        document.perform(Action::Insert(character.to_string()));
        suggestions.update(document, true, scope);
    }
}

#[test]
fn typing_a_link_offers_matching_notes_with_their_folders() {
    let tree = tree(&["Plan.md", "projects/Pothi/Roadmap.md", "Ideas.md"]);
    let recent = RecentNotes::default();
    let mut document = Document::new("");
    let mut suggestions = LinkSuggestions::default();
    type_in(
        &mut document,
        &mut suggestions,
        "see [",
        scope(&tree, &recent),
    );
    assert_eq!(labels(&suggestions, &document), Vec::<String>::new());
    type_in(&mut document, &mut suggestions, "[", scope(&tree, &recent));
    assert_eq!(
        labels(&suggestions, &document),
        ["Ideas", "Plan", "Roadmap (projects/Pothi)"]
    );
    type_in(
        &mut document,
        &mut suggestions,
        "road",
        scope(&tree, &recent),
    );
    assert_eq!(
        labels(&suggestions, &document),
        ["Roadmap (projects/Pothi)"]
    );
    assert_eq!(
        suggestions.note(0),
        Some(&path("projects/Pothi/Roadmap.md"))
    );
    type_in(
        &mut document,
        &mut suggestions,
        "zzz",
        scope(&tree, &recent),
    );
    assert_eq!(labels(&suggestions, &document), Vec::<String>::new());
}

#[test]
fn a_caret_moved_into_a_link_shows_nothing_until_typing() {
    let tree = tree(&["Plan.md"]);
    let recent = RecentNotes::default();
    let mut document = at_caret("[[Pl@an]]");
    let mut suggestions = LinkSuggestions::default();
    suggestions.update(&document, false, scope(&tree, &recent));
    assert_eq!(labels(&suggestions, &document), Vec::<String>::new());
    type_in(&mut document, &mut suggestions, "a", scope(&tree, &recent));
    assert_eq!(labels(&suggestions, &document), ["Plan"]);
    // While they show, moving the caret within the link keeps them.
    document.perform(Action::MoveTo {
        position: Position::new(0, 3),
        select: false,
    });
    suggestions.update(&document, false, scope(&tree, &recent));
    assert_eq!(labels(&suggestions, &document), ["Plan"]);
    // Moving out of the link hides them.
    document.perform(Action::MoveTo {
        position: Position::new(0, 0),
        select: false,
    });
    suggestions.update(&document, false, scope(&tree, &recent));
    assert_eq!(labels(&suggestions, &document), Vec::<String>::new());
}

#[test]
fn a_dismissed_link_stays_quiet_until_the_caret_leaves_it() {
    let tree = tree(&["Plan.md"]);
    let recent = RecentNotes::default();
    let mut document = Document::new("");
    let mut suggestions = LinkSuggestions::default();
    type_in(
        &mut document,
        &mut suggestions,
        "[[P",
        scope(&tree, &recent),
    );
    suggestions.dismiss(&document);
    assert_eq!(labels(&suggestions, &document), Vec::<String>::new());
    type_in(&mut document, &mut suggestions, "l", scope(&tree, &recent));
    assert_eq!(labels(&suggestions, &document), Vec::<String>::new());
    type_in(
        &mut document,
        &mut suggestions,
        "]] [[P",
        scope(&tree, &recent),
    );
    assert_eq!(labels(&suggestions, &document), ["Plan"]);
}

#[test]
fn suggestions_never_show_over_another_document_or_a_moved_caret() {
    let tree = tree(&["Plan.md"]);
    let recent = RecentNotes::default();
    let mut document = Document::new("");
    let mut suggestions = LinkSuggestions::default();
    type_in(
        &mut document,
        &mut suggestions,
        "[[P",
        scope(&tree, &recent),
    );
    assert_eq!(labels(&suggestions, &document), ["Plan"]);
    assert_eq!(
        labels(&suggestions, &Document::new("[[P")),
        Vec::<String>::new()
    );
    document.perform(Action::MoveTo {
        position: Position::new(0, 0),
        select: false,
    });
    assert_eq!(labels(&suggestions, &document), Vec::<String>::new());
}
