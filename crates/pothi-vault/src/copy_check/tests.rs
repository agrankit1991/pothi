// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `copy_check.rs`: folders brought into plain and
//! encrypted vaults on temporary folders, to hold that a check passes only
//! when every note and image was read back the same, and that only a
//! passed check sends a folder to the trash.

use super::*;
use crate::{Import, Password, Stretching};
#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt, symlink};
use tempfile::TempDir;

/// An encrypted vault, locked with next to no stretching, and a folder
/// outside it, both in one temporary folder.
fn vault_and_folder() -> (TempDir, Vault, PathBuf) {
    let home = TempDir::new().unwrap();
    let (vault, _) = Vault::create_encrypted(
        &home.path().join("vault"),
        &Password::new("correct horse".to_owned()),
        Stretching::Minimal,
    )
    .unwrap();
    let folder = home.path().join("notes");
    fs::create_dir(&folder).unwrap();
    (home, vault, fs::canonicalize(folder).unwrap())
}

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

/// Writes `contents` to `relative` under `folder`, folders included.
fn put(folder: &Path, relative: &str, contents: &[u8]) {
    let file = folder.join(relative);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, contents).unwrap();
}

/// Brings everything `folder` holds into `vault`.
fn bring_in(vault: &Vault, folder: &Path) {
    let mut import = Import::contents(vault.clone(), folder);
    while import.step() {}
}

/// Runs a check of `folder` against `vault` to its end.
fn checked(vault: &Vault, folder: &Path) -> CopyCheckReport {
    let mut check = CopyCheck::of(vault.clone(), folder);
    while check.step() {}
    check.into_report()
}

#[cfg(unix)]
#[test]
fn a_folder_brought_in_whole_passes_and_what_an_import_leaves_out_is_passed_over() {
    let (home, vault, folder) = vault_and_folder();
    put(&folder, "plan.md", b"plan");
    put(
        &folder,
        "projects/deep/idea.md",
        "\u{92f}\u{94b}\u{91c}\u{928}\u{93e}".as_bytes(),
    );
    put(&folder, "pics/dot.png", &[0x89, b'P', b'N', b'G', 0, 255]);
    put(&folder, "tickets.pdf", b"%PDF");
    put(&folder, ".obsidian/app.json", b"{}");
    symlink(home.path(), folder.join("away")).unwrap();
    bring_in(&vault, &folder);

    let mut check = CopyCheck::of(vault.clone(), &folder);
    assert_eq!(check.compared(), 0);
    while check.step() {}
    assert_eq!(check.compared(), 3);
    let report = check.into_report();
    assert_eq!((report.same, report.differing_count), (3, 0));
    assert_eq!(report.differing, [] as [PathBuf; 0]);
    assert_eq!(report.checked_folder().unwrap().folder(), folder);
    // The check changed nothing in the folder.
    assert_eq!(fs::read(folder.join("plan.md")).unwrap(), b"plan");
}

#[test]
fn a_file_missing_from_the_vault_or_different_there_fails_the_check() {
    let (_home, vault, folder) = vault_and_folder();
    put(&folder, "plan.md", b"plan");
    put(&folder, "kept.md", b"kept");
    put(&folder, "sub/gone.md", b"gone");
    bring_in(&vault, &folder);
    // The original changed after its copy was made, one note was added
    // since, and one copy left the vault.
    put(&folder, "plan.md", b"plan, changed");
    put(&folder, "late.md", b"late");
    vault
        .rename(&path("sub/gone.md"), &path("sub/moved.md"))
        .unwrap();

    let report = checked(&vault, &folder);
    assert_eq!((report.same, report.differing_count), (1, 3));
    let mut differing = report.differing.clone();
    differing.sort();
    assert_eq!(
        differing,
        [
            PathBuf::from("late.md"),
            PathBuf::from("plan.md"),
            PathBuf::from("sub/gone.md")
        ]
    );
    assert_eq!(report.checked_folder(), None);
}

#[cfg(unix)]
#[test]
fn what_cannot_be_read_counts_as_differing() {
    let (_home, vault, folder) = vault_and_folder();
    put(&folder, "plan.md", b"plan");
    put(&folder, "closed/inner.md", b"inner");
    bring_in(&vault, &folder);
    let closed = folder.join("closed");
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
    let report = checked(&vault, &folder);
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!((report.same, report.differing_count), (1, 1));
    assert_eq!(report.differing, [PathBuf::from("closed")]);

    // A folder that is gone was not compared at all.
    let report = checked(&vault, &folder.join("missing"));
    assert_eq!((report.same, report.differing_count), (0, 1));
    assert_eq!(report.checked_folder(), None);
}

// Windows reads the `\\` in the name as a separator.
#[cfg(unix)]
#[test]
fn a_name_no_vault_path_holds_is_passed_over() {
    let (_home, vault, folder) = vault_and_folder();
    put(&folder, "plan.md", b"plan");
    put(&folder, "bad\\name.md", b"x");
    bring_in(&vault, &folder);
    let report = checked(&vault, &folder);
    assert_eq!(report.differing_count, 0);
}

#[test]
fn a_report_lists_a_bounded_number_of_differing_files_and_counts_them_all() {
    let (_home, vault, folder) = vault_and_folder();
    for number in 0..LISTED_DIFFERING + 5 {
        put(&folder, &format!("note-{number}.md"), b"text");
    }
    let report = checked(&vault, &folder);
    assert_eq!(report.differing.len(), LISTED_DIFFERING);
    assert_eq!(report.differing_count, LISTED_DIFFERING + 5);
}

#[cfg(unix)]
#[test]
fn a_checked_folder_that_is_gone_or_replaced_fails_before_the_trash() {
    let (home, vault, folder) = vault_and_folder();
    put(&folder, "plan.md", b"plan");
    bring_in(&vault, &folder);
    let passed = checked(&vault, &folder).checked_folder().unwrap();

    // A link put in the folder's place is never followed to the trash.
    let aside = home.path().join("aside");
    fs::rename(&folder, &aside).unwrap();
    symlink(&aside, &folder).unwrap();
    assert!(matches!(
        passed.clone().move_to_trash(),
        Err(VaultError::NotAFolder(_))
    ));
    assert_eq!(fs::read(aside.join("plan.md")).unwrap(), b"plan");

    fs::remove_file(&folder).unwrap();
    assert!(matches!(passed.move_to_trash(), Err(VaultError::Io { .. })));
    assert_eq!(fs::read(aside.join("plan.md")).unwrap(), b"plan");
}

/// Marks the child process of the trash test and names the folder to move.
const TRASH_CHILD_FOLDER: &str = "POTHI_TEST_TRASH_CHECKED_FOLDER";
/// Names that child's vault.
const TRASH_CHILD_VAULT: &str = "POTHI_TEST_TRASH_CHECKED_VAULT";
/// Tells that child its trash is unusable, so the move must fail.
const TRASH_CHILD_FAILS: &str = "POTHI_TEST_TRASH_CHECKED_FAILS";

/// The real trash, kept off the user's own: the test runs itself again as
/// a child process whose `XDG_DATA_HOME` (where the trash crate puts the
/// home trash) is a temporary folder on the same file system.
// Only the freedesktop.org trash can be pointed at a temporary folder; on
// other systems this would reach the real one.
#[cfg(target_os = "linux")]
#[test]
fn a_checked_folder_moves_to_the_desktop_trash_with_all_it_holds() {
    if let Some(folder) = std::env::var_os(TRASH_CHILD_FOLDER) {
        let vault = Vault::open(Path::new(&std::env::var_os(TRASH_CHILD_VAULT).unwrap())).unwrap();
        let passed = checked(&vault, Path::new(&folder))
            .checked_folder()
            .unwrap();
        let result = passed.move_to_trash();
        if std::env::var_os(TRASH_CHILD_FAILS).is_some() {
            assert!(matches!(result, Err(VaultError::Trash { .. })));
        } else {
            result.unwrap();
        }
        return;
    }

    let root = TempDir::new().unwrap();
    let (folder, plain) = (root.path().join("notes"), root.path().join("vault"));
    fs::create_dir(&plain).unwrap();
    put(&folder, "plan.md", b"plan");
    put(&folder, "sub/tickets.pdf", b"%PDF");
    bring_in(&Vault::open(&plain).unwrap(), &folder);
    let run_child = |data_home: &Path, fails: bool| {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        child
            .args([
                "--exact",
                "copy_check::tests::a_checked_folder_moves_to_the_desktop_trash_with_all_it_holds",
                "--test-threads=1",
            ])
            .env(TRASH_CHILD_FOLDER, &folder)
            .env(TRASH_CHILD_VAULT, &plain)
            .env("XDG_DATA_HOME", data_home);
        if fails {
            child.env(TRASH_CHILD_FAILS, "1");
        }
        let output = child.output().unwrap();
        let shown = String::from_utf8_lossy(&output.stdout).into_owned();
        assert!(output.status.success(), "{shown}");
        // A misspelt test name would run nothing and still succeed.
        assert!(shown.contains("test result: ok. 1 passed"), "{shown}");
    };

    // A trash that can't be made leaves the folder where it was.
    let blocked = root.path().join("data-file");
    fs::write(&blocked, "").unwrap();
    run_child(&blocked, true);
    assert_eq!(fs::read(folder.join("plan.md")).unwrap(), b"plan");

    run_child(&root.path().join("data"), false);
    assert!(!folder.exists());
    let trashed = root.path().join("data/Trash/files/notes");
    assert_eq!(fs::read(trashed.join("plan.md")).unwrap(), b"plan");
    assert_eq!(fs::read(trashed.join("sub/tickets.pdf")).unwrap(), b"%PDF");
    // The vault's copy is where it was.
    assert_eq!(fs::read(plain.join("plan.md")).unwrap(), b"plan");
}
