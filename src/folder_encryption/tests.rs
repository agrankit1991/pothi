// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `folder_encryption.rs`, on temporary folders: where a
//! folder's encrypted vault goes, and which folders are refused.

use super::*;
use pothi_vault::{Password, Stretching};
use std::fs;
use tempfile::TempDir;

/// A temporary folder holding a folder `notes` with one note.
fn notes() -> (TempDir, PathBuf) {
    let home = TempDir::new().unwrap();
    let notes = fs::canonicalize(home.path()).unwrap().join("notes");
    fs::create_dir(&notes).unwrap();
    fs::write(notes.join("plan.md"), "plan").unwrap();
    (home, notes)
}

#[test]
fn the_vault_goes_beside_the_folder_under_the_first_free_name() {
    let (_home, notes) = notes();
    let beside = |name: &str| notes.parent().unwrap().join(name);
    let plan = FolderEncryption::of(&notes).unwrap();
    assert_eq!(plan.source, notes);
    assert_eq!(plan.vault, beside("notes-encrypted"));
    // Settling the place made nothing.
    assert!(!plan.vault.exists());

    // An empty folder of that name is free; one in use is passed over.
    fs::create_dir(beside("notes-encrypted")).unwrap();
    assert_eq!(
        FolderEncryption::of(&notes).unwrap().vault,
        beside("notes-encrypted")
    );
    fs::write(beside("notes-encrypted/kept.md"), "kept").unwrap();
    fs::write(beside("notes-encrypted-2"), "a file").unwrap();
    assert_eq!(
        FolderEncryption::of(&notes).unwrap().vault,
        beside("notes-encrypted-3")
    );
}

#[cfg(unix)]
#[test]
fn a_link_to_a_folder_is_encrypted_as_the_folder_it_names() {
    let (home, notes) = notes();
    let link = home.path().join("shortcut");
    std::os::unix::fs::symlink(&notes, &link).unwrap();
    let plan = FolderEncryption::of(&link).unwrap();
    assert_eq!(plan.source, notes);
    assert_eq!(plan.vault, notes.parent().unwrap().join("notes-encrypted"));
}

#[test]
fn what_is_no_folder_or_already_encrypted_is_refused() {
    let (home, notes) = notes();
    assert!(matches!(
        FolderEncryption::of(&notes.join("missing")),
        Err(Refusal::Unreadable(VaultError::Io { .. }))
    ));
    assert!(matches!(
        FolderEncryption::of(&notes.join("plan.md")),
        Err(Refusal::Unreadable(VaultError::NotAFolder(_)))
    ));
    let sealed = fs::canonicalize(home.path()).unwrap().join("sealed");
    Vault::create_encrypted(
        &sealed,
        &Password::new("correct horse".to_owned()),
        Stretching::Minimal,
    )
    .unwrap();
    assert!(
        matches!(FolderEncryption::of(&sealed), Err(Refusal::AlreadyEncrypted(folder)) if folder == sealed)
    );
}

#[test]
fn a_folder_with_no_place_beside_it_is_refused() {
    assert!(matches!(
        FolderEncryption::of(Path::new("/")),
        Err(Refusal::NoPlaceBeside(_))
    ));
    let (_home, notes) = notes();
    for number in 1..=NAMES_TRIED {
        let name = vault_name("notes".into(), number);
        fs::write(notes.parent().unwrap().join(name), "taken").unwrap();
    }
    assert!(
        matches!(FolderEncryption::of(&notes), Err(Refusal::NoPlaceBeside(folder)) if folder == notes)
    );
}
