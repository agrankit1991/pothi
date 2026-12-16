// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `state_file.rs`. As its child module they reach its
//! private items.

use super::*;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;
use tempfile::TempDir;

fn place(note: Option<&str>) -> LastPlace {
    LastPlace {
        vault: PathBuf::from("/home/someone/notes"),
        note: note.map(|note| VaultPath::new(note).unwrap()),
        tabs: Vec::new(),
    }
}

/// The entries in `folder`, by name.
fn entries(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn the_state_folder_is_named_for_pothi() {
    assert!(folder().is_some_and(|folder| folder.ends_with("pothi")));
    assert!(path(Path::new("/state/pothi")).ends_with("pothi/state.toml"));
}

#[test]
fn a_saved_place_reads_back() {
    let root = TempDir::new().unwrap();
    let file = path(&root.path().join("pothi"));
    for remembered in [place(Some("projects/plan.md")), place(None)] {
        save(&file, &remembered).unwrap();
        assert_eq!(load(&file), Some(remembered));
    }
    // Saving again replaced the file, leaving nothing else behind.
    assert_eq!(entries(&root.path().join("pothi")), ["state.toml"]);
}

#[cfg(unix)]
#[test]
fn the_folder_and_file_are_the_users_alone() {
    let root = TempDir::new().unwrap();
    let folder = root.path().join("pothi");
    save(&path(&folder), &place(None)).unwrap();
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&folder), 0o700);
    assert_eq!(mode(&path(&folder)), 0o600);
}

#[test]
fn nothing_is_remembered_without_a_readable_file() {
    let root = TempDir::new().unwrap();
    let file = path(root.path());
    assert_eq!(load(&file), None);
    fs::write(&file, "vault = [not toml").unwrap();
    assert_eq!(load(&file), None);
    // A folder in the file's place can't be read as text.
    let folder = root.path().join("folder");
    fs::create_dir(&folder).unwrap();
    assert_eq!(load(&folder), None);
}

#[test]
fn an_unsafe_note_path_is_dropped_and_the_vault_kept() {
    let root = TempDir::new().unwrap();
    let file = path(root.path());
    fs::write(&file, "vault = \"/notes\"\nnote = \"../outside.md\"\n").unwrap();
    assert_eq!(
        load(&file),
        Some(LastPlace {
            vault: PathBuf::from("/notes"),
            note: None,
            tabs: Vec::new(),
        })
    );
}

#[test]
fn tabs_are_remembered_in_order_and_unsafe_ones_dropped() {
    let root = TempDir::new().unwrap();
    let file = path(root.path());
    let tabs = |names: &[&str]| -> Vec<VaultPath> {
        names
            .iter()
            .map(|name| VaultPath::new(name).unwrap())
            .collect()
    };
    let with_tabs = LastPlace {
        tabs: tabs(&["b.md", "projects/a.md"]),
        ..place(Some("b.md"))
    };
    save(&file, &with_tabs).unwrap();
    assert_eq!(load(&file), Some(with_tabs));

    // A file written before tabs holds none, and a path that leads out
    // of the vault is no tab.
    fs::write(&file, "vault = \"/notes\"\nnote = \"b.md\"\n").unwrap();
    assert_eq!(load(&file).map(|place| place.tabs.len()), Some(0));
    fs::write(
        &file,
        "vault = \"/notes\"\ntabs = [\"a.md\", \"../out.md\", \"\", \"c.md\"]\n",
    )
    .unwrap();
    assert_eq!(
        load(&file).map(|place| place.tabs),
        Some(tabs(&["a.md", "c.md"]))
    );
}

#[test]
fn a_save_that_fails_leaves_no_temporary_file() {
    let root = TempDir::new().unwrap();
    // A folder stands where the file would go, so the rename fails.
    let file = path(root.path());
    fs::create_dir(&file).unwrap();
    fs::write(file.join("inside"), "").unwrap();
    assert!(save(&file, &place(None)).is_err());
    assert_eq!(entries(root.path()), ["state.toml"]);
    // A path with no folder can't be saved at all.
    assert!(save(Path::new(""), &place(None)).is_err());
}

#[cfg(target_os = "linux")]
#[test]
fn a_vault_path_toml_cannot_hold_is_refused() {
    use std::os::unix::ffi::OsStrExt as _;
    let root = TempDir::new().unwrap();
    let odd = LastPlace {
        vault: PathBuf::from(std::ffi::OsStr::from_bytes(b"/notes\xff")),
        note: None,
        tabs: Vec::new(),
    };
    let refused = save(&path(root.path()), &odd).unwrap_err();
    assert_eq!(refused.kind(), io::ErrorKind::InvalidData);
}

#[test]
fn an_encrypted_vaults_notes_are_never_remembered() {
    use pothi_vault::{Password, Stretching};
    let note = VaultPath::new("projects/Plan.md").unwrap();

    let plain_folder = TempDir::new().unwrap();
    let plain = Vault::open(plain_folder.path()).unwrap();
    let tabs = [note.clone(), VaultPath::new("b.md").unwrap()];
    let kept = LastPlace::of(&plain, Some(&note), &tabs);
    assert_eq!(kept.vault, plain.folder());
    assert_eq!(kept.note, Some(note.clone()));
    assert_eq!(kept.tabs, tabs);
    assert_eq!(LastPlace::of(&plain, None, &[]).note, None);

    let home = TempDir::new().unwrap();
    let folder = home.path().join("vault");
    let password = Password::new("correct horse".to_owned());
    let (sealed, _) = Vault::create_encrypted(&folder, &password, Stretching::Minimal).unwrap();
    let kept = LastPlace::of(&sealed, Some(&note), &tabs);
    assert_eq!(
        kept.vault,
        std::fs::canonicalize(&folder).unwrap(),
        "the folder the user opened"
    );
    assert_eq!(kept.note, None);
    assert_eq!(kept.tabs.len(), 0);
}
