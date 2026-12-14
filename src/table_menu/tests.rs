// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `table_menu.rs`.

use super::*;
use crate::menu_entry::EntryState;
use pothi_editor::{Action, Position};

const NOTE: &str = "intro\n\n| a | b |\n|:--|--:|\n| 1 | 2 |\n| 3 | 4 |\n\nafter";

fn with_caret(line: usize, byte: usize) -> Document {
    let mut document = Document::new(NOTE);
    document.perform(Action::MoveTo {
        position: Position::new(line, byte),
        select: false,
    });
    document
}

/// The state of every choice of a menu, in order, by its command.
fn states(entries: &[MenuEntry<EditorCommand>]) -> Vec<(EditorCommand, EntryState)> {
    entries
        .iter()
        .flat_map(|entry| match entry {
            MenuEntry::Command { command, state, .. } => vec![(*command, *state)],
            MenuEntry::Group { entries, .. } => states(entries),
            MenuEntry::Divider => Vec::new(),
        })
        .collect()
}

fn state_of(document: &Document, command: EditorCommand) -> EntryState {
    let entries = entries(document).unwrap();
    states(&entries)
        .into_iter()
        .find(|(listed, _)| *listed == command)
        .map(|(_, state)| state)
        .unwrap()
}

fn row(change: RowChange) -> EditorCommand {
    EditorCommand::Table(TableChange::Row(change))
}

fn column(change: ColumnChange) -> EditorCommand {
    EditorCommand::Table(TableChange::Column(change))
}

#[test]
fn there_is_no_table_menu_outside_a_cell() {
    assert_eq!(entries(&with_caret(0, 2)), None);
    assert_eq!(entries(&with_caret(7, 0)), None);
    // A table shown as its markdown is text.
    let mut document = with_caret(4, 2);
    document.perform(Action::ShowTableSource);
    assert_eq!(entries(&document), None);
}

#[test]
fn the_menu_offers_every_change_once_and_the_markdown_view() {
    let document = with_caret(4, 2);
    let listed: Vec<EditorCommand> = states(&entries(&document).unwrap())
        .into_iter()
        .map(|(command, _)| command)
        .collect();
    assert_eq!(listed.len(), TableChange::ALL.len() + 1);
    for change in TableChange::ALL {
        assert!(listed.contains(&EditorCommand::Table(change)), "{change:?}");
    }
    assert_eq!(listed.last(), Some(&EditorCommand::ShowTableSource));
    assert_eq!(
        state_of(&document, EditorCommand::ShowTableSource),
        EntryState::Enabled
    );
}

#[test]
fn changes_that_do_not_apply_are_greyed_out() {
    // In the header: no row above it, and it is never deleted or moved.
    let header = with_caret(2, 2);
    assert_eq!(
        state_of(&header, row(RowChange::InsertBelow)),
        EntryState::Enabled
    );
    for change in [
        RowChange::InsertAbove,
        RowChange::MoveUp,
        RowChange::MoveDown,
        RowChange::Delete,
    ] {
        assert_eq!(
            state_of(&header, row(change)),
            EntryState::Disabled,
            "{change:?}"
        );
    }
    // In the first column of the first row under the header.
    let first = with_caret(4, 2);
    assert_eq!(
        state_of(&first, row(RowChange::MoveUp)),
        EntryState::Disabled
    );
    assert_eq!(
        state_of(&first, row(RowChange::MoveDown)),
        EntryState::Enabled
    );
    assert_eq!(
        state_of(&first, row(RowChange::Delete)),
        EntryState::Enabled
    );
    assert_eq!(
        state_of(&first, column(ColumnChange::MoveLeft)),
        EntryState::Disabled
    );
    assert_eq!(
        state_of(&first, column(ColumnChange::MoveRight)),
        EntryState::Enabled
    );
    assert_eq!(
        state_of(&first, column(ColumnChange::Delete)),
        EntryState::Enabled
    );
}

#[test]
fn the_columns_alignment_is_the_one_ticked() {
    let align = |alignment| column(ColumnChange::Align(alignment));
    let first = with_caret(4, 2);
    assert_eq!(
        state_of(&first, align(CellAlignment::Left)),
        EntryState::Ticked(true)
    );
    for other in [
        CellAlignment::Center,
        CellAlignment::Right,
        CellAlignment::Default,
    ] {
        assert_eq!(state_of(&first, align(other)), EntryState::Ticked(false));
    }
    let second = with_caret(4, 6);
    assert_eq!(
        state_of(&second, align(CellAlignment::Right)),
        EntryState::Ticked(true)
    );
}
