// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `file_change.rs`. As its child module they reach its
//! private items.

use super::*;
use std::fs;
use tempfile::TempDir;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

#[test]
fn each_change_is_made_on_the_vault_and_failures_are_described() {
    let folder = TempDir::new().unwrap();
    let vault = Vault::open(folder.path()).unwrap();
    FileChange::CreateFolder(path("projects"))
        .run(&vault)
        .unwrap();
    FileChange::CreateNote(path("projects/plan.md"))
        .run(&vault)
        .unwrap();
    FileChange::Rename {
        from: path("projects/plan.md"),
        to: path("plan.md"),
    }
    .run(&vault)
    .unwrap();
    assert_eq!(
        fs::read_to_string(folder.path().join("plan.md")).unwrap(),
        ""
    );
    assert_eq!(
        FileChange::CreateNote(path("plan.md")).run(&vault),
        Err("plan.md already exists".into())
    );
    assert!(
        FileChange::Trash(path("missing.md"))
            .run(&vault)
            .is_err_and(|error| error.starts_with("missing.md: "))
    );
}

#[test]
fn paths_follow_a_rename_of_themselves_or_a_folder_above() {
    let rename = FileChange::Rename {
        from: path("projects"),
        to: path("archive/projects"),
    };
    assert_eq!(
        rename.follow(&path("projects/plan.md")),
        Some(path("archive/projects/plan.md"))
    );
    assert_eq!(
        rename.follow(&path("projects")),
        Some(path("archive/projects"))
    );
    assert_eq!(rename.follow(&path("other.md")), Some(path("other.md")));
}

#[test]
fn paths_inside_a_trashed_entry_are_gone_and_others_stay() {
    let trash = FileChange::Trash(path("projects"));
    assert_eq!(trash.follow(&path("projects/plan.md")), None);
    assert_eq!(trash.follow(&path("projects")), None);
    assert_eq!(trash.follow(&path("plan.md")), Some(path("plan.md")));
    for created in [
        FileChange::CreateNote(path("new.md")),
        FileChange::CreateFolder(path("new")),
    ] {
        assert_eq!(created.follow(&path("plan.md")), Some(path("plan.md")));
    }
}
