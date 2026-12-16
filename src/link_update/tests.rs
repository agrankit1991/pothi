// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `link_update.rs`. As its child module they reach its
//! private items.

use super::*;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use tempfile::TempDir;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

/// A vault in a fresh temporary folder holding `notes` (path and text).
fn vault(notes: &[(&str, &str)]) -> (TempDir, Vault) {
    let folder = TempDir::new().unwrap();
    for (note, text) in notes {
        let file = folder.path().join(note);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    let vault = Vault::open(folder.path()).unwrap();
    (folder, vault)
}

/// Renames `from` to `to` in `vault` and updates the links, leaving out
/// `open_note`.
fn rename(vault: &Vault, from: &str, to: &str, open_note: Option<&str>) -> LinkUpdate {
    let files = files_in(vault).unwrap();
    vault.rename(&path(from), &path(to)).unwrap();
    let (from, to) = (path(from), path(to));
    let moves = FileMoves::new(files.iter().cloned(), |file| {
        file.rebased(&from, &to).unwrap_or_else(|| file.clone())
    });
    update_links(vault, &files, moves, open_note.map(path).as_ref())
}

fn text(folder: &TempDir, note: &str) -> String {
    fs::read_to_string(folder.path().join(note)).unwrap()
}

#[test]
fn embeds_follow_a_moved_image_and_images_are_never_rewritten() {
    let (folder, vault) = vault(&[
        ("pics/Shot.png", "[[Plan]] in an image's bytes"),
        ("Plan.md", "![[Shot.png]] and ![s](pics/Shot.png)"),
    ]);
    let update = rename(&vault, "pics/Shot.png", "pics/Screen.png", None);
    assert_eq!(update.updated, [path("Plan.md")]);
    assert_eq!(
        text(&folder, "Plan.md"),
        "![[Screen.png]] and ![s](Screen.png)"
    );

    let update = rename(&vault, "Plan.md", "Roadmap.md", None);
    assert_eq!(update.updated, []);
    assert_eq!(update.missed, []);
    assert_eq!(
        text(&folder, "pics/Screen.png"),
        "[[Plan]] in an image's bytes"
    );
}

#[test]
fn linking_notes_are_rewritten_and_keep_their_old_text_as_a_version() {
    let (folder, vault) = vault(&[
        ("Plan.md", "the plan"),
        ("a.md", "see [[Plan]]"),
        ("notes/b.md", "and [p](../Plan.md)"),
        ("c.md", "nothing here"),
        ("open.md", "[[Plan]] typed"),
    ]);
    let update = rename(&vault, "Plan.md", "Roadmap.md", Some("open.md"));
    // In the tree's order: folders first.
    assert_eq!(update.updated, [path("notes/b.md"), path("a.md")]);
    assert_eq!(update.missed, []);
    assert_eq!(text(&folder, "a.md"), "see [[Roadmap]]");
    // Rewritten as the shortest target naming the note (D38).
    assert_eq!(text(&folder, "notes/b.md"), "and [p](Roadmap.md)");
    assert_eq!(text(&folder, "c.md"), "nothing here");
    // The open note is the session's to point, in the editor.
    assert_eq!(text(&folder, "open.md"), "[[Plan]] typed");
    let versions = vault.versions(&path("a.md")).unwrap();
    assert_eq!(
        vault.read_version(&path("a.md"), &versions[0]).unwrap(),
        "see [[Plan]]"
    );
    assert_eq!(
        update.moves.path_after(&path("Plan.md")),
        &path("Roadmap.md")
    );
}

#[cfg(unix)]
#[test]
fn notes_that_cant_be_fixed_or_written_are_missed() {
    let (folder, vault) = vault(&[
        ("Plan.md", "the plan"),
        ("ref.md", "[r][x]\n\n[x]: Plan.md\n"),
        ("locked.md", "[[Plan]]"),
        ("binary.md", ""),
    ]);
    fs::write(folder.path().join("binary.md"), [0xff, 0xfe]).unwrap();
    let locked = folder.path().join("locked.md");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o400)).unwrap();
    let update = rename(&vault, "Plan.md", "Roadmap.md", None);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(update.updated, []);
    assert_eq!(update.missed, [path("locked.md"), path("ref.md")]);
    assert_eq!(text(&folder, "locked.md"), "[[Plan]]");
}

#[test]
fn a_vault_that_cant_be_listed_has_no_notes() {
    let (folder, vault) = vault(&[("Plan.md", "the plan")]);
    let root = folder.path().to_path_buf();
    drop(folder);
    assert!(!root.exists());
    assert_eq!(files_in(&vault), None);
}

#[test]
fn missed_names_show_a_few_and_count_the_rest() {
    let report = LinkReport {
        updated: Vec::new(),
        missed: vec![path("a.md"), path("b.md"), path("c.md"), path("d.md")],
    };
    assert_eq!(report.missed_names(3), ("a.md, b.md, c.md".into(), 1));
    assert_eq!(report.missed_names(9), ("a.md, b.md, c.md, d.md".into(), 0));
}
