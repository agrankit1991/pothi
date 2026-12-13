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
