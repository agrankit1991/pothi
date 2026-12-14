// SPDX-License-Identifier: MIT OR Apache-2.0
//! Unit tests for `config_change.rs`.

use super::*;
use crate::config_file::Config;

const WRITTEN_BY_HAND: &str = r#"# My Pothi settings.

[keymap]
preset = "pothi"   # the only one so far

[keymap.commands]
# Save with the left hand.
"note.save" = ["Ctrl+S", "Ctrl+Shift+S"]
"editor.redo" = []

[encrypted_vaults]
lock_after_minutes = 5 # short, on purpose

[later]
unknown = true
"#;

fn shortcuts(command: &str, chords: &[&str]) -> ConfigChange {
    ConfigChange::Shortcuts {
        command: command.to_owned(),
        chords: chords.iter().map(|chord| (*chord).to_owned()).collect(),
    }
}

fn preset(command: &str) -> ConfigChange {
    ConfigChange::PresetShortcuts {
        command: command.to_owned(),
    }
}

fn read(text: &str) -> Config {
    toml::from_str(text).unwrap()
}

#[test]
fn a_changed_value_keeps_every_comment_and_every_other_line() {
    let text = changed(WRITTEN_BY_HAND, &ConfigChange::LockAfterMinutes(30)).unwrap();
    assert_eq!(
        text,
        WRITTEN_BY_HAND.replace(
            "lock_after_minutes = 5 # short, on purpose",
            "lock_after_minutes = 30 # short, on purpose"
        )
    );
    assert_eq!(read(&text).encrypted_vaults.lock_after_minutes, Some(30));
}

#[test]
fn a_changed_shortcut_replaces_its_own_entry_alone() {
    let text = changed(WRITTEN_BY_HAND, &shortcuts("note.save", &["Ctrl+Alt+S"])).unwrap();
    assert_eq!(
        text,
        WRITTEN_BY_HAND.replace(
            r#""note.save" = ["Ctrl+S", "Ctrl+Shift+S"]"#,
            r#""note.save" = ["Ctrl+Alt+S"]"#
        )
    );
}

#[test]
fn a_new_shortcut_joins_the_section_that_is_there() {
    let text = changed(WRITTEN_BY_HAND, &shortcuts("note.new", &["Ctrl+Alt+N"])).unwrap();
    assert_eq!(
        text,
        WRITTEN_BY_HAND.replace(
            "\"editor.redo\" = []\n",
            "\"editor.redo\" = []\n\"note.new\" = [\"Ctrl+Alt+N\"]\n"
        )
    );
    // An empty list is a setting too: the command on no chord.
    let none = changed(WRITTEN_BY_HAND, &shortcuts("note.new", &[])).unwrap();
    assert_eq!(
        read(&none).keymap.commands["note.new"],
        Vec::<String>::new()
    );
}

#[test]
fn a_setting_whose_section_is_missing_gets_its_section() {
    let text = changed(WRITTEN_BY_HAND, &ConfigChange::TextSize(18)).unwrap();
    assert!(text.starts_with(WRITTEN_BY_HAND), "{text}");
    assert_eq!(
        &text[WRITTEN_BY_HAND.len()..],
        "\n[editor]\ntext_size = 18\n"
    );
    assert_eq!(read(&text).editor.text_size, Some(18));
}

#[test]
fn an_empty_file_gets_the_one_setting() {
    assert_eq!(
        changed("", &ConfigChange::TextSize(20)).unwrap(),
        "[editor]\ntext_size = 20\n"
    );
    // A new `[keymap.commands]` comes without an empty `[keymap]`.
    assert_eq!(
        changed("", &shortcuts("note.save", &["Ctrl+Alt+S"])).unwrap(),
        "[keymap.commands]\n\"note.save\" = [\"Ctrl+Alt+S\"]\n"
    );
    assert_eq!(
        changed("", &ConfigChange::LockAfterMinutes(60)).unwrap(),
        "[encrypted_vaults]\nlock_after_minutes = 60\n"
    );
}

#[test]
fn going_back_to_the_presets_shortcuts_removes_the_entry() {
    let text = changed(WRITTEN_BY_HAND, &preset("editor.redo")).unwrap();
    assert_eq!(text, WRITTEN_BY_HAND.replace("\"editor.redo\" = []\n", ""));
    // Nothing to remove changes nothing, and makes no section.
    assert_eq!(
        changed(WRITTEN_BY_HAND, &preset("note.new")).unwrap(),
        WRITTEN_BY_HAND
    );
    assert_eq!(changed("", &preset("note.new")).unwrap(), "");
    let only_a_preset = "[keymap]\npreset = \"pothi\"\n";
    assert_eq!(
        changed(only_a_preset, &preset("note.new")).unwrap(),
        only_a_preset
    );
}

#[test]
fn a_value_that_was_a_table_is_replaced_by_the_setting() {
    // Not what the file should hold, and the setting still lands.
    let text = changed("[editor.text_size]\nx = 1\n", &ConfigChange::TextSize(18)).unwrap();
    assert_eq!(read(&text).editor.text_size, Some(18));
}

#[test]
fn an_inline_table_takes_the_setting_too() {
    assert_eq!(
        changed("editor = { text_size = 14 }\n", &ConfigChange::TextSize(18)).unwrap(),
        "editor = { text_size = 18 }\n"
    );
}

#[test]
fn a_file_that_is_not_toml_is_left_to_the_user() {
    let error = changed("[keymap\npreset = 3", &ConfigChange::TextSize(18)).unwrap_err();
    assert!(matches!(error, ConfigChangeError::Syntax(_)));
    assert!(error.to_string().contains("line 1"), "{error}");
}

#[test]
fn a_section_that_is_not_a_table_is_left_to_the_user() {
    assert_eq!(
        changed("editor = 3\n", &ConfigChange::TextSize(18)),
        Err(ConfigChangeError::NotATable("editor"))
    );
    assert_eq!(
        changed("keymap = \"x\"\n", &shortcuts("note.save", &["Ctrl+S"])),
        Err(ConfigChangeError::NotATable("keymap"))
    );
    assert_eq!(
        changed("[keymap]\ncommands = 1\n", &shortcuts("note.save", &[])),
        Err(ConfigChangeError::NotATable("commands"))
    );
    assert_eq!(
        changed("[keymap]\ncommands = 1\n", &preset("note.save")),
        Err(ConfigChangeError::NotATable("commands"))
    );
    assert_eq!(
        ConfigChangeError::NotATable("editor").to_string(),
        "`editor` is not a table"
    );
}
