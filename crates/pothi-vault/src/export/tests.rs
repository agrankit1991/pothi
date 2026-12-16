// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `export.rs`: exports from plain and encrypted vaults on
//! temporary folders, to hold that an export writes what the vault lists
//! as plain private files, replaces nothing, and leaves the vault as it
//! was.

use super::*;
use crate::{Password, Stretching};
#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt, symlink};
use tempfile::TempDir;

/// An encrypted vault holding two notes, an image and an empty folder,
/// and a folder outside it to export into.
fn vault_and_outside() -> (TempDir, Vault, PathBuf) {
    let home = TempDir::new().unwrap();
    let root = fs::canonicalize(home.path()).unwrap();
    let (vault, _) = Vault::create_encrypted(
        &root.join("private"),
        &Password::new("correct horse".to_owned()),
        Stretching::Minimal,
    )
    .unwrap();
    vault.create_folder(&path("projects")).unwrap();
    vault.create_folder(&path("projects/empty")).unwrap();
    vault.create_file(&path("plan.md"), b"plan").unwrap();
    vault
        .create_file(
            &path("projects/idea.md"),
            "\u{92f}\u{94b}\u{91c}\u{928}\u{93e}".as_bytes(),
        )
        .unwrap();
    vault
        .create_file(&path("projects/dot.png"), &[0x89, b'P', b'N', b'G', 0, 255])
        .unwrap();
    let outside = root.join("outside");
    fs::create_dir(&outside).unwrap();
    (home, vault, outside)
}

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

/// Runs `export` to its end.
fn run(mut export: Export) -> ExportReport {
    while export.step() {}
    export.into_report()
}

/// Every file and folder under `folder`, by its path from it, sorted; a
/// folder's path ends with a slash.
fn under(folder: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(next) = pending.pop() {
        for entry in fs::read_dir(&next).unwrap().flatten() {
            let from = entry
                .path()
                .strip_prefix(folder)
                .unwrap()
                .display()
                .to_string();
            if entry.file_type().unwrap().is_dir() {
                pending.push(entry.path());
                found.push(format!("{from}/"));
            } else {
                found.push(from);
            }
        }
    }
    found.sort();
    found
}

#[cfg(unix)]
fn mode(place: &Path) -> u32 {
    fs::metadata(place).unwrap().permissions().mode() & 0o777
}

#[cfg(unix)]
#[test]
fn a_whole_vault_is_written_as_plain_private_files_in_one_new_folder() {
    let (_home, vault, outside) = vault_and_outside();
    let export = Export::of(vault.clone(), None, &outside).unwrap();
    let target = outside.join("private-exported");
    assert_eq!(export.target(), target);
    assert!(!target.exists(), "nothing is written before the first step");

    let mut export = export;
    assert!(export.step());
    assert_eq!(export.report().written(), 1);
    let report = run(export);
    assert_eq!((report.notes, report.images, report.folders), (2, 1, 3));
    assert_eq!(report.written(), 6);
    assert_eq!(report.not_written_count, 0);
    assert_eq!(
        under(&target),
        [
            "plan.md",
            "projects/",
            "projects/dot.png",
            "projects/empty/",
            "projects/idea.md"
        ]
    );
    assert_eq!(fs::read(target.join("plan.md")).unwrap(), b"plan");
    assert_eq!(
        fs::read_to_string(target.join("projects/idea.md")).unwrap(),
        "\u{92f}\u{94b}\u{91c}\u{928}\u{93e}"
    );
    assert_eq!(
        fs::read(target.join("projects/dot.png")).unwrap(),
        [0x89, b'P', b'N', b'G', 0, 255]
    );
    // What left the vault is its owner's alone.
    assert_eq!(mode(&target), 0o700);
    assert_eq!(mode(&target.join("projects")), 0o700);
    assert_eq!(mode(&target.join("plan.md")), 0o600);
    // The vault is as it was.
    assert_eq!(vault.read(&path("plan.md")).unwrap().text, "plan");
    assert_eq!(vault.scan().unwrap().entries().len(), 5);
}

#[cfg(unix)]
#[test]
fn a_folder_or_a_file_is_written_under_its_own_name_numbered_when_taken() {
    let (_home, vault, outside) = vault_and_outside();
    let folder = path("projects");
    let report = run(Export::of(vault.clone(), Some(&folder), &outside).unwrap());
    assert_eq!((report.notes, report.images, report.folders), (1, 1, 2));
    assert_eq!(
        under(&outside),
        [
            "projects/",
            "projects/dot.png",
            "projects/empty/",
            "projects/idea.md"
        ]
    );

    // A second export goes beside the first and replaces nothing.
    fs::write(outside.join("projects/idea.md"), "edited outside").unwrap();
    let again = Export::of(vault.clone(), Some(&folder), &outside).unwrap();
    assert_eq!(again.target(), outside.join("projects 1"));
    run(again);
    assert_eq!(
        fs::read_to_string(outside.join("projects/idea.md")).unwrap(),
        "edited outside"
    );
    assert!(outside.join("projects 1/idea.md").is_file());

    let note = path("projects/idea.md");
    let report = run(Export::of(vault.clone(), Some(&note), &outside).unwrap());
    assert_eq!((report.notes, report.images, report.folders), (1, 0, 0));
    assert!(outside.join("idea.md").is_file());
    // A link of that name counts as taken and is never written through.
    fs::remove_file(outside.join("idea.md")).unwrap();
    symlink(outside.join("elsewhere.md"), outside.join("idea.md")).unwrap();
    let numbered = Export::of(vault.clone(), Some(&note), &outside).unwrap();
    assert_eq!(numbered.target(), outside.join("idea 1.md"));
    run(numbered);
    assert!(!outside.join("elsewhere.md").exists());

    let image = path("projects/dot.png");
    let report = run(Export::of(vault, Some(&image), &outside).unwrap());
    assert_eq!((report.notes, report.images), (0, 1));
    assert_eq!(mode(&outside.join("dot.png")), 0o600);
}

#[test]
fn a_place_that_cannot_take_an_export_is_refused_before_anything_is_written() {
    let (_home, vault, outside) = vault_and_outside();
    let of = |what: Option<&VaultPath>, into: &Path| Export::of(vault.clone(), what, into);
    assert!(matches!(
        of(None, &outside.join("missing")),
        Err(VaultError::Io { .. })
    ));
    fs::write(outside.join("a-file"), "").unwrap();
    assert!(matches!(
        of(None, &outside.join("a-file")),
        Err(VaultError::NotAFolder(_))
    ));
    // Plain files never go into the vault's own folder.
    assert!(matches!(
        of(None, vault.folder()),
        Err(VaultError::IntoItself(_))
    ));
    assert!(matches!(
        of(Some(&path("gone.md")), &outside),
        Err(VaultError::Deleted(name)) if name == "gone.md"
    ));
    fs::write(outside.join("plan.md"), "").unwrap();
    for number in 1..=LAST_NUMBER {
        fs::write(outside.join(format!("plan {number}.md")), "").unwrap();
    }
    assert!(matches!(
        of(Some(&path("plan.md")), &outside),
        Err(VaultError::Exists(name)) if name == "plan.md"
    ));
    assert_eq!(fs::read(outside.join("plan.md")).unwrap(), b"");
}

#[test]
fn what_cannot_be_written_is_reported_and_the_rest_goes_on() {
    let (_home, vault, outside) = vault_and_outside();
    // The name the export settled on is taken before it starts: nothing is
    // written, since there is nowhere to write it.
    let export = Export::of(vault.clone(), None, &outside).unwrap();
    fs::write(export.target(), "in the way").unwrap();
    let target = export.target().to_path_buf();
    let report = run(export);
    assert_eq!(report.written(), 0);
    assert_eq!(report.not_written_count, 1);
    assert_eq!(report.not_written[0].place, target);
    assert_eq!(fs::read_to_string(&target).unwrap(), "in the way");

    // A note that left the vault since it was listed is the one entry
    // missing.
    let export = Export::of(vault.clone(), Some(&path("projects")), &outside).unwrap();
    vault
        .rename(&path("projects/idea.md"), &path("moved.md"))
        .unwrap();
    let report = run(export);
    assert_eq!((report.notes, report.images, report.folders), (0, 1, 2));
    assert_eq!(report.not_written_count, 1);
    assert_eq!(
        report.not_written[0].place,
        outside.join("projects/idea.md")
    );
}

#[test]
fn a_plain_vault_exports_the_same_way_and_a_report_lists_a_bounded_number() {
    let home = TempDir::new().unwrap();
    let root = fs::canonicalize(home.path()).unwrap();
    fs::create_dir(root.join("notes")).unwrap();
    fs::create_dir(root.join("outside")).unwrap();
    let vault = Vault::open(&root.join("notes")).unwrap();
    for number in 0..LISTED_NOT_WRITTEN + 3 {
        vault
            .create_file(&path(&format!("note-{number}.md")), b"text")
            .unwrap();
    }
    let report = run(Export::of(vault.clone(), None, &root.join("outside")).unwrap());
    assert_eq!(report.notes, LISTED_NOT_WRITTEN + 3);
    assert!(root.join("outside/notes-exported/note-0.md").is_file());

    // Every note goes missing from the vault before the next export runs.
    let export = Export::of(vault.clone(), None, &root.join("outside")).unwrap();
    assert_eq!(export.target(), root.join("outside/notes-exported 1"));
    for entry in fs::read_dir(root.join("notes")).unwrap().flatten() {
        fs::remove_file(entry.path()).unwrap();
    }
    let report = run(export);
    assert_eq!(report.folders, 1);
    assert_eq!(report.not_written.len(), LISTED_NOT_WRITTEN);
    assert_eq!(report.not_written_count, LISTED_NOT_WRITTEN + 3);
}
