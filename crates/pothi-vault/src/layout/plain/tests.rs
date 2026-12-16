// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `plain.rs`. As its child module they reach its private
//! items.

use super::*;
use std::ffi::OsStr;
#[cfg(unix)]
use std::os::unix::ffi::OsStrExt;
#[cfg(unix)]
use std::os::unix::fs::symlink;
use tempfile::TempDir;

#[cfg(target_os = "linux")]
#[test]
fn entries_are_listed_under_their_own_names_with_what_they_are() {
    let folder = TempDir::new().unwrap();
    let root = folder.path();
    fs::write(root.join("Plan.md"), "plan").unwrap();
    fs::create_dir(root.join("projects")).unwrap();
    symlink(root.join("Plan.md"), root.join("link.md")).unwrap();
    // A name that is not UTF-8 can't be a vault path and is left out.
    fs::write(root.join(OsStr::from_bytes(b"bad-\xff.md")), "").unwrap();
    let mut listed = Plain.entries(root).unwrap();
    listed.sort_by(|one, other| one.name.cmp(&other.name));
    let seen: Vec<(&str, bool, bool, bool)> = listed
        .iter()
        .map(|item| {
            (
                item.name.as_str(),
                item.kind.is_file(),
                item.kind.is_dir(),
                item.kind.is_symlink(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("Plan.md", true, false, false),
            ("link.md", false, false, true),
            ("projects", false, true, false),
        ]
    );
    assert_eq!(listed[0].path, root.join("Plan.md"));
    assert!(Plain.entries(&root.join("missing")).is_err());
}

#[test]
fn names_and_bytes_are_the_entry_s_own() {
    let folder = TempDir::new().unwrap();
    let root = folder.path();
    assert_eq!(Plain.place(root, "Plan.md").unwrap(), root.join("Plan.md"));
    assert_eq!(&*Plain.stored("Plan.md", b"plan").unwrap(), b"plan");
    assert_eq!(Plain.contents(b"plan".to_vec()).unwrap(), b"plan");
    Plain.name_folder(&root.join("anything"), "name").unwrap();
    assert!(!root.join("anything").exists());
}

#[test]
fn a_rename_moves_the_entry_and_replaces_nothing() {
    let folder = TempDir::new().unwrap();
    let root = folder.path();
    fs::create_dir(root.join("projects")).unwrap();
    fs::write(root.join("Plan.md"), "plan").unwrap();
    fs::write(root.join("projects/Taken.md"), "taken").unwrap();
    let refused = Plain
        .rename(&root.join("Plan.md"), &root.join("projects"), "Taken.md")
        .unwrap_err();
    assert_eq!(refused.kind(), io::ErrorKind::AlreadyExists);
    Plain
        .rename(&root.join("Plan.md"), &root.join("projects"), "Moved.md")
        .unwrap();
    assert_eq!(
        fs::read_to_string(root.join("projects/Moved.md")).unwrap(),
        "plan"
    );
    assert_eq!(
        fs::read_to_string(root.join("projects/Taken.md")).unwrap(),
        "taken"
    );
}

#[test]
fn only_an_empty_folder_is_removed() {
    let folder = TempDir::new().unwrap();
    let root = folder.path();
    fs::create_dir_all(root.join("full")).unwrap();
    fs::create_dir_all(root.join("empty")).unwrap();
    fs::write(root.join("full/Plan.md"), "plan").unwrap();
    assert!(Plain.remove_empty_folder(&root.join("full")).is_err());
    Plain.remove_empty_folder(&root.join("empty")).unwrap();
    assert!(root.join("full/Plan.md").exists());
    assert!(!root.join("empty").exists());
}
