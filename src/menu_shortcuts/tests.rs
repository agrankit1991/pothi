// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `menu_shortcuts.rs`.

use super::*;
use crate::app_command::{AppCommand, is_known};
use pothi_editor::EditorCommand;
use pothi_keymap::KeymapSettings;

#[test]
fn a_chord_is_written_as_the_toolkit_writes_shortcuts() {
    let written = |text: &str| key_bind(&text.parse().expect("a chord")).to_string();
    assert_eq!(written("Ctrl+S"), "Ctrl + S");
    assert_eq!(written("Shift+Ctrl+Z"), "Ctrl + Shift + Z");
    assert_eq!(written("Alt+Left"), "Alt + ArrowLeft");
    assert_eq!(
        written("Ctrl+Alt+Shift+Super+F5"),
        "Ctrl + Alt + Shift + Super + F5"
    );
    assert_eq!(written("Ctrl+Space"), "Ctrl + Space");
}

#[test]
fn the_default_keymap_gives_each_bound_command_its_key_binds() {
    let (keymap, _) = pothi_keymap::keymap(&KeymapSettings::default(), is_known);
    let binds = key_binds(&keymap);
    let bound_to = |command: Command| {
        let mut chords: Vec<String> = binds
            .iter()
            .filter(|(_, each)| **each == command)
            .map(|(bind, _)| bind.to_string())
            .collect();
        chords.sort();
        chords
    };
    assert_eq!(bound_to(Command::App(AppCommand::SaveNote)), ["Ctrl + S"]);
    assert_eq!(bound_to(Command::App(AppCommand::Quit)), ["Ctrl + Q"]);
    assert_eq!(
        bound_to(Command::Editor(EditorCommand::Redo)),
        ["Ctrl + Shift + Z", "Ctrl + Y"]
    );
    assert_eq!(bound_to(Command::App(AppCommand::NewFolder)), [""; 0]);
    // One key bind per chord of the keymap.
    assert_eq!(binds.len(), keymap.iter().count());
}
