// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `vault.rs`. As its child module they reach its
//! private items.

use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};
use tempfile::TempDir;

/// A vault in a fresh temporary folder, removed when the test ends.
fn vault() -> (TempDir, Vault) {
    let folder = TempDir::new().unwrap();
    let vault = Vault::open(folder.path()).unwrap();
    (folder, vault)
}

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

fn put(vault: &Vault, relative: &str, text: &str) {
    let file = vault.root().join(relative);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn on_disk(vault: &Vault, relative: &str) -> String {
    fs::read_to_string(vault.root().join(relative)).unwrap()
}

/// Files whose names mark them as Pothi's temporary files.
fn leftovers(vault: &Vault) -> Vec<String> {
    fs::read_dir(vault.root())
        .unwrap()
        .flatten()
        .map(|item| item.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".pothi-tmp"))
        .collect()
}

#[test]
fn a_vault_opens_on_a_folder_only() {
    let (folder, vault) = vault();
    assert_eq!(vault.root(), fs::canonicalize(folder.path()).unwrap());

    let missing = Vault::open(&folder.path().join("missing")).unwrap_err();
    assert!(matches!(missing, VaultError::Io { .. }), "{missing}");

    put(&vault, "note.md", "x");
    let file = Vault::open(&folder.path().join("note.md")).unwrap_err();
    assert!(matches!(file, VaultError::NotAFolder(_)), "{file}");
}

#[test]
fn scanning_lists_folders_and_notes_and_leaves_out_the_rest() {
    let (outside, other) = vault();
    put(&other, "secret.md", "x");
    let (_folder, vault) = vault();
    put(&vault, "plan.md", "");
    put(&vault, "projects/archive/old.md", "");
    put(&vault, "projects/image.png", "");
    put(&vault, ".obsidian/workspace.md", "");
    put(&vault, ".hidden.md", "");
    fs::create_dir(vault.root().join("empty")).unwrap();
    symlink(outside.path(), vault.root().join("linked-folder")).unwrap();
    symlink(
        outside.path().join("secret.md"),
        vault.root().join("linked.md"),
    )
    .unwrap();

    let tree = vault.scan().unwrap();
    let listed: Vec<(&str, EntryKind)> = tree
        .entries()
        .iter()
        .map(|entry| (entry.path.as_str(), entry.kind))
        .collect();
    assert_eq!(
        listed,
        [
            ("empty", EntryKind::Folder),
            ("projects", EntryKind::Folder),
            ("projects/archive", EntryKind::Folder),
            ("projects/archive/old.md", EntryKind::Note),
            ("plan.md", EntryKind::Note),
        ]
    );
}

#[test]
fn an_unreadable_subfolder_is_left_out_with_its_contents() {
    let (_folder, vault) = vault();
    put(&vault, "locked/inside.md", "");
    put(&vault, "open.md", "");
    let locked = vault.root().join("locked");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let tree = vault.scan();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    let tree = tree.unwrap();
    assert_eq!(tree.kind_of(&path("locked")), Some(EntryKind::Folder));
    assert_eq!(tree.kind_of(&path("open.md")), Some(EntryKind::Note));
    // Root can read anything, so the contents only vanish for others.
    if tree.kind_of(&path("locked/inside.md")).is_some() {
        assert!(fs::read_dir(&locked).is_ok());
    }
}

#[test]
fn a_vault_that_vanished_fails_to_scan() {
    let (folder, vault) = vault();
    drop(folder);
    assert!(matches!(vault.scan(), Err(VaultError::Io { .. })));
}

#[test]
fn reading_returns_the_text_and_refuses_what_is_not_a_note_inside() {
    let (outside, other) = vault();
    put(&other, "secret.md", "secret");
    let (_folder, vault) = vault();
    put(&vault, "notes/plan.md", "# Plan\n");
    let note = vault.read(&path("notes/plan.md")).unwrap();
    assert_eq!(note.text, "# Plan\n");
    assert_eq!(note.version, Version::of(b"# Plan\n"));

    fs::write(vault.root().join("binary.md"), [0xff, 0xfe]).unwrap();
    assert!(matches!(
        vault.read(&path("binary.md")),
        Err(VaultError::NotText(_))
    ));
    assert!(matches!(
        vault.read(&path("missing.md")),
        Err(VaultError::Io { .. })
    ));

    symlink(
        outside.path().join("secret.md"),
        vault.root().join("escape.md"),
    )
    .unwrap();
    let escape = vault.read(&path("escape.md")).unwrap_err();
    assert!(matches!(escape, VaultError::OutsideVault(_)), "{escape}");
    assert_eq!(escape.to_string(), "escape.md leads outside the vault");
}

#[test]
fn writing_replaces_the_note_and_keeps_its_permissions() {
    let (_folder, vault) = vault();
    put(&vault, "plan.md", "old");
    let file = vault.root().join("plan.md");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();

    let read = vault.read(&path("plan.md")).unwrap();
    let version = vault
        .write(&path("plan.md"), "new text", read.version)
        .unwrap();

    assert_eq!(on_disk(&vault, "plan.md"), "new text");
    assert_eq!(vault.read(&path("plan.md")).unwrap().version, version);
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o640
    );
    assert_eq!(leftovers(&vault), Vec::<String>::new());

    // The returned version is what the next save expects.
    vault.write(&path("plan.md"), "newer", version).unwrap();
    assert_eq!(on_disk(&vault, "plan.md"), "newer");
}

#[test]
fn a_note_changed_or_deleted_on_disk_is_not_overwritten_unasked() {
    let (_folder, vault) = vault();
    put(&vault, "plan.md", "mine");
    let read = vault.read(&path("plan.md")).unwrap();

    put(&vault, "plan.md", "theirs");
    let changed = vault
        .write(&path("plan.md"), "my edit", read.version)
        .unwrap_err();
    assert!(matches!(changed, VaultError::Changed(_)), "{changed}");
    assert_eq!(on_disk(&vault, "plan.md"), "theirs");

    fs::remove_file(vault.root().join("plan.md")).unwrap();
    let deleted = vault
        .write(&path("plan.md"), "my edit", read.version)
        .unwrap_err();
    assert!(matches!(deleted, VaultError::Deleted(_)), "{deleted}");
    assert!(!vault.root().join("plan.md").exists());

    // Overwriting is the user's explicit choice, and recreates the note
    // readable by its owner only.
    vault.overwrite(&path("plan.md"), "my edit").unwrap();
    assert_eq!(on_disk(&vault, "plan.md"), "my edit");
    let mode = fs::metadata(vault.root().join("plan.md"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn writing_never_goes_through_a_link_or_out_of_the_vault() {
    let (outside, other) = vault();
    put(&other, "secret.md", "secret");
    let (_folder, vault) = vault();

    symlink(
        outside.path().join("secret.md"),
        vault.root().join("linked.md"),
    )
    .unwrap();
    let linked = vault.overwrite(&path("linked.md"), "x").unwrap_err();
    assert!(matches!(linked, VaultError::Symlink(_)), "{linked}");

    symlink(outside.path(), vault.root().join("away")).unwrap();
    let away = vault.overwrite(&path("away/new.md"), "x").unwrap_err();
    assert!(matches!(away, VaultError::OutsideVault(_)), "{away}");

    assert_eq!(on_disk(&other, "secret.md"), "secret");
    assert!(!outside.path().join("new.md").exists());
}

#[test]
fn writing_into_a_missing_folder_or_over_a_folder_fails() {
    let (_folder, vault) = vault();
    let missing = vault.overwrite(&path("missing/plan.md"), "x").unwrap_err();
    assert!(matches!(missing, VaultError::Io { .. }), "{missing}");

    fs::create_dir(vault.root().join("folder.md")).unwrap();
    let folder = vault.overwrite(&path("folder.md"), "x").unwrap_err();
    assert!(matches!(folder, VaultError::NotAFile(_)), "{folder}");
    assert!(matches!(
        vault.read(&path("folder.md")),
        Err(VaultError::NotAFile(_))
    ));
    assert_eq!(leftovers(&vault), Vec::<String>::new());
}

#[test]
fn an_unreadable_note_fails_the_change_check() {
    let (_folder, vault) = vault();
    put(&vault, "plan.md", "x");
    let read = vault.read(&path("plan.md")).unwrap();
    let file = vault.root().join("plan.md");
    // Writable but not readable: the change check can't read it.
    fs::set_permissions(&file, fs::Permissions::from_mode(0o200)).unwrap();
    let result = vault.write(&path("plan.md"), "y", read.version);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    // Root reads anything, so the check passes there and the write lands.
    match result {
        Err(error) => assert!(matches!(error, VaultError::Io { .. }), "{error}"),
        Ok(_) => assert_eq!(on_disk(&vault, "plan.md"), "y"),
    }
    assert_eq!(leftovers(&vault), Vec::<String>::new());
}

#[test]
fn a_note_in_a_folder_that_cannot_be_searched_reports_an_io_error() {
    let (_folder, vault) = vault();
    put(&vault, "locked/plan.md", "x");
    let locked = vault.root().join("locked");
    // Readable and writable but not searchable: the note's metadata
    // can't be read, which must not pass for "deleted".
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o600)).unwrap();
    let result = vault.overwrite(&path("locked/plan.md"), "y");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    // Root searches any folder, so the write lands there.
    match result {
        Err(error) => assert!(matches!(error, VaultError::Io { .. }), "{error}"),
        Ok(_) => assert_eq!(on_disk(&vault, "locked/plan.md"), "y"),
    }
}

#[test]
fn a_read_only_note_is_left_alone() {
    let (_folder, vault) = vault();
    put(&vault, "plan.md", "keep");
    let read = vault.read(&path("plan.md")).unwrap();
    let file = vault.root().join("plan.md");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o444)).unwrap();
    let refused = vault
        .write(&path("plan.md"), "new", read.version)
        .unwrap_err();
    assert!(matches!(refused, VaultError::ReadOnly(_)), "{refused}");
    assert_eq!(refused.to_string(), "plan.md is read-only");
    let refused = vault.overwrite(&path("plan.md"), "new").unwrap_err();
    assert!(matches!(refused, VaultError::ReadOnly(_)), "{refused}");
    assert_eq!(on_disk(&vault, "plan.md"), "keep");
    assert_eq!(leftovers(&vault), Vec::<String>::new());
}

#[test]
fn a_pipe_named_like_a_note_is_refused_rather_than_read_forever() {
    let (_folder, vault) = vault();
    let made = std::process::Command::new("mkfifo")
        .arg(vault.root().join("pipe.md"))
        .status();
    if !made.is_ok_and(|status| status.success()) {
        return; // No mkfifo on this system; the folder case covers the check.
    }
    assert!(matches!(
        vault.read(&path("pipe.md")),
        Err(VaultError::NotAFile(_))
    ));
    assert!(matches!(
        vault.overwrite(&path("pipe.md"), "x"),
        Err(VaultError::NotAFile(_))
    ));
}

#[test]
fn a_vault_folder_replaced_by_a_link_is_not_written_through() {
    let (outside, _other) = vault();
    let (folder, vault) = vault();
    put(&vault, "sub/a.md", "");
    let moved = folder.path().with_extension("moved");
    fs::rename(vault.root(), &moved).unwrap();
    symlink(outside.path(), vault.root()).unwrap();

    let top = vault.overwrite(&path("top.md"), "x").unwrap_err();
    assert!(matches!(top, VaultError::OutsideVault(_)), "{top}");
    let nested = vault.overwrite(&path("sub/a.md"), "x").unwrap_err();
    assert!(!matches!(nested, VaultError::Changed(_)), "{nested}");
    assert!(!outside.path().join("top.md").exists());
    fs::remove_dir_all(moved).unwrap();
}

/// Desktops often limit a program to 1,024 open files. Scanning keeps
/// one folder open at a time, so a vault with more folders than that
/// still lists every note. (Run under `ulimit -n 256` to see the limit
/// bite on code that holds folders open.)
#[test]
fn a_vault_with_many_folders_lists_every_note() {
    let (_folder, vault) = vault();
    for index in 0..600 {
        put(&vault, &format!("f{index}/note.md"), "");
    }
    let notes = vault
        .scan()
        .unwrap()
        .entries()
        .iter()
        .filter(|entry| entry.kind == EntryKind::Note)
        .count();
    assert_eq!(notes, 600);
}

#[test]
fn locating_turns_a_file_inside_the_vault_into_its_vault_path() {
    let (outside, other) = vault();
    put(&other, "elsewhere.md", "");
    let (_folder, vault) = vault();
    put(&vault, "notes/plan.md", "");
    assert_eq!(
        vault.locate(&vault.root().join("notes/plan.md")),
        Some(path("notes/plan.md"))
    );
    assert_eq!(vault.locate(&outside.path().join("elsewhere.md")), None);
    assert_eq!(vault.locate(&vault.root().join("missing.md")), None);
    assert_eq!(vault.locate(vault.root()), None);
}
