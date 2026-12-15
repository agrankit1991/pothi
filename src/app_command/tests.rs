// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `app_command.rs`. As its child module they reach its
//! private items.

use super::*;
use pothi_editor::EditorCommand;
use pothi_keymap::KeymapSettings;

#[test]
fn every_command_reads_back_from_its_id_and_no_id_is_shared() {
    for command in AppCommand::ALL {
        assert_eq!(AppCommand::from_id(command.id()), Some(command));
        assert_eq!(
            EditorCommand::from_id(command.id()),
            None,
            "{}",
            command.id()
        );
    }
    let mut ids: Vec<&str> = AppCommand::ALL.iter().map(|command| command.id()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), AppCommand::ALL.len());
}

#[test]
fn the_default_preset_names_every_command_and_only_known_ones() {
    let (keymap, problems) = pothi_keymap::keymap(&KeymapSettings::default(), is_known);
    assert_eq!(problems, []);
    assert!(is_known("editor.undo"));
    assert!(!is_known("no.such"));
    for command in [
        AppCommand::SaveNote,
        AppCommand::LockVault,
        AppCommand::GoBack,
        AppCommand::GoForward,
        AppCommand::Quit,
    ] {
        assert!(!keymap.chords(command.id()).is_empty(), "{}", command.id());
    }
}

#[test]
fn any_command_reads_back_from_its_id() {
    for command in AppCommand::ALL {
        assert_eq!(Command::from_id(command.id()), Some(Command::App(command)));
    }
    for command in EditorCommand::ALL {
        assert_eq!(
            Command::from_id(command.id()),
            Some(Command::Editor(command))
        );
    }
    assert_eq!(Command::from_id("no.such"), None);
}

#[test]
fn the_searchs_commands_are_the_four_that_find_and_replace_in_the_note() {
    let searching: Vec<&str> = AppCommand::ALL
        .into_iter()
        .filter(|command| command.searches_note())
        .map(AppCommand::id)
        .collect();
    assert_eq!(
        searching,
        [
            "note.find",
            "note.replace",
            "note.find-next",
            "note.find-previous"
        ]
    );
}
