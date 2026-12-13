// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `shortcuts.rs`. As its child module they reach its
//! private items.

use super::*;

fn chord(text: &str) -> Chord {
    text.parse().unwrap()
}

#[test]
fn every_command_reads_back_from_its_id_and_ids_are_unique() {
    for command in EditorCommand::ALL {
        assert_eq!(EditorCommand::from_id(command.id()), Some(command));
    }
    let mut ids: Vec<&str> = EditorCommand::ALL
        .iter()
        .map(|command| command.id())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), EditorCommand::ALL.len());
    assert_eq!(EditorCommand::from_id("note.save"), None);
}

#[test]
fn the_editor_takes_its_own_chords_and_leaves_the_rest_to_the_app() {
    let shortcuts = Shortcuts::new(&pothi_keymap::default_keymap());
    assert_eq!(
        shortcuts.get(&chord("Ctrl+Z")),
        Some(Shortcut::Editor(EditorCommand::Undo))
    );
    assert_eq!(shortcuts.get(&chord("Alt+Left")), Some(Shortcut::Elsewhere));
    assert_eq!(shortcuts.get(&chord("Ctrl+Q")), None);
    assert_eq!(Shortcuts::default().get(&chord("Ctrl+Z")), None);
}

#[test]
fn the_default_preset_binds_every_editor_command() {
    let keymap = pothi_keymap::default_keymap();
    for command in EditorCommand::ALL {
        assert!(!keymap.chords(command.id()).is_empty(), "{}", command.id());
    }
}
