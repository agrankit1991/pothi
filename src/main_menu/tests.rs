// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `main_menu.rs`.

use super::*;
use crate::menu_entry::EntryState;
use pothi_editor::{Action, Position};

/// The app with nothing open and nothing showing.
const BARE: MenuState = MenuState {
    has_vault: false,
    has_encrypted_vault: false,
    can_import: false,
    can_export: false,
    can_save: false,
    can_go_back: false,
    can_go_forward: false,
    shows_file_tree: false,
    shows_context_panel: false,
    open_tabs: 0,
    is_split: false,
    tree_order: TreeOrder::AToZ,
};

/// The app with an encrypted vault open and everything on offer.
const FULL: MenuState = MenuState {
    has_vault: true,
    has_encrypted_vault: true,
    can_import: true,
    can_export: true,
    can_save: true,
    can_go_back: true,
    can_go_forward: true,
    shows_file_tree: true,
    shows_context_panel: true,
    open_tabs: 2,
    is_split: true,
    tree_order: TreeOrder::NewestFirst,
};

/// Every command an entry of `entries` runs, with the entry's state,
/// groups included.
fn commands(entries: &[MenuEntry<Command>]) -> Vec<(Command, EntryState)> {
    entries
        .iter()
        .flat_map(|entry| match entry {
            MenuEntry::Command { command, state, .. } => vec![(*command, *state)],
            MenuEntry::Group { entries, .. } => commands(entries),
            MenuEntry::Divider => Vec::new(),
        })
        .collect()
}

/// The state of the entry that runs `command` in `menus`.
fn state_of(menus: &[Menu], command: Command) -> EntryState {
    menus
        .iter()
        .flat_map(|menu| commands(&menu.entries))
        .find_map(|(each, state)| (each == command).then_some(state))
        .expect("the menus offer the command")
}

#[test]
fn the_bar_holds_five_menus_and_no_command_twice() {
    let menus = menus(FULL, &Document::new("text"));
    assert_eq!(menus.len(), 5);
    let mut ids: Vec<&str> = menus
        .iter()
        .flat_map(|menu| commands(&menu.entries))
        .map(|(command, _)| match command {
            Command::App(command) => command.id(),
            Command::Editor(command) => command.id(),
        })
        .collect();
    let offered = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), offered);
    // Every app command is somewhere in the menus.
    for command in AppCommand::ALL {
        assert!(ids.contains(&command.id()), "{}", command.id());
    }
}

#[test]
fn entries_that_need_a_vault_are_greyed_out_without_one() {
    let document = Document::new("");
    let bare = menus(BARE, &document);
    let full = menus(FULL, &document);
    for command in [
        AppCommand::NewNote,
        AppCommand::NewFolder,
        AppCommand::ImportFiles,
        AppCommand::ImportFolder,
        AppCommand::SaveNote,
        AppCommand::OpenSwitcher,
        AppCommand::GoBack,
        AppCommand::GoForward,
        AppCommand::LockVault,
    ] {
        let command = Command::App(command);
        assert_eq!(state_of(&bare, command), EntryState::Disabled);
        assert_eq!(state_of(&full, command), EntryState::Enabled);
    }
    for command in [
        AppCommand::OpenVault,
        AppCommand::NewEncryptedVault,
        AppCommand::ShowAbout,
        AppCommand::Quit,
    ] {
        assert_eq!(state_of(&bare, Command::App(command)), EntryState::Enabled);
    }
}

#[test]
fn the_panels_are_ticked_while_they_show() {
    let document = Document::new("");
    for (state, ticked) in [(BARE, false), (FULL, true)] {
        let menus = menus(state, &document);
        for command in [AppCommand::ToggleFileTree, AppCommand::ToggleContextPanel] {
            assert_eq!(
                state_of(&menus, Command::App(command)),
                EntryState::Ticked(ticked)
            );
        }
    }
}

#[test]
fn the_edit_menu_follows_the_note() {
    let mut document = Document::new("some text");
    let state = |document: &Document, command: EditorCommand| {
        state_of(&menus(BARE, document), Command::Editor(command))
    };
    for command in [
        EditorCommand::Undo,
        EditorCommand::Redo,
        EditorCommand::Cut,
        EditorCommand::Copy,
    ] {
        assert_eq!(state(&document, command), EntryState::Disabled);
    }
    assert_eq!(state(&document, EditorCommand::Paste), EntryState::Enabled);

    document.perform(Action::Insert("more ".into()));
    assert_eq!(state(&document, EditorCommand::Undo), EntryState::Enabled);
    document.perform(Action::Undo);
    assert_eq!(state(&document, EditorCommand::Redo), EntryState::Enabled);
    document.perform(Action::SelectAll);
    assert_eq!(state(&document, EditorCommand::Cut), EntryState::Enabled);
    assert_eq!(state(&document, EditorCommand::Copy), EntryState::Enabled);
}

/// How many entries each menu of `entries` holds: the menu itself first,
/// then the menus under it.
fn shape(entries: &[MenuEntry<Command>]) -> Vec<usize> {
    let mut counts = vec![entries.len()];
    for entry in entries {
        if let MenuEntry::Group { entries, .. } = entry {
            counts.extend(shape(entries));
        }
    }
    counts
}

#[test]
fn the_edit_menu_ends_with_the_editors_menu() {
    let mut document = Document::new("| a | b |\n|---|---|\n| 1 | 2 |\n\ntext");
    document.perform(Action::MoveTo {
        position: Position::new(2, 2),
        select: false,
    });
    let edit = menus(BARE, &document).swap_remove(1).entries;
    let editors: Vec<MenuEntry<Command>> = editor_menu::entries(&document)
        .into_iter()
        .map(|entry| entry.map(Command::Editor))
        .collect();
    assert!(edit.ends_with(&editors));
    // Undo, redo, the four entries of the search in the note and the
    // two of the search across the vault, with two lines.
    assert_eq!(edit.len(), editors.len() + 10);
    assert_eq!(
        state_of(
            &menus(BARE, &document),
            Command::Editor(EditorCommand::ShowTableSource)
        ),
        EntryState::Enabled
    );
}

#[test]
fn every_menu_keeps_its_shape_whatever_the_app_and_the_note_hold() {
    // The toolkit's open menu fails when the number of its entries
    // changes under it.
    let mut in_a_cell = Document::new("| a | b |\n|---|---|\n| 1 | 2 |\n\ntext");
    in_a_cell.perform(Action::MoveTo {
        position: Position::new(2, 2),
        select: false,
    });
    let mut edited = Document::new("text");
    edited.perform(Action::Insert("more".into()));
    edited.perform(Action::SelectAll);
    let shapes = |state: MenuState, document: &Document| {
        menus(state, document)
            .iter()
            .map(|menu| shape(&menu.entries))
            .collect::<Vec<_>>()
    };
    let bare = shapes(BARE, &Document::new(""));
    for document in [in_a_cell, edited] {
        assert_eq!(shapes(BARE, &document), bare);
        assert_eq!(shapes(FULL, &document), bare);
    }
}

#[test]
fn the_view_menu_offers_every_order_of_the_file_tree_and_ticks_the_one_in_force() {
    let document = Document::new("");
    for (state, in_force) in [(BARE, TreeOrder::AToZ), (FULL, TreeOrder::NewestFirst)] {
        let menus = menus(state, &document);
        let view = &menus[2];
        let orders = view
            .entries
            .iter()
            .find_map(|entry| match entry {
                MenuEntry::Group { label, entries } if *label == fl!("sort-files-by") => {
                    Some(entries)
                }
                _ => None,
            })
            .expect("the View menu sorts the file tree");
        let offered: Vec<(Command, EntryState)> = commands(orders);
        let expected: Vec<(Command, EntryState)> = TreeOrder::ALL
            .into_iter()
            .map(|order| {
                (
                    Command::App(AppCommand::SortFileTree(order)),
                    EntryState::Ticked(order == in_force),
                )
            })
            .collect();
        assert_eq!(offered, expected);
    }
}
