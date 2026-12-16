// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `encrypted_folder.rs`, on temporary folders. As its child
//! module they reach its private items.

use super::*;
#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt, symlink};
use tempfile::TempDir;

fn password(text: &str) -> Password {
    Password::new(text.to_owned())
}

/// A new vault folder in a temporary folder, locked under "correct horse"
/// with next to no stretching.
fn vault() -> (TempDir, Unlocked, RecoveryKey) {
    let home = TempDir::new().unwrap();
    let (unlocked, recovery) = create(
        &home.path().join("vault"),
        &password("correct horse"),
        Stretching::Minimal,
    )
    .unwrap();
    (home, unlocked, recovery)
}

#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    fs::symlink_metadata(path).unwrap().permissions().mode() & 0o777
}

/// The encryption failure inside `result`.
fn reason<T: std::fmt::Debug>(result: Result<T, VaultError>) -> EncryptionError {
    match result {
        Err(VaultError::Encryption { source, .. }) => source,
        other => panic!("{other:?}"),
    }
}

#[cfg(unix)]
#[test]
fn a_new_vault_is_a_private_folder_of_locked_keys_and_no_entries() {
    let (home, unlocked, _) = vault();
    let root = home.path().join("vault");
    assert!(holds_a_vault(&root));
    assert!(!holds_a_vault(home.path()));
    assert_eq!(unlocked.folder, fs::canonicalize(&root).unwrap());
    assert_eq!(unlocked.files, unlocked.folder.join("files"));
    assert_eq!(fs::read_dir(&unlocked.files).unwrap().count(), 0);
    assert_eq!(mode(&root), 0o700);
    assert_eq!(mode(&root.join("files")), 0o700);
    let mut entries: Vec<String> = fs::read_dir(&root)
        .unwrap()
        .map(|item| item.unwrap().file_name().into_string().unwrap())
        .collect();
    entries.sort();
    assert_eq!(
        entries,
        ["files", "vault-key.age", "vault-key.recovery.age"]
    );
    for file in ["vault-key.age", "vault-key.recovery.age"] {
        assert_eq!(mode(&root.join(file)), 0o600, "{file}");
        let bytes = fs::read(root.join(file)).unwrap();
        assert!(bytes.starts_with(b"age-encryption.org/v1\n"), "{file}");
    }
    assert_eq!(format!("{unlocked:?}").matches("VaultKey(..)").count(), 1);
}

#[test]
fn a_vault_is_made_only_in_an_empty_or_new_folder() {
    let home = TempDir::new().unwrap();
    let make = |folder: &Path| create(folder, &password("pw"), Stretching::Minimal);

    let empty = home.path().join("empty");
    fs::create_dir(&empty).unwrap();
    make(&empty).unwrap();

    let notes = home.path().join("notes");
    fs::create_dir(&notes).unwrap();
    fs::write(notes.join("Plan.md"), "plan").unwrap();
    assert!(matches!(make(&notes), Err(VaultError::NotEmpty(_))));
    assert_eq!(fs::read_dir(&notes).unwrap().count(), 1, "nothing is added");
    // A vault is not made twice.
    assert!(matches!(make(&empty), Err(VaultError::NotEmpty(_))));

    let file = home.path().join("file");
    fs::write(&file, "").unwrap();
    assert!(matches!(make(&file), Err(VaultError::NotAFolder(_))));
    assert!(
        make(&home.path().join("no/parent"))
            .unwrap_err()
            .is_not_found()
    );
}

#[cfg(unix)]
#[test]
fn a_folder_is_checked_for_a_new_vault_without_being_touched() {
    let home = TempDir::new().unwrap();
    let missing = home.path().join("missing");
    ensure_free(&missing).unwrap();
    assert!(!missing.exists(), "the check makes nothing");

    let empty = home.path().join("empty");
    fs::create_dir(&empty).unwrap();
    ensure_free(&empty).unwrap();

    create(&empty, &password("pw"), Stretching::Minimal).unwrap();
    let held = ensure_free(&empty);
    assert!(matches!(held, Err(VaultError::NotEmpty(_))), "a vault");
    fs::write(missing.with_extension("md"), "plan").unwrap();
    let file = ensure_free(&missing.with_extension("md"));
    assert!(matches!(file, Err(VaultError::NotAFolder(_))));

    // A folder that can't be read is reported, never taken for empty.
    let closed = home.path().join("closed");
    fs::create_dir(&closed).unwrap();
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
    let unread = ensure_free(&closed);
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(matches!(unread, Err(VaultError::Io { .. })), "{unread:?}");
}

#[test]
fn the_password_unlocks_the_vault_and_a_wrong_one_is_told_apart() {
    let (home, made, _) = vault();
    let root = home.path().join("vault");
    let sealed = made.key.seal("Plan.md", b"plan").unwrap();
    drop(made);

    let unlocked = unlock(&root, &password("correct horse")).unwrap();
    assert_eq!(unlocked.key.open(&sealed).unwrap().contents, b"plan");
    assert_eq!(unlocked.files, unlocked.folder.join("files"));

    let wrong = unlock(&root, &password("battery staple")).unwrap_err();
    assert!(wrong.is_wrong_password());
    assert_eq!(wrong.to_string(), "vault-key.age: the password is wrong");
    let missing = unlock(home.path(), &password("correct horse")).unwrap_err();
    assert!(missing.is_not_found() && !missing.is_wrong_password());
    assert!(matches!(
        unlock(&root.join("vault-key.age"), &password("pw")),
        Err(VaultError::NotAFolder(_))
    ));
}

#[cfg(unix)]
#[test]
fn the_recovery_key_unlocks_the_vault_and_gives_it_a_new_password() {
    let (home, made, recovery) = vault();
    let root = home.path().join("vault");
    let sealed = made.key.seal("Plan.md", b"plan").unwrap();
    drop(made);

    let typed = RecoveryKey::read(&recovery.written()).unwrap();
    let recovered = recover(&root, &typed).unwrap();
    assert_eq!(recovered.key.open(&sealed).unwrap().contents, b"plan");
    assert_eq!(
        reason(recover(&root, &RecoveryKey::generate())),
        EncryptionError::WrongRecoveryKey
    );

    set_password(
        &recovered.folder,
        &recovered.key,
        &password("new words"),
        Stretching::Minimal,
    )
    .unwrap();
    assert_eq!(mode(&root.join("vault-key.age")), 0o600);
    assert!(
        unlock(&root, &password("correct horse"))
            .unwrap_err()
            .is_wrong_password()
    );
    let unlocked = unlock(&root, &password("new words")).unwrap();
    assert_eq!(unlocked.key.open(&sealed).unwrap().name, "Plan.md");
    // The recovery key still works: the key itself never changed.
    recover(&root, &typed).unwrap();
}

#[cfg(unix)]
#[test]
fn a_password_is_set_only_where_the_vault_was_opened() {
    let (home, made, _) = vault();
    let elsewhere = home.path().join("elsewhere");
    fs::rename(&made.folder, &elsewhere).unwrap();
    let set = |folder: &Path| set_password(folder, &made.key, &password("pw"), Stretching::Minimal);

    assert!(set(&made.folder).unwrap_err().is_not_found());
    symlink(&elsewhere, &made.folder).unwrap();
    assert!(matches!(
        set(&made.folder),
        Err(VaultError::OutsideVault(_))
    ));
    // A folder that takes no new file leaves the key file as it was.
    let key_file = fs::read(elsewhere.join("vault-key.age")).unwrap();
    let real = fs::canonicalize(&elsewhere).unwrap();
    fs::set_permissions(&real, fs::Permissions::from_mode(0o500)).unwrap();
    let refused = set(&real);
    fs::set_permissions(&real, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(matches!(refused, Err(VaultError::Io { .. })), "{refused:?}");
    assert_eq!(fs::read(elsewhere.join("vault-key.age")).unwrap(), key_file);
}

#[cfg(unix)]
#[test]
fn a_key_file_that_is_no_key_file_is_refused() {
    let (home, _, recovery) = vault();
    let root = home.path().join("vault");
    let key_file = root.join("vault-key.age");
    let locked = fs::read(&key_file).unwrap();
    let unlock = || unlock(&root, &password("correct horse"));

    fs::write(&key_file, vec![b'a'; 64 * 1024 + 1]).unwrap();
    assert!(matches!(unlock(), Err(VaultError::TooLarge(_))));
    fs::write(&key_file, "# a note").unwrap();
    assert_eq!(reason(unlock()), EncryptionError::Damaged);
    fs::remove_file(&key_file).unwrap();
    fs::create_dir(&key_file).unwrap();
    assert!(matches!(unlock(), Err(VaultError::NotAFile(_))));
    fs::remove_dir(&key_file).unwrap();
    fs::write(home.path().join("key"), &locked).unwrap();
    symlink(home.path().join("key"), &key_file).unwrap();
    assert!(matches!(unlock(), Err(VaultError::Symlink(_))));
    assert!(!holds_a_vault(&root), "a linked key file marks no vault");

    fs::remove_file(root.join("vault-key.recovery.age")).unwrap();
    assert!(recover(&root, &recovery).unwrap_err().is_not_found());
}

#[cfg(unix)]
#[test]
fn a_files_folder_that_is_no_folder_is_refused() {
    let (home, _, _) = vault();
    let root = home.path().join("vault");
    let files = root.join("files");
    let unlock = || unlock(&root, &password("correct horse"));

    fs::remove_dir(&files).unwrap();
    assert!(unlock().unwrap_err().is_not_found());
    fs::write(&files, "").unwrap();
    assert!(matches!(unlock(), Err(VaultError::NotAFolder(_))));
    fs::remove_file(&files).unwrap();
    symlink(home.path(), &files).unwrap();
    assert!(matches!(unlock(), Err(VaultError::Symlink(_))));
}

#[cfg(unix)]
#[test]
fn a_folder_the_system_refuses_is_reported_by_name() {
    let home = TempDir::new().unwrap();
    let make = |folder: &Path| create(folder, &password("pw"), Stretching::Minimal);
    let set_mode = |path: &Path, mode: u32| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    };

    // A folder that can't be listed, and one that takes no new entry.
    let closed = home.path().join("closed");
    fs::create_dir(&closed).unwrap();
    set_mode(&closed, 0o300);
    let unlisted = make(&closed);
    set_mode(&closed, 0o500);
    let unwritable = make(&closed);
    set_mode(&closed, 0o700);
    assert!(
        matches!(unlisted, Err(VaultError::Io { .. })),
        "{unlisted:?}"
    );
    assert!(
        matches!(&unwritable, Err(VaultError::Io { path, .. }) if path == "files"),
        "{unwritable:?}"
    );
    assert_eq!(fs::read_dir(&closed).unwrap().count(), 0);

    // A key file that can't be read.
    let (vault_home, _, _) = vault();
    let key_file = vault_home.path().join("vault/vault-key.age");
    set_mode(&key_file, 0o000);
    let unread = unlock(&vault_home.path().join("vault"), &password("correct horse"));
    set_mode(&key_file, 0o600);
    assert!(
        matches!(&unread, Err(VaultError::Io { path, .. }) if path == "vault-key.age"),
        "{unread:?}"
    );
}
