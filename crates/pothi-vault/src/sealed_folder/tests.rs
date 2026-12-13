// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `sealed_folder.rs`, on temporary folders. As its child
//! module they reach its private items.

use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};
use tempfile::TempDir;

fn password(text: &str) -> Password {
    Password::new(text.to_owned())
}

/// A new vault in a temporary folder, locked under "correct horse" with
/// next to no stretching.
fn vault() -> (TempDir, SealedFolder, RecoveryKey) {
    let home = TempDir::new().unwrap();
    let (folder, recovery) = SealedFolder::create(
        &home.path().join("vault"),
        &password("correct horse"),
        Stretching::Minimal,
    )
    .unwrap();
    (home, folder, recovery)
}

fn mode(path: &Path) -> u32 {
    fs::symlink_metadata(path).unwrap().permissions().mode() & 0o777
}

/// The encryption failure inside `error`.
fn reason<T: std::fmt::Debug>(result: Result<T, VaultError>) -> EncryptionError {
    match result {
        Err(VaultError::Encryption { source, .. }) => source,
        other => panic!("{other:?}"),
    }
}

fn name(letters: &str) -> SealedName {
    SealedName::from_file_name(&format!("{letters}.age")).unwrap()
}

#[test]
fn a_new_vault_is_a_private_folder_of_locked_keys_and_no_files() {
    let (home, folder, _) = vault();
    let root = home.path().join("vault");
    assert!(SealedFolder::holds_a_vault(&root));
    assert!(!SealedFolder::holds_a_vault(home.path()));
    assert_eq!(folder.names().unwrap(), []);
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
    assert_eq!(format!("{folder:?}").matches("VaultKey(..)").count(), 1);
}

#[test]
fn a_vault_is_made_only_in_an_empty_or_new_folder() {
    let home = TempDir::new().unwrap();
    let make = |folder: &Path| SealedFolder::create(folder, &password("pw"), Stretching::Minimal);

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

#[test]
fn the_password_unlocks_the_vault_and_a_wrong_one_is_told_apart() {
    let (home, folder, _) = vault();
    let root = home.path().join("vault");
    let (added, _) = folder.add("Plan.md", b"plan").unwrap();
    drop(folder);

    let unlocked = SealedFolder::unlock(&root, &password("correct horse")).unwrap();
    assert_eq!(unlocked.read(&added).unwrap().0.contents, b"plan");

    let wrong = SealedFolder::unlock(&root, &password("battery staple")).unwrap_err();
    assert!(wrong.is_wrong_password());
    assert_eq!(wrong.to_string(), "vault-key.age: the password is wrong");
    let missing = SealedFolder::unlock(home.path(), &password("correct horse")).unwrap_err();
    assert!(missing.is_not_found() && !missing.is_wrong_password());
    assert!(matches!(
        SealedFolder::unlock(&root.join("vault-key.age"), &password("pw")),
        Err(VaultError::NotAFolder(_))
    ));
}

#[test]
fn the_recovery_key_unlocks_the_vault_and_gives_it_a_new_password() {
    let (home, folder, recovery) = vault();
    let root = home.path().join("vault");
    let (added, _) = folder.add("Plan.md", b"plan").unwrap();
    drop(folder);

    let typed = RecoveryKey::read(&recovery.written()).unwrap();
    let recovered = SealedFolder::recover(&root, &typed).unwrap();
    assert_eq!(recovered.read(&added).unwrap().0.contents, b"plan");
    assert_eq!(
        reason(SealedFolder::recover(&root, &RecoveryKey::generate())),
        EncryptionError::WrongRecoveryKey
    );

    recovered
        .set_password(&password("new words"), Stretching::Minimal)
        .unwrap();
    assert_eq!(mode(&root.join("vault-key.age")), 0o600);
    assert!(
        SealedFolder::unlock(&root, &password("correct horse"))
            .unwrap_err()
            .is_wrong_password()
    );
    let unlocked = SealedFolder::unlock(&root, &password("new words")).unwrap();
    assert_eq!(unlocked.read(&added).unwrap().0.path, "Plan.md");
    // The recovery key still works: the key itself never changed.
    SealedFolder::recover(&root, &typed).unwrap();
}

#[test]
fn a_file_is_added_under_a_random_name_that_tells_nothing() {
    let (home, folder, _) = vault();
    let files = home.path().join("vault/files");
    let (first, fingerprint) = folder.add("projects/Plan.md", b"# Plan").unwrap();
    let (second, _) = folder.add("projects/Plan.md", b"# Plan").unwrap();
    assert_ne!(first, second);
    for added in [&first, &second] {
        let letters = added.to_string();
        assert_eq!(letters.len(), 24);
        assert!(letters.bytes().all(|byte| byte.is_ascii_alphanumeric()));
        assert_eq!(mode(&files.join(format!("{letters}.age"))), 0o600);
    }
    let mut both = vec![first.clone(), second];
    both.sort();
    assert_eq!(folder.names().unwrap(), both);
    assert_eq!(
        fs::read_dir(&files).unwrap().count(),
        2,
        "no temporary file stays"
    );

    let (file, read) = folder.read(&first).unwrap();
    assert_eq!(
        (file.path.as_str(), file.contents.as_slice()),
        ("projects/Plan.md", &b"# Plan"[..])
    );
    assert_eq!(read, fingerprint);
    let on_disk = fs::read(files.join(format!("{first}.age"))).unwrap();
    assert!(!String::from_utf8_lossy(&on_disk).contains("Plan"));
}

#[test]
fn replacing_keeps_the_name_and_checks_what_is_on_disk() {
    let (home, folder, _) = vault();
    let files = home.path().join("vault/files");
    let (added, first) = folder.add("Plan.md", b"one").unwrap();

    let second = folder
        .replace(&added, "Plan.md", b"two", Some(first))
        .unwrap();
    assert_ne!(first, second);
    assert_eq!(folder.names().unwrap(), std::slice::from_ref(&added));
    let (file, read) = folder.read(&added).unwrap();
    assert_eq!((file.contents.as_slice(), read), (&b"two"[..], second));

    // The stale fingerprint writes nothing.
    assert!(matches!(
        folder.replace(&added, "Plan.md", b"three", Some(first)),
        Err(VaultError::Changed(letters)) if letters == added.to_string()
    ));
    assert_eq!(folder.read(&added).unwrap().0.contents, b"two");
    assert_eq!(
        fs::read_dir(&files).unwrap().count(),
        1,
        "no temporary file stays"
    );

    // A rename is a replace with the new path.
    let third = folder
        .replace(&added, "Old/Plan.md", b"two", Some(second))
        .unwrap();
    assert_eq!(folder.read(&added).unwrap().0.path, "Old/Plan.md");

    fs::remove_file(files.join(format!("{added}.age"))).unwrap();
    assert!(matches!(
        folder.replace(&added, "Plan.md", b"four", Some(third)),
        Err(VaultError::Deleted(_))
    ));
    assert_eq!(folder.names().unwrap(), []);
    // Unasked, it writes whatever is there, or nothing.
    folder.replace(&added, "Plan.md", b"four", None).unwrap();
    folder.replace(&added, "Plan.md", b"five", None).unwrap();
    assert_eq!(folder.read(&added).unwrap().0.contents, b"five");
}

#[test]
fn only_sealed_files_are_listed() {
    let (home, folder, _) = vault();
    let files = home.path().join("vault/files");
    let (added, _) = folder.add("Plan.md", b"plan").unwrap();
    for stray in [
        "notes.md",
        ".abc.pothi-tmp",
        "a b.age",
        ".age",
        "ab-cd.age",
        "abc.age.bak",
    ] {
        fs::write(files.join(stray), "").unwrap();
    }
    fs::create_dir(files.join("folder.age")).unwrap();
    symlink(files.join(format!("{added}.age")), files.join("link.age")).unwrap();
    assert_eq!(folder.names().unwrap(), [added]);
}

#[test]
fn links_and_things_that_are_no_files_are_refused() {
    let (home, folder, _) = vault();
    let files = home.path().join("vault/files");
    let (added, fingerprint) = folder.add("Plan.md", b"plan").unwrap();
    let outside = home.path().join("outside.age");
    fs::copy(files.join(format!("{added}.age")), &outside).unwrap();

    symlink(&outside, files.join("link.age")).unwrap();
    assert!(matches!(
        folder.read(&name("link")),
        Err(VaultError::Symlink(_))
    ));
    assert!(matches!(
        folder.replace(&name("link"), "Plan.md", b"x", None),
        Err(VaultError::Symlink(_))
    ));
    assert_eq!(folder.read(&added).unwrap().1, fingerprint);

    fs::create_dir(files.join("folder.age")).unwrap();
    assert!(matches!(
        folder.read(&name("folder")),
        Err(VaultError::NotAFile(_))
    ));
    assert!(folder.read(&name("missing")).unwrap_err().is_not_found());
}

#[test]
fn a_files_folder_or_vault_folder_turned_into_a_link_is_refused() {
    let (home, folder, _) = vault();
    let root = home.path().join("vault");
    let elsewhere = home.path().join("elsewhere");
    fs::rename(root.join("files"), &elsewhere).unwrap();

    assert!(folder.names().unwrap_err().is_not_found());
    fs::write(root.join("files"), "").unwrap();
    assert!(matches!(folder.names(), Err(VaultError::NotAFolder(_))));
    fs::remove_file(root.join("files")).unwrap();
    symlink(&elsewhere, root.join("files")).unwrap();
    assert!(matches!(folder.names(), Err(VaultError::Symlink(_))));
    assert!(matches!(
        folder.add("Plan.md", b"plan"),
        Err(VaultError::Symlink(_))
    ));
    assert_eq!(
        fs::read_dir(&elsewhere).unwrap().count(),
        0,
        "nothing is written through"
    );

    let moved = home.path().join("moved");
    fs::rename(&root, &moved).unwrap();
    assert!(folder.names().unwrap_err().is_not_found());
    symlink(&moved, &root).unwrap();
    assert!(matches!(folder.names(), Err(VaultError::OutsideVault(_))));
    assert!(matches!(
        folder.set_password(&password("pw"), Stretching::Minimal),
        Err(VaultError::OutsideVault(_))
    ));
}

/// Sets the permission bits of `path`.
fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

/// Whether `result` is an I/O failure that names `name` and is no missing
/// file.
fn refused<T: std::fmt::Debug>(result: Result<T, VaultError>, name: &str) -> bool {
    matches!(&result, Err(VaultError::Io { path, .. }) if path == name)
        && !result.unwrap_err().is_not_found()
}

#[test]
fn a_folder_or_file_the_system_refuses_is_reported_by_name() {
    let (home, folder, _) = vault();
    let root = home.path().join("vault");
    let files = root.join("files");
    let (added, fingerprint) = folder.add("Plan.md", b"plan").unwrap();
    let letters = added.to_string();

    // Nothing can be written into a read-only folder.
    set_mode(&files, 0o500);
    assert!(refused(folder.add("New.md", b"new"), "a new file"));
    assert!(refused(
        folder.replace(&added, "Plan.md", b"changed", Some(fingerprint)),
        &letters
    ));
    assert_eq!(folder.read(&added).unwrap().0.contents, b"plan");
    // Nor listed from an unreadable one.
    set_mode(&files, 0o300);
    assert!(refused(folder.names(), "files"));
    set_mode(&files, 0o700);

    // A sealed file that can't be opened.
    let sealed = files.join(format!("{letters}.age"));
    set_mode(&sealed, 0o000);
    assert!(refused(folder.read(&added), &letters));
    set_mode(&sealed, 0o600);

    set_mode(&root, 0o500);
    assert!(refused(
        folder.set_password(&password("new words"), Stretching::Minimal),
        "vault-key.age"
    ));
    set_mode(&root, 0o700);
    SealedFolder::unlock(&root, &password("correct horse")).unwrap();

    // A vault can't be made where its folder can't be written.
    let locked_away = home.path().join("locked-away");
    fs::create_dir(&locked_away).unwrap();
    set_mode(&locked_away, 0o500);
    let made = SealedFolder::create(&locked_away, &password("pw"), Stretching::Minimal);
    assert!(refused(made, "files"));
    set_mode(&locked_away, 0o700);
}

#[test]
fn a_file_of_another_vault_or_a_damaged_one_says_which() {
    let (home, folder, _) = vault();
    let files = home.path().join("vault/files");
    let (other_home, other, _) = vault();
    let (theirs, _) = other.add("Plan.md", b"plan").unwrap();
    fs::copy(
        other_home.path().join(format!("vault/files/{theirs}.age")),
        files.join("theirs.age"),
    )
    .unwrap();
    assert_eq!(
        reason(folder.read(&name("theirs"))),
        EncryptionError::WrongKey
    );

    let (added, _) = folder.add("Plan.md", b"plan").unwrap();
    let sealed = fs::read(files.join(format!("{added}.age"))).unwrap();
    fs::write(files.join("cut.age"), &sealed[..sealed.len() - 3]).unwrap();
    fs::write(files.join("plain.age"), "# a note").unwrap();
    for damaged in ["cut", "plain"] {
        let error = folder.read(&name(damaged)).unwrap_err();
        assert!(matches!(
            &error,
            VaultError::Encryption { name, source: EncryptionError::Damaged } if name == damaged
        ));
        assert!(!error.to_string().contains("Plan"), "{error}");
    }
}

#[test]
fn a_key_file_that_is_no_key_file_is_refused() {
    let (home, _, recovery) = vault();
    let root = home.path().join("vault");
    let key_file = root.join("vault-key.age");
    let locked = fs::read(&key_file).unwrap();

    fs::write(&key_file, vec![b'a'; 64 * 1024 + 1]).unwrap();
    assert!(matches!(
        SealedFolder::unlock(&root, &password("correct horse")),
        Err(VaultError::TooLarge(_))
    ));
    fs::write(&key_file, "# a note").unwrap();
    assert_eq!(
        reason(SealedFolder::unlock(&root, &password("correct horse"))),
        EncryptionError::Damaged
    );
    fs::remove_file(&key_file).unwrap();
    fs::write(home.path().join("key"), &locked).unwrap();
    symlink(home.path().join("key"), &key_file).unwrap();
    assert!(matches!(
        SealedFolder::unlock(&root, &password("correct horse")),
        Err(VaultError::Symlink(_))
    ));
    assert!(
        !SealedFolder::holds_a_vault(&root),
        "a linked key file marks no vault"
    );

    fs::remove_file(root.join("vault-key.recovery.age")).unwrap();
    assert!(
        SealedFolder::recover(&root, &recovery)
            .unwrap_err()
            .is_not_found()
    );
}
