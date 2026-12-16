// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `vault/versions.rs`, on real files in temporary folders.
//! As its child module they reach its private items.

use super::super::tests::{Fault, faulty};
use super::*;
use crate::version_name::file_name;
#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt, symlink};
use std::time::UNIX_EPOCH;
use tempfile::TempDir;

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

/// The texts of the note's versions, newest first.
fn texts(vault: &Vault, note: &str) -> Vec<String> {
    let note = path(note);
    vault
        .versions(&note)
        .unwrap()
        .iter()
        .map(|version| vault.read_version(&note, version).unwrap())
        .collect()
}

/// Puts a version of `note` holding `text`, as if kept at `at`.
fn plant(vault: &Vault, note: &str, at: SystemTime, text: &str) {
    put(
        vault,
        &format!(".pothi/versions/{note}/{}", file_name(at)),
        text,
    );
}

#[test]
fn a_save_keeps_the_text_it_replaces_once_per_interval() {
    let (_folder, vault) = vault();
    put(&vault, "plan.md", "one");
    let read = vault.read(&path("plan.md")).unwrap();
    let saved = vault
        .write(&path("plan.md"), "two", read.fingerprint)
        .unwrap();
    assert_eq!(texts(&vault, "plan.md"), ["one"]);
    // Within the interval a save keeps nothing more.
    vault.write(&path("plan.md"), "three", saved).unwrap();
    assert_eq!(texts(&vault, "plan.md"), ["one"]);
}

#[test]
fn overwriting_always_keeps_the_text_it_replaces() {
    let (_folder, vault) = vault();
    put(&vault, "plan.md", "one");
    vault.overwrite(&path("plan.md"), "two").unwrap();
    vault.overwrite(&path("plan.md"), "three").unwrap();
    assert_eq!(texts(&vault, "plan.md"), ["two", "one"]);
    // Writing the text already there replaces nothing.
    vault.overwrite(&path("plan.md"), "three").unwrap();
    assert_eq!(texts(&vault, "plan.md").len(), 2);
}

#[test]
fn a_rewrite_always_keeps_the_text_it_replaces_and_checks_for_conflicts() {
    let (_folder, vault) = vault();
    put(&vault, "plan.md", "one");
    let read = vault.read(&path("plan.md")).unwrap();
    let two = vault
        .rewrite(&path("plan.md"), "two", read.fingerprint)
        .unwrap();
    vault.rewrite(&path("plan.md"), "three", two).unwrap();
    assert_eq!(texts(&vault, "plan.md"), ["two", "one"]);
    assert!(matches!(
        vault.rewrite(&path("plan.md"), "four", two),
        Err(VaultError::Changed(_))
    ));
    assert_eq!(
        fs::read_to_string(vault.root().join("plan.md")).unwrap(),
        "three"
    );
}

#[test]
fn a_rewrite_once_kept_writes_nothing_when_the_version_cannot_be_kept() {
    let (_folder, vault) = vault();
    put(&vault, "plan.md", "one");
    let read = vault.read(&path("plan.md")).unwrap();
    let two = vault
        .rewrite_once_kept(&path("plan.md"), "two", read.fingerprint)
        .unwrap();
    assert_eq!(texts(&vault, "plan.md"), ["one"]);
    assert!(matches!(
        vault.rewrite_once_kept(&path("plan.md"), "three", read.fingerprint),
        Err(VaultError::Changed(_))
    ));

    // Where the versions go is a file: nothing can be kept there.
    put(&vault, "other.md", "old");
    let other = vault.read(&path("other.md")).unwrap();
    fs::remove_dir_all(vault.root().join(".pothi")).unwrap();
    fs::write(vault.root().join(".pothi"), "in the way").unwrap();
    assert!(
        vault
            .rewrite_once_kept(&path("other.md"), "new", other.fingerprint)
            .is_err()
    );
    assert_eq!(
        fs::read_to_string(vault.root().join("other.md")).unwrap(),
        "old"
    );
    // A rewrite that does not wait on the version still saves.
    vault.rewrite(&path("plan.md"), "three", two).unwrap();
    assert_eq!(
        fs::read_to_string(vault.root().join("plan.md")).unwrap(),
        "three"
    );
}

#[test]
fn new_and_empty_notes_and_repeated_texts_keep_no_version() {
    let (_folder, vault) = vault();
    vault.overwrite(&path("new.md"), "first").unwrap();
    let created = vault.create_note(&path("empty.md")).unwrap();
    vault.write(&path("empty.md"), "text", created).unwrap();
    assert_eq!(vault.versions(&path("new.md")).unwrap(), []);
    assert_eq!(vault.versions(&path("empty.md")).unwrap(), []);
    vault.keep_version(&path("new.md"), "same").unwrap();
    vault.keep_version(&path("new.md"), "same").unwrap();
    vault.keep_version(&path("new.md"), "").unwrap();
    assert_eq!(texts(&vault, "new.md"), ["same"]);
}

#[test]
fn versions_list_newest_first_and_read_back() {
    let (_folder, vault) = vault();
    plant(
        &vault,
        "a/plan.md",
        UNIX_EPOCH + Duration::from_secs(10),
        "older",
    );
    vault.keep_version(&path("a/plan.md"), "newer").unwrap();
    let versions = vault.versions(&path("a/plan.md")).unwrap();
    assert_eq!(texts(&vault, "a/plan.md"), ["newer", "older"]);
    assert!(versions[0].saved_at() > versions[1].saved_at());
    assert_eq!(vault.versions(&path("other.md")).unwrap(), []);
}

#[test]
fn versions_with_the_same_moment_take_the_next_free_name() {
    let (_folder, vault) = vault();
    let at = UNIX_EPOCH + Duration::from_hours(24 * 20_000);
    vault.keep(&path("n.md"), b"one", None, at).unwrap();
    vault.keep(&path("n.md"), b"two", None, at).unwrap();
    let times: Vec<_> = vault
        .versions(&path("n.md"))
        .unwrap()
        .iter()
        .map(NoteVersion::saved_at)
        .collect();
    assert_eq!(times, [at + Duration::from_millis(1), at]);
}

#[test]
fn keeping_a_version_thins_the_older_ones() {
    let (_folder, vault) = vault();
    let now = SystemTime::now();
    let day = Duration::from_hours(24);
    // Two in one day three weeks ago: the earlier goes.
    let morning = now - day * 21;
    plant(&vault, "n.md", morning, "morning");
    plant(&vault, "n.md", morning + Duration::from_secs(60), "later");
    plant(&vault, "n.md", now - day, "yesterday");
    vault.keep_version(&path("n.md"), "now").unwrap();
    assert_eq!(texts(&vault, "n.md"), ["now", "yesterday", "later"]);
}

#[test]
fn versions_follow_a_renamed_note_or_folder_and_join_a_history_there() {
    let (_folder, vault) = vault();
    put(&vault, "a/plan.md", "text");
    vault.keep_version(&path("a/plan.md"), "plan").unwrap();
    vault
        .rename(&path("a/plan.md"), &path("b/x/plan2.md"))
        .unwrap_err();
    put(&vault, "b/x/keep.md", "");
    vault
        .rename(&path("a/plan.md"), &path("b/x/plan2.md"))
        .unwrap();
    assert_eq!(texts(&vault, "a/plan.md"), Vec::<String>::new());
    assert_eq!(texts(&vault, "b/x/plan2.md"), ["plan"]);
    // A folder takes its notes' versions along.
    vault.rename(&path("b"), &path("c")).unwrap();
    assert_eq!(texts(&vault, "c/x/plan2.md"), ["plan"]);
    // An earlier note's history at the new name stays, and both join.
    plant(
        &vault,
        "d.md",
        UNIX_EPOCH + Duration::from_secs(5),
        "earlier note",
    );
    put(&vault, "c/x/plan2.md", "text");
    vault.rename(&path("c/x/plan2.md"), &path("d.md")).unwrap();
    assert_eq!(texts(&vault, "d.md"), ["plan", "earlier note"]);
    assert!(!vault.root().join(".pothi/versions/c/x/plan2.md").exists());
    // A note with no versions renames as before.
    put(&vault, "e.md", "");
    vault.rename(&path("e.md"), &path("f.md")).unwrap();
}

#[test]
fn joining_histories_leaves_what_would_replace_another() {
    let (_folder, vault) = vault();
    let at = UNIX_EPOCH + Duration::from_secs(5);
    plant(&vault, "dir/n.md", at, "from");
    plant(&vault, "dir/m.md", at, "moved");
    plant(&vault, "to/n.md", at, "to");
    fs::create_dir_all(vault.root().join("dir")).unwrap();
    vault.rename(&path("dir"), &path("to")).unwrap();
    assert_eq!(texts(&vault, "to/n.md"), ["to"]);
    assert_eq!(texts(&vault, "to/m.md"), ["moved"]);
    assert_eq!(texts(&vault, "dir/n.md"), ["from"]);
}

#[test]
fn a_deleted_note_keeps_its_versions() {
    let (_folder, vault) = vault();
    put(&vault, "n.md", "text");
    vault.overwrite(&path("n.md"), "new").unwrap();
    fs::remove_file(vault.root().join("n.md")).unwrap();
    assert_eq!(texts(&vault, "n.md"), ["text"]);
}

#[cfg(unix)]
#[test]
fn a_link_on_the_way_to_the_versions_is_refused_and_the_save_still_happens() {
    let (_folder, vault) = vault();
    let outside = TempDir::new().unwrap();
    symlink(outside.path(), vault.root().join(".pothi")).unwrap();
    assert!(matches!(
        vault.keep_version(&path("n.md"), "text"),
        Err(VaultError::Symlink(shown)) if shown == ".pothi/versions/n.md"
    ));
    assert!(matches!(
        vault.versions(&path("n.md")),
        Err(VaultError::Symlink(_))
    ));
    put(&vault, "n.md", "old");
    vault.overwrite(&path("n.md"), "new").unwrap();
    assert_eq!(
        fs::read_to_string(vault.root().join("n.md")).unwrap(),
        "new"
    );
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    // Renaming still works, with the versions left where they are.
    vault.rename(&path("n.md"), &path("m.md")).unwrap();
}

#[test]
fn a_file_in_the_way_of_the_versions_is_refused() {
    let (_folder, vault) = vault();
    put(&vault, ".pothi", "not a folder");
    assert!(matches!(
        vault.keep_version(&path("n.md"), "text"),
        Err(VaultError::NotAFolder(_))
    ));
}

#[cfg(unix)]
#[test]
fn versions_are_readable_by_their_owner_only() {
    let (_folder, vault) = vault();
    vault.keep_version(&path("a/n.md"), "text").unwrap();
    let mode = |relative: &str| {
        fs::metadata(vault.root().join(relative))
            .unwrap()
            .permissions()
            .mode()
            & 0o777
    };
    for folder in [
        ".pothi",
        ".pothi/versions",
        ".pothi/versions/a",
        ".pothi/versions/a/n.md",
    ] {
        assert_eq!(mode(folder), 0o700, "{folder}");
    }
    let version = &vault.versions(&path("a/n.md")).unwrap()[0];
    assert_eq!(
        mode(&format!(".pothi/versions/a/n.md/{}", version.file_name)),
        0o600
    );
}

#[cfg(unix)]
#[test]
fn only_version_files_are_listed_and_read() {
    let (_folder, vault) = vault();
    let at = UNIX_EPOCH + Duration::from_secs(5);
    plant(&vault, "n.md", at, "kept");
    put(&vault, ".pothi/versions/n.md/notes.txt", "mine");
    fs::create_dir(vault.root().join(format!(
        ".pothi/versions/n.md/{}",
        file_name(at + Duration::from_secs(1))
    )))
    .unwrap();
    symlink(
        vault.root().join("elsewhere"),
        vault.root().join(format!(
            ".pothi/versions/n.md/{}",
            file_name(at + Duration::from_secs(2))
        )),
    )
    .unwrap();
    let versions = vault.versions(&path("n.md")).unwrap();
    assert_eq!(versions.len(), 1);
    // A version replaced by a link, a folder or bytes that aren't text is
    // not read.
    let gone = |offset: u64| NoteVersion {
        saved_at: at,
        file_name: file_name(at + Duration::from_secs(offset)),
    };
    assert!(matches!(
        vault.read_version(&path("n.md"), &gone(2)),
        Err(VaultError::Symlink(_))
    ));
    assert!(matches!(
        vault.read_version(&path("n.md"), &gone(1)),
        Err(VaultError::NotAFile(_))
    ));
    assert!(
        vault
            .read_version(&path("n.md"), &gone(3))
            .unwrap_err()
            .is_not_found()
    );
    assert!(
        vault
            .read_version(&path("x.md"), &gone(3))
            .unwrap_err()
            .is_not_found()
    );
    fs::write(
        vault
            .root()
            .join(format!(".pothi/versions/n.md/{}", file_name(at))),
        [0xff],
    )
    .unwrap();
    assert!(matches!(
        vault.read_version(&path("n.md"), &versions[0]),
        Err(VaultError::NotText(_))
    ));
}

#[test]
fn the_tree_leaves_the_versions_out() {
    let (_folder, vault) = vault();
    put(&vault, "n.md", "text");
    vault.keep_version(&path("n.md"), "old").unwrap();
    let tree = vault.scan().unwrap();
    assert_eq!(tree.entries().len(), 1);
}

/// Sets `relative`'s mode bits, for tests of folders that refuse access.
#[cfg(unix)]
fn chmod(vault: &Vault, relative: &str, mode: u32) {
    fs::set_permissions(
        vault.root().join(relative),
        fs::Permissions::from_mode(mode),
    )
    .unwrap();
}

#[cfg(unix)]
#[test]
fn a_vault_folder_replaced_by_a_link_keeps_no_versions() {
    let parent = TempDir::new().unwrap();
    let opened = parent.path().join("vault");
    fs::create_dir(&opened).unwrap();
    let vault = Vault::open(&opened).unwrap();
    fs::rename(&opened, parent.path().join("moved")).unwrap();
    symlink(parent.path().join("moved"), &opened).unwrap();
    assert!(matches!(
        vault.keep_version(&path("n.md"), "text"),
        Err(VaultError::OutsideVault(_))
    ));
    assert!(matches!(
        vault.versions(&path("n.md")),
        Err(VaultError::OutsideVault(_))
    ));
}

#[cfg(unix)]
#[test]
fn folders_that_refuse_access_fail_without_harm() {
    let (_folder, vault) = vault();
    fs::create_dir(vault.root().join(".pothi")).unwrap();
    chmod(&vault, ".pothi", 0o500);
    let refused = vault.keep_version(&path("n.md"), "text");
    chmod(&vault, ".pothi", 0o700);
    assert!(matches!(refused, Err(VaultError::Io { .. })));

    vault.keep_version(&path("n.md"), "text").unwrap();
    chmod(&vault, ".pothi/versions", 0o600);
    let unlisted = vault.versions(&path("n.md"));
    chmod(&vault, ".pothi/versions", 0o700);
    assert!(matches!(unlisted, Err(VaultError::Io { .. })));
}

#[cfg(target_os = "linux")]
#[test]
fn names_that_arent_text_are_left_out_of_the_list() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let (_folder, vault) = vault();
    vault.keep_version(&path("n.md"), "text").unwrap();
    let folder = vault.root().join(".pothi/versions/n.md");
    fs::write(folder.join(OsStr::from_bytes(b"\xff.md")), "odd").unwrap();
    assert_eq!(texts(&vault, "n.md"), ["text"]);
}

#[test]
fn a_moment_with_every_nearby_name_taken_keeps_nothing() {
    let (_folder, vault) = vault();
    let at = UNIX_EPOCH + Duration::from_hours(24 * 20_000);
    for offset in 0..NAME_ATTEMPTS {
        plant(&vault, "n.md", at + Duration::from_millis(offset), "taken");
    }
    assert!(matches!(
        vault.keep(&path("n.md"), b"new", None, at),
        Err(VaultError::Io { .. })
    ));
    assert_eq!(vault.versions(&path("n.md")).unwrap().len(), 100);
}

#[cfg(unix)]
#[test]
fn a_history_that_cant_join_stays_under_the_old_path() {
    let (_folder, vault) = vault();
    let at = UNIX_EPOCH + Duration::from_secs(5);
    // A file where the new path's history would go.
    plant(&vault, "a.md", at, "a");
    put(&vault, "a.md", "");
    put(&vault, ".pothi/versions/b.md", "in the way");
    vault.rename(&path("a.md"), &path("b.md")).unwrap();
    assert_eq!(texts(&vault, "a.md"), ["a"]);

    // A new path whose history refuses new entries.
    plant(&vault, "c.md", at, "c");
    plant(&vault, "d.md", at + Duration::from_secs(1), "d");
    put(&vault, "c.md", "");
    chmod(&vault, ".pothi/versions/d.md", 0o500);
    let renamed = vault.rename(&path("c.md"), &path("d.md"));
    chmod(&vault, ".pothi/versions/d.md", 0o700);
    renamed.unwrap();
    assert_eq!(texts(&vault, "c.md"), ["c"]);
    assert_eq!(texts(&vault, "d.md"), ["d"]);
}

#[test]
fn a_layout_that_fails_on_the_way_to_a_version_is_reported() {
    let (_folder, vault) = vault();
    put(&vault, "Plan.md", "plan");
    let note = path("Plan.md");
    plant(
        &vault,
        "Plan.md",
        UNIX_EPOCH + Duration::from_hours(500_000),
        "old",
    );
    let version = vault.versions(&note).unwrap().remove(0);
    let io_failed = |result: Result<(), VaultError>| matches!(result, Err(VaultError::Io { .. }));

    // The versions folder can't be placed.
    let lost = faulty(&vault, Fault::Place(".pothi"));
    assert!(io_failed(lost.versions(&note).map(drop)));
    assert!(io_failed(lost.keep_version(&note, "newer")));
    // The version's own file can't be placed (its name starts with the year).
    let lost = faulty(&vault, Fault::Place("20"));
    assert!(io_failed(lost.read_version(&note, &version).map(drop)));
    // The note's folder of versions can't be listed.
    let unlisted = faulty(&vault, Fault::Entries("Plan.md"));
    assert!(io_failed(unlisted.versions(&note).map(drop)));
    // A version that can't be opened or sealed.
    let opening = faulty(&vault, Fault::Contents);
    assert!(matches!(
        opening.read_version(&note, &version),
        Err(VaultError::Encryption { .. })
    ));
    let sealing = faulty(&vault, Fault::Stored);
    assert!(matches!(
        sealing.keep_version(&note, "newer"),
        Err(VaultError::Encryption { .. })
    ));
    assert_eq!(texts(&vault, "Plan.md"), ["old"]);
}

#[test]
fn a_versions_folder_the_layout_cannot_name_fails_the_version() {
    let (_folder, vault) = vault();
    put(&vault, "Plan.md", "plan");
    let nameless = faulty(&vault, Fault::NameFolder);
    assert!(matches!(
        nameless.keep_version(&path("Plan.md"), "older"),
        Err(VaultError::Io { .. })
    ));
    assert_eq!(texts(&vault, "Plan.md"), [""; 0]);
}
