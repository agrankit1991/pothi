// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `vault_path.rs`. As its child module they reach its
//! private items.

use super::*;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

#[test]
fn paths_that_could_leave_the_vault_are_refused() {
    assert_eq!(VaultPath::new(""), Err(PathError::Empty));
    for (bad, part) in [
        ("../secret.md", ".."),
        ("notes/../../x.md", ".."),
        ("/etc/passwd", ""),
        ("notes//x.md", ""),
        ("notes/", ""),
        ("./x.md", "."),
        ("a\0b.md", "a\0b.md"),
    ] {
        assert_eq!(
            VaultPath::new(bad),
            Err(PathError::Component(part.into())),
            "{bad:?}"
        );
    }
}

#[test]
fn a_path_knows_its_name_parent_depth_and_kind() {
    let note = path("projects/2026/Plan.MD");
    assert_eq!(note.as_str(), "projects/2026/Plan.MD");
    assert_eq!(note.to_string(), "projects/2026/Plan.MD");
    assert_eq!(note.name(), "Plan.MD");
    assert_eq!(note.stem(), "Plan");
    assert_eq!(note.parent(), Some(path("projects/2026")));
    assert_eq!(note.depth(), 2);
    assert!(note.is_note());

    let top = path("inbox");
    assert_eq!(top.name(), "inbox");
    assert_eq!(top.stem(), "inbox");
    assert_eq!(top.parent(), None);
    assert_eq!(top.depth(), 0);
    assert!(!top.is_note());
    assert!(!path("notes.md.txt").is_note());
}

#[test]
fn joining_takes_exactly_one_valid_component() {
    let folder = path("projects");
    assert_eq!(folder.join("plan.md"), Ok(path("projects/plan.md")));
    assert_eq!(folder.join("a/b"), Err(PathError::Component("a/b".into())));
    assert_eq!(folder.join(".."), Err(PathError::Component("..".into())));
}

#[test]
fn a_path_lands_inside_the_vault_folder() {
    assert_eq!(
        path("projects/plan.md").under(Path::new("/vault")),
        PathBuf::from("/vault/projects/plan.md")
    );
}
