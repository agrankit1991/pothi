// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `link_suggestions.rs`. As its child module they reach its
//! private items.

use super::*;
use crate::recent_notes::RecentNotes;
use pothi_index::Index;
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
            modified: None,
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
    for action in completion(&document, target, None)? {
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
    assert_eq!(name("[[Plan#Head#deep@"), None);
    assert_eq!(name("[[Plan#Head|label@"), None);
    assert_eq!(name("[[Plan#Head]] after@"), None);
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

/// The text `completion` leaves when `target` is picked by the alias
/// `label`, the caret marked with `@`.
fn completed_by_alias(text: &str, target: &str, label: &str) -> Option<String> {
    let mut document = at_caret(text);
    for action in completion(&document, target, Some(label))? {
        document.perform(action);
    }
    let head = document.head();
    let mut line = document.line(head.line).to_owned();
    line.insert(head.byte, '@');
    Some(line)
}

#[test]
fn a_pick_by_an_alias_writes_the_alias_as_the_links_label() {
    assert_eq!(
        completed_by_alias("see [[roa@", "Plan", "Road map").as_deref(),
        Some("see [[Plan|Road map]]@")
    );
    assert_eq!(
        completed_by_alias("[[roa@d]] x", "Plan", "Road map").as_deref(),
        Some("[[Plan|Road map]]@ x")
    );
    // A label or a heading already written stays, and the alias is left
    // out.
    assert_eq!(
        completed_by_alias("[[roa@|the plan]]", "Plan", "Road map").as_deref(),
        Some("[[Plan@|the plan]]")
    );
    assert_eq!(
        completed_by_alias("[[roa@#Goals]]", "Plan", "Road map").as_deref(),
        Some("[[Plan@#Goals]]")
    );
}

#[test]
fn letters_of_an_alias_offer_its_note_and_the_pick_links_it_by_that_name() {
    let tree = tree(&["Plan.md", "notes/Ideas.md"]);
    let recent = RecentNotes::default();
    let index = Index::new([
        (path("Plan.md"), "---\naliases: [Road map]\n---\n"),
        (path("notes/Ideas.md"), ""),
    ]);
    let ideas = path("notes/Ideas.md");
    let scope = Scope {
        tree: &tree,
        recent: &recent,
        open: Some(&ideas),
    };
    let mut document = Document::new("");
    let mut suggestions = LinkSuggestions::default();
    for character in "[[road".chars() {
        document.perform(Action::Insert(character.to_string()));
        suggestions.update(&document, true, scope, &index);
    }
    // The alias shows, with the note it is another name of.
    assert_eq!(labels(&suggestions, &document), ["Road map (Plan)"]);
    assert_eq!(
        suggestions.offered(0),
        Some(&Offered::Alias(path("Plan.md"), "Road map".to_owned()))
    );
    for action in suggestions
        .pick(0, &document, &index, Some(&ideas))
        .expect("a link is being typed")
    {
        document.perform(action);
    }
    assert_eq!(document.text(), "[[Plan|Road map]]");
}

#[test]
fn a_pick_is_one_undo_step() {
    let mut document = at_caret("see [[Pla@");
    for action in completion(&document, "Plan", None).unwrap() {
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
        suggestions.update(document, true, scope, &Index::default());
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
        suggestions.offered(0),
        Some(&Offered::Note(path("projects/Pothi/Roadmap.md")))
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
    suggestions.update(&document, false, scope(&tree, &recent), &Index::default());
    assert_eq!(labels(&suggestions, &document), Vec::<String>::new());
    type_in(&mut document, &mut suggestions, "a", scope(&tree, &recent));
    assert_eq!(labels(&suggestions, &document), ["Plan"]);
    // While they show, moving the caret within the link keeps them.
    document.perform(Action::MoveTo {
        position: Position::new(0, 3),
        select: false,
    });
    suggestions.update(&document, false, scope(&tree, &recent), &Index::default());
    assert_eq!(labels(&suggestions, &document), ["Plan"]);
    // Moving out of the link hides them.
    document.perform(Action::MoveTo {
        position: Position::new(0, 0),
        select: false,
    });
    suggestions.update(&document, false, scope(&tree, &recent), &Index::default());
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

fn heading(text: &str) -> Option<String> {
    typed_link(&at_caret(text)).and_then(|link| link.heading.map(str::to_owned))
}

#[test]
fn a_heading_is_typed_after_the_hash_that_follows_the_name() {
    assert_eq!(name("see [[Plan#He@").as_deref(), Some("Plan"));
    assert_eq!(heading("see [[Plan#He@").as_deref(), Some("He"));
    assert_eq!(heading("[[Plan#@").as_deref(), Some(""));
    assert_eq!(name("[[#Two words@").as_deref(), Some(""));
    assert_eq!(heading("[[#Two words@").as_deref(), Some("Two words"));
    assert_eq!(heading("[[Plan@"), None);
    // A pick of a note belongs to the name alone.
    assert_eq!(completed("[[Plan#He@", "Other"), None);
}

/// The text `heading_completion` leaves when `heading` is picked, the
/// caret marked with `@`.
fn with_heading(text: &str, heading: &str) -> Option<String> {
    let mut document = at_caret(text);
    for action in heading_completion(&document, heading)? {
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
fn a_picked_heading_goes_after_the_hash_and_closes_the_link() {
    assert_eq!(
        with_heading("see [[Plan#st@", "Steps").as_deref(),
        Some("see [[Plan#Steps]]@")
    );
    assert_eq!(
        with_heading("[[#@", "Steps").as_deref(),
        Some("[[#Steps]]@")
    );
    // The rest of a heading and its closing brackets are replaced.
    assert_eq!(
        with_heading("[[Plan#st@eps]] after", "First steps").as_deref(),
        Some("[[Plan#First steps]]@ after")
    );
    // A label stays.
    assert_eq!(
        with_heading("[[Plan#st@|shown]]", "Steps").as_deref(),
        Some("[[Plan#Steps@|shown]]")
    );
    // Another link further on is left alone.
    assert_eq!(
        with_heading("[[Plan#st@ and [[Other]]", "Steps").as_deref(),
        Some("[[Plan#Steps]]@ and [[Other]]")
    );
    assert_eq!(with_heading("[[Plan@", "Steps"), None);
    assert_eq!(with_heading("plain@", "Steps"), None);
}

const PLAN: &str =
    "# Plan\n\n## Steps\n\n## Open [questions]\n\n## Steps\n\n### Later steps\n\n## C# notes\n";

/// Types `text` into `document` one character at a time, updating
/// `suggestions` with `index` after each as the app does.
fn type_with(
    document: &mut Document,
    suggestions: &mut LinkSuggestions,
    text: &str,
    scope: Scope<'_>,
    index: &Index,
) {
    for character in text.chars() {
        document.perform(Action::Insert(character.to_string()));
        suggestions.update(document, true, scope, index);
    }
}

#[test]
fn a_hash_after_a_name_offers_the_headings_of_the_note_it_names() {
    let tree = tree(&["Plan.md", "Ideas.md"]);
    let recent = RecentNotes::default();
    let index = Index::new([(path("Plan.md"), PLAN), (path("Ideas.md"), "# Ideas")]);
    let ideas = path("Ideas.md");
    let scope = Scope {
        tree: &tree,
        recent: &recent,
        open: Some(&ideas),
    };
    let mut document = Document::new("");
    let mut suggestions = LinkSuggestions::default();
    type_with(&mut document, &mut suggestions, "[[plan#", scope, &index);
    // In the note's order, a text once, and none a link cannot name.
    assert_eq!(
        labels(&suggestions, &document),
        ["Plan (#)", "Steps (##)", "Later steps (###)"]
    );
    type_with(&mut document, &mut suggestions, "st", scope, &index);
    assert_eq!(
        labels(&suggestions, &document),
        ["Steps (##)", "Later steps (###)"]
    );
    assert_eq!(
        suggestions.offered(0),
        Some(&Offered::Heading("Steps".to_owned()))
    );
    for action in suggestions
        .pick(0, &document, &index, Some(&ideas))
        .expect("a heading is offered")
    {
        document.perform(action);
    }
    assert_eq!(document.text(), "[[plan#Steps]]");

    // A name that means no note has no headings, and nothing is offered
    // at a place past the list.
    let mut document = Document::new("");
    type_with(&mut document, &mut suggestions, "[[Nowhere#", scope, &index);
    assert_eq!(labels(&suggestions, &document), Vec::<String>::new());
    assert_eq!(suggestions.pick(0, &document, &index, Some(&ideas)), None);
}

#[test]
fn a_hash_alone_or_after_the_open_notes_name_offers_the_editors_headings() {
    let tree = tree(&["Plan.md", "Ideas.md"]);
    let recent = RecentNotes::default();
    // The index holds the plan as it was saved.
    let index = Index::new([(path("Plan.md"), "# Old\n"), (path("Ideas.md"), "# Ideas")]);
    let plan = path("Plan.md");
    let scope = Scope {
        tree: &tree,
        recent: &recent,
        open: Some(&plan),
    };
    let mut suggestions = LinkSuggestions::default();
    for link in ["[[#", "[[Plan#"] {
        let mut document = Document::new("# Mine\n\n## Part\n\n");
        document.perform(Action::MoveTo {
            position: Position::new(4, 0),
            select: false,
        });
        type_with(&mut document, &mut suggestions, link, scope, &index);
        assert_eq!(labels(&suggestions, &document), ["Mine (#)", "Part (##)"]);
    }

    // With no note open, as over the welcome text, a hash alone still
    // offers the text's own headings, and a name means no note.
    let nowhere = Scope {
        tree: &tree,
        recent: &recent,
        open: None,
    };
    let mut document = Document::new("# Welcome\n");
    document.perform(Action::MoveTo {
        position: Position::new(1, 0),
        select: false,
    });
    type_with(&mut document, &mut suggestions, "[[#", nowhere, &index);
    assert_eq!(labels(&suggestions, &document), ["Welcome (#)"]);
    let mut document = Document::new("");
    type_with(&mut document, &mut suggestions, "[[Ideas#", nowhere, &index);
    assert_eq!(labels(&suggestions, &document), Vec::<String>::new());
}

#[test]
fn a_picked_note_is_written_as_the_open_note_names_it() {
    let tree = tree(&["Plan.md", "Ideas.md"]);
    let recent = RecentNotes::default();
    let index = Index::new([(path("Plan.md"), ""), (path("Ideas.md"), "")]);
    let ideas = path("Ideas.md");
    let scope = Scope {
        tree: &tree,
        recent: &recent,
        open: Some(&ideas),
    };
    let mut document = Document::new("");
    let mut suggestions = LinkSuggestions::default();
    type_with(&mut document, &mut suggestions, "[[pl", scope, &index);
    assert_eq!(suggestions.pick(0, &document, &index, None), None);
    for action in suggestions
        .pick(0, &document, &index, Some(&ideas))
        .expect("a note is offered")
    {
        document.perform(action);
    }
    assert_eq!(document.text(), "[[Plan]]");
}

#[test]
fn more_headings_than_fit_show_the_first_and_the_best() {
    let parts: Vec<String> = (1..=12).map(|number| format!("## Part {number}")).collect();
    let text = parts.join("\n\n");
    let headings = headings_of("", &Document::new(&text), &Index::default(), None);
    assert_eq!(headings.len(), 12);
    let first = matching_headings(" ", headings.clone());
    assert_eq!(first.len(), SHOWN);
    assert_eq!(first[0], (2, "Part 1".to_owned()));
    let best = matching_headings("part 12", headings);
    assert_eq!(best[0], (2, "Part 12".to_owned()));
}
