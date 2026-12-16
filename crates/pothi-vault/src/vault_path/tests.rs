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
fn a_relative_disk_path_names_a_vault_path_part_by_part() {
    let on_disk = Path::new("projects").join("pothi").join("plan.md");
    assert_eq!(
        VaultPath::from_disk(&on_disk),
        Some(path("projects/pothi/plan.md"))
    );
    assert_eq!(
        VaultPath::from_disk(&path("a/b.md").under(Path::new(""))),
        Some(path("a/b.md"))
    );
    assert_eq!(
        VaultPath::from_disk(Path::new("plan.md")),
        Some(path("plan.md"))
    );
    // Nothing that could leave the vault, and nothing empty.
    assert_eq!(VaultPath::from_disk(&Path::new("..").join("plan.md")), None);
    assert_eq!(VaultPath::from_disk(Path::new("/plan.md")), None);
    assert_eq!(VaultPath::from_disk(Path::new("")), None);
}

#[test]
fn a_path_is_placed_under_a_folder_part_by_part() {
    let folder = Path::new("notes");
    assert_eq!(
        path("projects/pothi/plan.md").under(folder),
        folder.join("projects").join("pothi").join("plan.md")
    );
    assert_eq!(path("plan.md").under(folder), folder.join("plan.md"));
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
    assert_eq!(top.extension(), None);
    assert_eq!(note.extension(), Some("MD"));
}

#[test]
fn an_image_is_known_by_its_extension_in_any_case() {
    for name in ["a.png", "b.JPG", "c.jpeg", "d.WebP", "e.bmp", "pics/f.png"] {
        assert!(path(name).is_image(), "{name}");
        assert!(!path(name).is_note(), "{name}");
    }
    for name in ["a.svg", "b.gif", "c.md", "png", "d.png.txt", ".png"] {
        assert!(!path(name).is_image(), "{name}");
    }
    assert_eq!(path("pics/f.png").stem(), "f.png");
}

#[test]
fn joining_takes_exactly_one_valid_component() {
    let folder = path("projects");
    assert_eq!(folder.join("plan.md"), Ok(path("projects/plan.md")));
    assert_eq!(folder.join("a/b"), Err(PathError::Component("a/b".into())));
    assert_eq!(folder.join(".."), Err(PathError::Component("..".into())));
}

#[test]
fn an_entry_is_within_itself_and_the_folders_above_it_only() {
    let note = path("projects/archive/old.md");
    assert!(note.is_within(&path("projects")));
    assert!(note.is_within(&path("projects/archive")));
    assert!(note.is_within(&note));
    assert!(
        !note.is_within(&path("projects/arch")),
        "a name prefix is not a folder"
    );
    assert!(!path("projects").is_within(&note));
}

#[test]
fn rebasing_follows_a_move_of_the_entry_or_a_folder_above_it() {
    let from = path("projects");
    let to = path("archive/work");
    assert_eq!(from.rebased(&from, &to), Some(to.clone()));
    assert_eq!(
        path("projects/plan.md").rebased(&from, &to),
        Some(path("archive/work/plan.md"))
    );
    assert_eq!(path("projectsX/plan.md").rebased(&from, &to), None);
    assert_eq!(path("plan.md").rebased(&from, &to), None);
}
