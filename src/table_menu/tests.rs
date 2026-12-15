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
    states(&entries(document))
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
fn outside_a_cell_every_entry_is_greyed_out_and_none_goes_away() {
    let in_a_cell = with_caret(4, 2);
    // A table shown as its markdown is text.
    let mut shown_as_markdown = with_caret(4, 2);
    shown_as_markdown.perform(Action::ShowTableSource);
    for outside in [with_caret(0, 2), with_caret(7, 0), shown_as_markdown] {
        let entries = entries(&outside);
        assert_eq!(shape(&entries), shape(&super::entries(&in_a_cell)));
        for (command, state) in states(&entries) {
            assert_eq!(state, EntryState::Disabled, "{command:?}");
        }
    }
}

#[test]
fn the_menu_offers_every_change_once_and_the_markdown_view() {
    let document = with_caret(4, 2);
    let listed: Vec<EditorCommand> = states(&entries(&document))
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

#[test]
fn whole_cells_selected_offer_what_applies_to_their_rows_and_columns() {
    let mut document = with_caret(4, 2);
    document.perform(Action::MoveTo {
        position: Position::new(5, 6),
        select: true,
    });
    assert_eq!(document.selected_text().as_deref(), Some("1\t2\n3\t4"));
    let enabled = EntryState::Enabled;
    let disabled = EntryState::Disabled;
    assert_eq!(state_of(&document, EditorCommand::ShowTableSource), enabled);
    // Both rows under the header and both columns are taken: none has a
    // row or a column to move past, and the columns can't all go.
    assert_eq!(state_of(&document, row(RowChange::Delete)), enabled);
    assert_eq!(state_of(&document, row(RowChange::InsertAbove)), enabled);
    assert_eq!(state_of(&document, row(RowChange::MoveUp)), disabled);
    assert_eq!(state_of(&document, row(RowChange::MoveDown)), disabled);
    assert_eq!(
        state_of(&document, column(ColumnChange::InsertLeft)),
        enabled
    );
    assert_eq!(
        state_of(&document, column(ColumnChange::MoveRight)),
        disabled
    );
    assert_eq!(state_of(&document, column(ColumnChange::Delete)), disabled);
    // The columns are aligned left and right: neither is ticked for both.
    for alignment in [CellAlignment::Left, CellAlignment::Right] {
        let align = column(ColumnChange::Align(alignment));
        assert_eq!(
            state_of(&document, align),
            EntryState::Ticked(false),
            "{alignment:?}"
        );
    }
    assert_eq!(
        shape(&entries(&document)),
        shape(&entries(&with_caret(4, 2)))
    );

    // Two rows of the first column alone.
    let mut document = with_caret(4, 2);
    document.perform(Action::MoveTo {
        position: Position::new(5, 2),
        select: true,
    });
    assert_eq!(
        state_of(&document, column(ColumnChange::MoveRight)),
        enabled
    );
    assert_eq!(state_of(&document, column(ColumnChange::Delete)), enabled);
    let left = column(ColumnChange::Align(CellAlignment::Left));
    assert_eq!(state_of(&document, left), EntryState::Ticked(true));
}
