// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `keymap.rs`. As its child module they reach its private
//! items.

use super::*;

fn chord(text: &str) -> Chord {
    text.parse().unwrap()
}

fn layer(commands: &[(&str, &[&str])]) -> Bindings {
    let mut bindings = Bindings::default();
    for (command, chords) in commands {
        bindings.bind(*command, chords.iter().map(|text| chord(text)).collect());
    }
    bindings
}

#[test]
fn a_later_layer_replaces_a_commands_chords_and_can_take_them_away() {
    let preset = layer(&[
        ("note.save", &["Ctrl+S"]),
        ("editor.redo", &["Ctrl+Y", "Ctrl+Shift+Z"]),
    ]);
    let user = layer(&[("note.save", &["Ctrl+Shift+S"]), ("editor.redo", &[])]);
    let (keymap, conflicts) = Keymap::new(&[&preset, &user]);
    assert_eq!(conflicts, []);
    assert_eq!(keymap.command(&chord("Ctrl+Shift+S")), Some("note.save"));
    assert_eq!(keymap.command(&chord("Ctrl+S")), None);
    assert_eq!(keymap.command(&chord("Ctrl+Y")), None);
    assert_eq!(keymap.chords("editor.redo"), []);
    assert_eq!(keymap.iter().count(), 1);
}

#[test]
fn a_chord_claimed_twice_goes_to_the_later_layer_or_the_first_id_and_losses_come_in_claim_order() {
    let preset = layer(&[
        ("switcher.open", &["Ctrl+O"]),
        ("a.one", &["Ctrl+K"]),
        ("b.two", &["Ctrl+K"]),
    ]);
    let user = layer(&[("vault.open", &["Ctrl+O"])]);
    let (keymap, conflicts) = Keymap::new(&[&preset, &user]);
    assert_eq!(keymap.command(&chord("Ctrl+O")), Some("vault.open"));
    assert_eq!(keymap.command(&chord("Ctrl+K")), Some("a.one"));
    assert_eq!(
        conflicts,
        [
            Conflict {
                chord: chord("Ctrl+K"),
                kept: "a.one".to_owned(),
                dropped: "b.two".to_owned(),
            },
            Conflict {
                chord: chord("Ctrl+O"),
                kept: "vault.open".to_owned(),
                dropped: "switcher.open".to_owned(),
            },
        ]
    );
}

#[test]
fn a_command_lists_its_chords_in_order_and_a_repeated_chord_is_no_conflict() {
    let preset = layer(&[("editor.redo", &["Ctrl+Y", "Ctrl+Shift+Z", "Ctrl+Y"])]);
    let (keymap, conflicts) = Keymap::new(&[&preset]);
    assert_eq!(conflicts, []);
    assert_eq!(
        keymap.chords("editor.redo"),
        [chord("Ctrl+Y"), chord("Ctrl+Shift+Z")]
    );
    assert_eq!(Keymap::default().command(&chord("Ctrl+Y")), None);
}
