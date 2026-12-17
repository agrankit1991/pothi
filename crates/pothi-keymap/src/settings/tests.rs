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
            preset: Some(name.to_owned()),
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

/// The settings screen lists a command by going through the preset, so a
/// command one preset leaves out could not be given a shortcut there.
#[test]
fn the_presets_list_the_same_commands() {
    let listed = |text: &str| -> Vec<String> {
        toml::from_str::<PresetFile>(text)
            .unwrap()
            .commands
            .into_keys()
            .collect()
    };
    let own = listed(PRESETS[0].1);
    for (name, text) in PRESETS {
        assert_eq!(listed(text), own, "{name}");
    }
}

#[test]
fn the_macos_preset_holds_cmd_and_a_macs_ways_with_the_arrows() {
    let settings = KeymapSettings {
        preset: Some(MACOS_PRESET.to_owned()),
        ..KeymapSettings::default()
    };
    let (keymap, problems) = keymap(&settings, |_| true);
    assert_eq!(problems, []);
    for (text, command) in [
        ("Cmd+S", "note.save"),
        ("Cmd+Z", "editor.undo"),
        ("Cmd+Shift+Z", "editor.redo"),
        ("Option+Left", "editor.word-left"),
        ("Cmd+Left", "editor.line-start"),
        ("Cmd+Shift+Right", "editor.select-to-line-end"),
        ("Cmd+Up", "editor.document-start"),
        ("Option+Backspace", "editor.delete-word-backward"),
        ("Cmd+[", "navigation.back"),
        ("Ctrl+Tab", "tab.next"),
        ("F3", "note.find-next"),
    ] {
        assert_eq!(keymap.command(&chord(text)), Some(command), "{text}");
    }
    // Ctrl is left free, and Cmd+H to the system, which hides the window.
    for free in ["Ctrl+S", "Ctrl+A", "Ctrl+E", "Cmd+H"] {
        assert_eq!(keymap.command(&chord(free)), None, "{free}");
    }
}

#[test]
fn a_keymap_starts_from_the_preset_it_is_handed_unless_the_config_names_one() {
    let mut unnamed = KeymapSettings::default();
    unnamed.start_from(MACOS_PRESET);
    assert_eq!(unnamed.preset.as_deref(), Some(MACOS_PRESET));
    let (keymap_of_unnamed, _) = keymap(&unnamed, |_| true);
    assert_eq!(
        keymap_of_unnamed.command(&chord("Cmd+S")),
        Some("note.save")
    );

    let mut named: KeymapSettings = toml::from_str("preset = \"pothi\"").unwrap();
    named.start_from(MACOS_PRESET);
    assert_eq!(named.preset.as_deref(), Some(DEFAULT_PRESET));
    assert!([DEFAULT_PRESET, MACOS_PRESET].contains(&SYSTEM_PRESET));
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
    assert_eq!(settings.preset, None);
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
            "\"Hyper+S\" for \"note.save\" is not a shortcut: \"Hyper\" is not a modifier (Ctrl, Alt, Shift, Super or Cmd)",
            "A for \"note.save\" is not a shortcut: hold Ctrl, Alt, or Super (Cmd on a Mac), or use a function key or Tab",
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
