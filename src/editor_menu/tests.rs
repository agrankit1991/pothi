// SPDX-License-Identifier: MIT OR Apache-2.0
//! Unit tests for `editor_menu.rs`.

use super::*;
use crate::menu_entry::EntryState;
use pothi_editor::{Action, Position};

const NOTE: &str = "intro\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\nafter";

fn with_caret(line: usize, byte: usize) -> Document {
    let mut document = Document::new(NOTE);
    document.perform(Action::MoveTo {
        position: Position::new(line, byte),
        select: false,
    });
    document
}

fn state_of(document: &Document, command: EditorCommand) -> EntryState {
    entries(document)
        .into_iter()
        .find_map(|entry| match entry {
            MenuEntry::Command {
                command: listed,
                state,
                ..
            } if listed == command => Some(state),
            _ => None,
        })
        .unwrap()
}

/// How many entries each menu of `entries` holds: the menu itself first,
/// then the menus under it.
fn shape(entries: &[MenuEntry<EditorCommand>]) -> Vec<usize> {
    let mut counts = vec![entries.len()];
    for entry in entries {
        if let MenuEntry::Group { entries, .. } = entry {
            counts.extend(shape(entries));
        }
    }
    counts
}

#[test]
fn cut_and_copy_need_a_selection_and_paste_never_does() {
    let mut document = with_caret(0, 2);
    assert_eq!(
        state_of(&document, EditorCommand::Cut),
        EntryState::Disabled
    );
    assert_eq!(
        state_of(&document, EditorCommand::Copy),
        EntryState::Disabled
    );
    assert_eq!(
        state_of(&document, EditorCommand::Paste),
        EntryState::Enabled
    );
    assert_eq!(
        state_of(&document, EditorCommand::SelectAll),
        EntryState::Enabled
    );
    document.perform(Action::SelectAll);
    assert_eq!(state_of(&document, EditorCommand::Cut), EntryState::Enabled);
    assert_eq!(
        state_of(&document, EditorCommand::Copy),
        EntryState::Enabled
    );
}

#[test]
fn the_menu_ends_with_the_tables_entries() {
    let document = with_caret(4, 2);
    let entries = entries(&document);
    let table = table_menu::entries(&document);
    assert!(entries.ends_with(&table));
    // Cut, copy, paste, select all and the Format menu, with three lines.
    assert_eq!(entries.len(), table.len() + 8);
}

#[test]
fn the_menu_keeps_its_shape_wherever_the_caret_is() {
    let mut selected = with_caret(4, 2);
    selected.perform(Action::SelectAll);
    let in_a_cell = shape(&entries(&with_caret(4, 2)));
    for document in [with_caret(0, 0), with_caret(6, 3), selected] {
        assert_eq!(shape(&entries(&document)), in_a_cell);
    }
}

#[test]
fn the_format_menu_offers_every_formatting_with_the_headings_under_a_line() {
    let format = entries(&with_caret(0, 0))
        .into_iter()
        .find_map(|entry| match entry {
            MenuEntry::Group { label, entries } if label == "Format" => Some(entries),
            _ => None,
        })
        .expect("the menu holds the Format menu");
    let labels: Vec<&str> = format
        .iter()
        .map(|entry| match entry {
            MenuEntry::Command { label, .. } => label.as_str(),
            _ => "-",
        })
        .collect();
    assert_eq!(
        labels[..6],
        [
            "Bold",
            "Italic",
            "Strikethrough",
            "Inline code",
            "Link",
            "-"
        ]
    );
    assert_eq!(labels.len(), 12);
    assert!(labels[6].starts_with("Heading"), "{labels:?}");
}
