// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `config_file.rs`. As its child module they reach its
//! private items.

use super::*;
use std::fs;

#[test]
fn the_config_file_is_pothis_own() {
    assert!(path().is_some_and(|path| path.ends_with("pothi/config.toml")));
}

#[test]
fn no_file_means_the_defaults() {
    let folder = tempfile::tempdir().unwrap();
    assert_eq!(
        load(Some(&folder.path().join("config.toml"))),
        (Config::default(), None)
    );
    assert_eq!(load(None), (Config::default(), None));
}

#[test]
fn the_keymap_section_reads_and_unknown_sections_are_passed_over() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("config.toml");
    fs::write(
        &file,
        r#"
        [keymap.commands]
        "note.save" = ["Ctrl+Shift+S"]

        [appearance]
        theme = "later"
        "#,
    )
    .unwrap();
    let (config, problem) = load(Some(&file));
    assert_eq!(problem, None);
    assert_eq!(config.keymap.preset, pothi_keymap::DEFAULT_PRESET);
    assert_eq!(config.keymap.commands["note.save"], ["Ctrl+Shift+S"]);
    assert_eq!(config.encrypted_vaults.lock_after_minutes, None);
}

#[test]
fn the_encrypted_vaults_section_reads() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("config.toml");
    fs::write(&file, "[encrypted_vaults]\nlock_after_minutes = 5\n").unwrap();
    let (config, problem) = load(Some(&file));
    assert_eq!(problem, None);
    assert_eq!(config.encrypted_vaults.lock_after_minutes, Some(5));
}

#[test]
fn a_file_that_doesnt_parse_or_read_leaves_the_defaults_and_says_why() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("config.toml");
    fs::write(&file, "[keymap\n").unwrap();
    let (config, problem) = load(Some(&file));
    assert_eq!(config, Config::default());
    let problem = problem.unwrap();
    assert!(
        problem.starts_with(&file.display().to_string()),
        "{problem}"
    );
    assert!(problem.contains("line 1"), "{problem}");
    let (config, problem) = load(Some(folder.path()));
    assert_eq!(config, Config::default());
    assert!(problem.is_some(), "a folder is no file");
}

#[test]
fn the_editor_section_reads() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("config.toml");
    fs::write(&file, "[editor]\ntext_size = 18\n").unwrap();
    let (config, problem) = load(Some(&file));
    assert_eq!(problem, None);
    assert_eq!(config.editor.text_size, Some(18));
}

#[test]
fn a_change_makes_the_file_and_its_folder_when_there_is_none() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("pothi").join("config.toml");
    let config = change(&file, &ConfigChange::TextSize(18)).unwrap();
    assert_eq!(config.editor.text_size, Some(18));
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "[editor]\ntext_size = 18\n"
    );
    assert_eq!(load(Some(&file)), (config, None));
    // Nothing is left beside the file.
    assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 1);
}

#[test]
fn a_change_keeps_what_was_written_by_hand_since_the_start() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("config.toml");
    fs::write(&file, "# mine\n[editor]\ntext_size = 14 # small\n").unwrap();
    let config = change(&file, &ConfigChange::LockAfterMinutes(30)).unwrap();
    assert_eq!(config.editor.text_size, Some(14));
    assert_eq!(config.encrypted_vaults.lock_after_minutes, Some(30));
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "# mine\n[editor]\ntext_size = 14 # small\n\n[encrypted_vaults]\nlock_after_minutes = 30\n"
    );
}

#[test]
fn a_file_that_cant_be_changed_is_left_as_it_is_and_the_reason_names_it() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("config.toml");
    // Not TOML.
    fs::write(&file, "[editor\n").unwrap();
    let problem = change(&file, &ConfigChange::TextSize(18)).unwrap_err();
    assert!(
        problem.starts_with(&file.display().to_string()),
        "{problem}"
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "[editor\n");
    // TOML, with a value the settings can't hold.
    fs::write(&file, "[keymap]\npreset = 3\n").unwrap();
    let problem = change(&file, &ConfigChange::TextSize(18)).unwrap_err();
    assert!(problem.contains("preset"), "{problem}");
    assert_eq!(fs::read_to_string(&file).unwrap(), "[keymap]\npreset = 3\n");
    // A folder where the file should be can't be read as one.
    let problem = change(folder.path(), &ConfigChange::TextSize(18)).unwrap_err();
    assert!(
        problem.starts_with(&folder.path().display().to_string()),
        "{problem}"
    );
    // A file where the folder should be can't hold the config file.
    let under_a_file = file.join("config.toml");
    assert!(change(&under_a_file, &ConfigChange::TextSize(18)).is_err());
}
