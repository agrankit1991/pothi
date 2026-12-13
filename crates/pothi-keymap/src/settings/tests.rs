// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `settings.rs`. As its child module they reach its
//! private items.

use super::*;

fn chord(text: &str) -> Chord {
    text.parse().unwrap()
}

#[test]
fn every_preset_reads_whole() {
    for (name, _) in PRESETS {
        let settings = KeymapSettings {
            preset: name.to_owned(),
            ..KeymapSettings::default()
        };
        let (_, problems) = keymap(&settings, |_| true);
        assert_eq!(problems, [], "{name}");
    }
}

#[test]
fn the_default_keymap_is_pothis_preset() {
    let keymap = default_keymap();
    for (text, command) in [
        ("Ctrl+S", "note.save"),
        ("Ctrl+O", "switcher.open"),
        ("Alt+Left", "navigation.back"),
        ("Alt+Right", "navigation.forward"),
        ("Ctrl+Z", "editor.undo"),
        ("Ctrl+Backspace", "editor.delete-word-backward"),
    ] {
        assert_eq!(keymap.command(&chord(text)), Some(command), "{text}");
    }
}

#[test]
fn the_users_bindings_go_over_the_presets() {
    let settings: KeymapSettings = toml::from_str(
        r#"
        [commands]
        "note.save" = ["Ctrl+Shift+S"]
        "editor.redo" = []
        "#,
    )
    .unwrap();
    assert_eq!(settings.preset, DEFAULT_PRESET);
    let (keymap, problems) = keymap(&settings, |_| true);
    assert_eq!(problems, []);
    assert_eq!(keymap.command(&chord("Ctrl+Shift+S")), Some("note.save"));
    assert_eq!(keymap.command(&chord("Ctrl+S")), None);
    assert_eq!(keymap.command(&chord("Ctrl+Y")), None);
}

#[test]
fn what_cant_apply_is_reported_and_the_rest_still_applies() {
    let settings: KeymapSettings = toml::from_str(
        r#"
        preset = "emacs"
        [commands]
        "note.save" = ["Ctrl+Shift+S", "Hyper+S", "A"]
        "no.such" = ["Ctrl+Q"]
        "vault.open" = ["Ctrl+O"]
        "#,
    )
    .unwrap();
    let (keymap, problems) = keymap(&settings, |command| command != "no.such");
    assert_eq!(keymap.command(&chord("Ctrl+Shift+S")), Some("note.save"));
    assert_eq!(keymap.command(&chord("Ctrl+O")), Some("vault.open"));
    let told: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert_eq!(
        told,
        [
            "there is no keymap preset \"emacs\"; using \"pothi\"",
            "there is no command \"no.such\"",
            "\"Hyper+S\" for \"note.save\" is not a shortcut: \"Hyper\" is not a modifier (Ctrl, Alt, Shift or Super)",
            "A for \"note.save\" is not a shortcut: hold Ctrl, Alt or Super, or use a function key or Tab",
            "Ctrl+O runs \"vault.open\", so \"switcher.open\" doesn't get it",
        ]
    );
}

#[test]
fn a_preset_that_doesnt_read_is_reported_and_leaves_the_users_bindings() {
    let presets = [("broken", "commands = 3")];
    let settings: KeymapSettings = toml::from_str(
        r#"
        preset = "broken"
        [commands]
        "note.save" = ["Ctrl+S"]
        "#,
    )
    .unwrap();
    let (keymap, problems) = keymap_from(&presets, &settings, |_| true);
    assert_eq!(keymap.command(&chord("Ctrl+S")), Some("note.save"));
    assert_eq!(problems.len(), 1);
    assert!(
        problems[0]
            .to_string()
            .starts_with("the keymap preset \"broken\" doesn't read: "),
        "{}",
        problems[0]
    );
}
