// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `vault/encrypted.rs`: an encrypted vault driven through
//! the vault's own API, on temporary folders, to hold that it keeps a
//! vault's rules and that nothing readable reaches the disk.

use super::*;
use crate::{EntryKind, VaultPath};
use pothi_encryption::EncryptionError;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use tempfile::TempDir;

fn password(text: &str) -> Password {
    Password::new(text.to_owned())
}

/// A new encrypted vault in a temporary folder, locked under "correct
/// horse" with next to no stretching.
fn encrypted() -> (TempDir, Vault, RecoveryKey) {
    let home = TempDir::new().unwrap();
    let (vault, recovery) = Vault::create_encrypted(
        &home.path().join("vault"),
        &password("correct horse"),
        Stretching::Minimal,
    )
    .unwrap();
    (home, vault, recovery)
}

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

/// Creates the note at `note`, folders included, holding `text`.
fn put(vault: &Vault, note: &str, text: &str) {
    let note = path(note);
    let mut folders = Vec::new();
    let mut parent = note.parent();
    while let Some(folder) = parent {
        parent = folder.parent();
        folders.push(folder);
    }
    for folder in folders.iter().rev() {
        match vault.create_folder(folder) {
            Ok(()) | Err(VaultError::Exists(_)) => {}
            Err(error) => panic!("{error}"),
        }
    }
    vault.create_note(&note).unwrap();
    vault.overwrite(&note, text).unwrap();
}

/// The vault's entries as `scan` lists them.
fn listed(vault: &Vault) -> Vec<String> {
    let tree = vault.scan().unwrap();
    tree.entries()
        .iter()
        .map(|entry| entry.path.to_string())
        .collect()
}

/// Every file and folder under `folder` on disk.
fn on_disk(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(next) = pending.pop() {
        for item in fs::read_dir(next).unwrap() {
            let item = item.unwrap();
            if item.file_type().unwrap().is_dir() {
                pending.push(item.path());
            }
            found.push(item.path());
        }
    }
    found
}

fn text_of(vault: &Vault, note: &str) -> String {
    vault.read(&path(note)).unwrap().text
}

#[test]
fn a_new_encrypted_vault_is_told_apart_from_a_plain_one() {
    let (home, vault, _) = encrypted();
    let folder = home.path().join("vault");
    assert!(Vault::is_encrypted_at(&folder));
    assert!(vault.is_encrypted());
    assert_eq!(vault.folder(), fs::canonicalize(&folder).unwrap());
    assert_eq!(vault.root(), vault.folder().join("files"));
    assert_eq!(listed(&vault), [""; 0]);

    // As a plain vault it does not open.
    let refused = Vault::open(&folder).unwrap_err();
    assert!(matches!(refused, VaultError::Encrypted(_)), "{refused}");
    assert!(refused.to_string().ends_with("is an encrypted vault"));

    let plain = Vault::open(home.path()).unwrap();
    assert!(!Vault::is_encrypted_at(home.path()));
    assert!(!plain.is_encrypted());
    assert_eq!(plain.folder(), plain.root());
    assert!(matches!(
        plain.set_password(&password("pw"), Stretching::Minimal),
        Err(VaultError::NotEncrypted(_))
    ));
}

#[cfg(unix)]
#[test]
fn notes_and_folders_work_as_in_any_vault_and_nothing_readable_is_on_disk() {
    let (_home, vault, _) = encrypted();
    put(
        &vault,
        "projects/Secret plan.md",
        "# Secret plan\n\nlaunch in May",
    );
    put(&vault, "Diary.md", "dear diary");
    vault.create_folder(&path("projects/no notes")).unwrap();

    assert_eq!(
        listed(&vault),
        [
            "projects",
            "projects/no notes",
            "projects/Secret plan.md",
            "Diary.md"
        ]
    );
    let tree = vault.scan().unwrap();
    assert_eq!(tree.kind_of(&path("projects")), Some(EntryKind::Folder));
    assert_eq!(
        text_of(&vault, "projects/Secret plan.md"),
        "# Secret plan\n\nlaunch in May"
    );

    // On disk: random names and name files only, every file an age file
    // that shows no name and no text, readable by its owner alone. Folders
    // inside are made as in any vault; the vault folder keeps others out.
    // Names and text are looked for as written and whole: an age file's
    // header is base64 text, where a short word turns up by chance.
    let secrets = [
        "Secret plan",
        "launch in May",
        "projects",
        "Diary.md",
        "dear diary",
        "no notes",
    ];
    let mode = |path: &Path| fs::symlink_metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(vault.folder()), mode(vault.root())), (0o700, 0o700));
    let entries = on_disk(vault.folder());
    assert!(entries.len() >= 8, "{entries:?}");
    for entry in on_disk(vault.root()) {
        let name = entry.file_name().unwrap().to_str().unwrap();
        if entry.is_dir() {
            assert_eq!(name.len(), 24, "{entry:?}");
            continue;
        }
        assert!(name.len() == 24 || name == "folder-name.age", "{entry:?}");
        assert_eq!(mode(&entry), 0o600, "{entry:?}");
        let bytes = fs::read(&entry).unwrap();
        assert!(bytes.starts_with(b"age-encryption.org/v1\n"), "{entry:?}");
        for secret in secrets {
            let shows = bytes
                .windows(secret.len())
                .any(|window| window == secret.as_bytes());
            assert!(!shows, "{secret} shows in {entry:?}");
        }
    }
    for entry in entries {
        let shown = entry
            .strip_prefix(vault.folder())
            .unwrap()
            .to_string_lossy();
        for secret in secrets {
            assert!(!shown.contains(secret), "{secret} shows in {entry:?}");
        }
    }
}

#[test]
fn a_locked_vault_opens_again_with_its_password_or_recovery_key() {
    let (home, vault, recovery) = encrypted();
    let folder = home.path().join("vault");
    put(&vault, "projects/Plan.md", "the plan");
    let before = listed(&vault);
    drop(vault);

    let wrong = Vault::unlock(&folder, &password("battery staple")).unwrap_err();
    assert!(wrong.is_wrong_password());

    let unlocked = Vault::unlock(&folder, &password("correct horse")).unwrap();
    assert_eq!(listed(&unlocked), before);
    assert_eq!(text_of(&unlocked, "projects/Plan.md"), "the plan");

    let typed = RecoveryKey::read(&recovery.written()).unwrap();
    let recovered = Vault::recover(&folder, &typed).unwrap();
    assert_eq!(text_of(&recovered, "projects/Plan.md"), "the plan");
    assert_eq!(recovered, unlocked, "the same vault, opened twice");
    let other_key = Vault::recover(&folder, &RecoveryKey::generate()).unwrap_err();
    assert!(matches!(
        other_key,
        VaultError::Encryption {
            source: EncryptionError::WrongRecoveryKey,
            ..
        }
    ));
    assert!(other_key.is_wrong_recovery_key() && !other_key.is_wrong_password());
    assert!(!wrong.is_wrong_recovery_key());

    recovered
        .set_password(&password("new words"), Stretching::Minimal)
        .unwrap();
    assert!(
        Vault::unlock(&folder, &password("correct horse"))
            .unwrap_err()
            .is_wrong_password()
    );
    let unlocked = Vault::unlock(&folder, &password("new words")).unwrap();
    assert_eq!(text_of(&unlocked, "projects/Plan.md"), "the plan");
}

#[test]
fn a_save_checks_for_changes_and_keeps_the_notes_place() {
    let (_home, vault, _) = encrypted();
    put(&vault, "Plan.md", "first");
    let plan = path("Plan.md");
    let place = vault.disk_path(&plan).unwrap();
    assert!(place.starts_with(vault.root()));
    assert_eq!(vault.locate(&place), Some(plan.clone()));

    let read = vault.read(&plan).unwrap();
    let saved = vault.write(&plan, "second", read.fingerprint).unwrap();
    assert_eq!(text_of(&vault, "Plan.md"), "second");
    assert_eq!(vault.disk_path(&plan).unwrap(), place);
    assert_eq!(vault.read(&plan).unwrap().fingerprint, saved);

    // The fingerprint is of the text: an old one no longer fits, and the
    // same text sealed again still does.
    let stale = vault.write(&plan, "third", read.fingerprint).unwrap_err();
    assert!(matches!(stale, VaultError::Changed(_)), "{stale}");
    vault.overwrite(&plan, "second").unwrap();
    vault.write(&plan, "third", saved).unwrap();
    assert_eq!(text_of(&vault, "Plan.md"), "third");

    fs::remove_file(&place).unwrap();
    let gone = vault.write(&plan, "fourth", saved).unwrap_err();
    assert!(matches!(gone, VaultError::Deleted(_)), "{gone}");
    assert!(vault.read(&plan).unwrap_err().is_not_found());
    assert!(vault.move_to_trash(&plan).unwrap_err().is_not_found());
}

#[test]
fn creating_and_renaming_never_replace_anything() {
    let (_home, vault, _) = encrypted();
    put(&vault, "projects/Plan.md", "plan");
    put(&vault, "Ideas.md", "ideas");

    for taken in ["Ideas.md", "projects"] {
        let taken = path(taken);
        let note = vault.create_note(&taken).unwrap_err();
        assert!(matches!(note, VaultError::Exists(_)), "{note}");
        let folder = vault.create_folder(&taken).unwrap_err();
        assert!(matches!(folder, VaultError::Exists(_)), "{folder}");
    }
    let onto = vault
        .rename(&path("projects/Plan.md"), &path("Ideas.md"))
        .unwrap_err();
    assert!(matches!(onto, VaultError::Exists(_)), "{onto}");
    let into_itself = vault
        .rename(&path("projects"), &path("projects/inner"))
        .unwrap_err();
    assert!(
        matches!(into_itself, VaultError::IntoItself(_)),
        "{into_itself}"
    );

    // A note takes a new name, moves, and its folder takes a new name.
    vault
        .rename(&path("projects/Plan.md"), &path("projects/Roadmap.md"))
        .unwrap();
    vault
        .rename(&path("Ideas.md"), &path("projects/Ideas.md"))
        .unwrap();
    vault.rename(&path("projects"), &path("work")).unwrap();
    assert_eq!(listed(&vault), ["work", "work/Ideas.md", "work/Roadmap.md"]);
    assert_eq!(text_of(&vault, "work/Roadmap.md"), "plan");
    assert_eq!(text_of(&vault, "work/Ideas.md"), "ideas");
}

#[test]
fn versions_are_kept_sealed_and_follow_a_rename() {
    let (_home, vault, _) = encrypted();
    put(&vault, "projects/Plan.md", "first draft");
    let plan = path("projects/Plan.md");
    vault.overwrite(&plan, "second draft").unwrap();

    let versions = vault.versions(&plan).unwrap();
    assert_eq!(versions.len(), 1);
    assert_eq!(
        vault.read_version(&plan, &versions[0]).unwrap(),
        "first draft"
    );
    // The versions folder is hidden from the tree as in a plain vault.
    assert_eq!(listed(&vault), ["projects", "projects/Plan.md"]);
    for entry in on_disk(vault.root()) {
        if entry.is_file() {
            let shown = String::from_utf8_lossy(&fs::read(&entry).unwrap()).into_owned();
            for secret in ["first draft", "second draft", "versions"] {
                assert!(!shown.contains(secret), "{secret} shows in {entry:?}");
            }
        }
        assert!(!entry.to_string_lossy().contains("pothi"), "{entry:?}");
    }

    let roadmap = path("projects/Roadmap.md");
    vault.rename(&plan, &roadmap).unwrap();
    assert_eq!(vault.versions(&plan).unwrap(), []);
    let moved = vault.versions(&roadmap).unwrap();
    assert_eq!(moved, versions);
    assert_eq!(
        vault.read_version(&roadmap, &moved[0]).unwrap(),
        "first draft"
    );

    // A second history joins the first when a note takes its place.
    put(&vault, "projects/Plan.md", "another first");
    vault.overwrite(&plan, "another second").unwrap();
    vault
        .move_to_trash(&path("projects/missing.md"))
        .unwrap_err();
    vault.keep_version(&roadmap, "kept by hand").unwrap();
    assert_eq!(vault.versions(&roadmap).unwrap().len(), 2);
}

#[test]
fn a_version_that_cannot_be_kept_never_stops_a_save() {
    let (_home, vault, _) = encrypted();
    // A note where the versions folder belongs.
    put(&vault, ".pothi", "in the way");
    put(&vault, "Plan.md", "first");
    let plan = path("Plan.md");
    vault.overwrite(&plan, "second").unwrap();
    assert_eq!(text_of(&vault, "Plan.md"), "second");
    assert!(matches!(
        vault.versions(&plan),
        Err(VaultError::NotAFolder(_))
    ));
    vault.rename(&plan, &path("Roadmap.md")).unwrap();
    assert_eq!(text_of(&vault, "Roadmap.md"), "second");
}

#[test]
fn an_image_is_read_back_whole() {
    let (_home, vault, _) = encrypted();
    let bytes = [0_u8, 255, 10, 13, 137, 80, 78, 71];
    let place = vault.layout.place(vault.root(), "shot.png").unwrap();
    fs::write(place, vault.layout.stored("shot.png", &bytes).unwrap()).unwrap();
    assert_eq!(listed(&vault), ["shot.png"]);
    assert_eq!(vault.read_image(&path("shot.png")).unwrap(), bytes);
}

#[test]
fn files_of_another_vault_or_another_program_stay_out() {
    let (_home, vault, _) = encrypted();
    let (_other_home, other, _) = encrypted();
    put(&vault, "Plan.md", "plan");
    put(&other, "Theirs.md", "theirs");

    let theirs = other.disk_path(&path("Theirs.md")).unwrap();
    fs::copy(&theirs, vault.root().join(theirs.file_name().unwrap())).unwrap();
    fs::write(vault.root().join("Plain.md"), "# plain").unwrap();
    assert_eq!(listed(&vault), ["Plan.md"]);

    // Their file in the place of this vault's note does not open.
    let place = vault.disk_path(&path("Plan.md")).unwrap();
    fs::copy(&theirs, &place).unwrap();
    let unread = vault.layout.contents(fs::read(&place).unwrap());
    assert_eq!(unread, Err(EncryptionError::WrongKey));
}

#[test]
fn a_log_record_names_a_plain_vaults_entries_and_no_encrypted_ones() {
    let note = path("projects/Plan.md");
    let failure = VaultError::ReadOnly(note.to_string());

    let (_home, sealed, _) = encrypted();
    assert_eq!(sealed.log_name(&note), "an encrypted vault's entry");
    assert_eq!(sealed.log_text(&failure), "is read-only");

    let folder = TempDir::new().unwrap();
    let plain = Vault::open(folder.path()).unwrap();
    assert_eq!(plain.log_name(&note), "projects/Plan.md");
    assert_eq!(plain.log_text(&failure), failure.to_string());
}

#[test]
fn an_encrypted_vaults_listing_tells_when_each_file_last_changed() {
    let (_home, vault, _recovery) = encrypted();
    put(&vault, "notes/first.md", "one");
    put(&vault, "notes/second.md", "two");
    let moment = |seconds| std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
    for (note, seconds) in [
        ("notes/first.md", 2_000_000),
        ("notes/second.md", 1_000_000),
    ] {
        let sealed = vault.disk_path(&path(note)).unwrap();
        fs::File::options()
            .write(true)
            .open(sealed)
            .unwrap()
            .set_modified(moment(seconds))
            .unwrap();
    }
    let tree = vault.scan().unwrap();
    let modified: Vec<_> = tree
        .entries()
        .iter()
        .map(|entry| (entry.path.as_str(), entry.modified))
        .collect();
    assert_eq!(
        modified,
        [
            ("notes", None),
            ("notes/first.md", Some(moment(2_000_000))),
            ("notes/second.md", Some(moment(1_000_000))),
        ]
    );
}
