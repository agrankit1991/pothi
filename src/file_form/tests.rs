// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `file_form.rs`. As its child module they reach its
//! private items.

use super::*;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

fn entry(text: &str, kind: EntryKind) -> Entry {
    Entry {
        path: path(text),
        kind,
        modified: None,
    }
}

/// `projects/` holding `archive/` and `old.md`, plus `plan.md` at the top.
fn tree() -> Tree {
    Tree::from_entries(vec![
        entry("projects", EntryKind::Folder),
        entry("projects/archive", EntryKind::Folder),
        entry("projects/old.md", EntryKind::Note),
        entry("plan.md", EntryKind::Note),
    ])
}

fn named(mut form: FileForm, name: &str) -> FileForm {
    form.set_name(name.into());
    form
}

#[test]
fn a_new_note_gets_md_once_in_the_chosen_folder() {
    let form = named(FileForm::new_note(Some(path("projects"))), "  ideas ");
    assert_eq!(form.problem(&tree()), None);
    assert_eq!(
        form.change(&tree()),
        Some(FileChange::CreateNote(path("projects/ideas.md")))
    );
    for typed in ["ideas.md", "ideas.MD"] {
        let form = named(FileForm::new_note(None), typed);
        assert_eq!(
            form.change(&tree()),
            Some(FileChange::CreateNote(path("ideas.md")))
        );
    }
    // Only one `.md` is dropped.
    let form = named(FileForm::new_note(None), "a.md.md");
    assert_eq!(
        form.change(&tree()),
        Some(FileChange::CreateNote(path("a.md.md")))
    );
}

#[test]
fn a_new_folder_is_named_as_typed() {
    let mut form = named(FileForm::new_folder(None), "journal");
    assert_eq!(form.kept_extension(), None);
    assert_eq!(
        form.change(&tree()),
        Some(FileChange::CreateFolder(path("journal")))
    );
    form.choose_folder(&tree(), 1);
    assert_eq!(form.folder_index(&tree()), Some(1));
    assert_eq!(
        form.change(&tree()),
        Some(FileChange::CreateFolder(path("projects/journal")))
    );
}

#[test]
fn names_that_cannot_be_used_say_why() {
    for (typed, problem) in [
        ("", Problem::Empty),
        ("   ", Problem::Empty),
        ("a/b", Problem::Slash),
        ("two\nlines", Problem::Control),
        ("nul\0", Problem::Control),
        (".hidden", Problem::Hidden),
        ("..", Problem::Hidden),
        (".md", Problem::Hidden),
        ("plan", Problem::Taken),
    ] {
        let form = named(FileForm::new_note(None), typed);
        assert_eq!(form.problem(&tree()), Some(problem), "{typed:?}");
        assert_eq!(form.change(&tree()), None);
    }
    let folder = named(FileForm::new_folder(None), "projects");
    assert_eq!(folder.problem(&tree()), Some(Problem::Taken));
}

#[test]
fn renaming_starts_from_the_entry_and_needs_a_difference() {
    let mut form = FileForm::rename(entry("projects/old.md", EntryKind::Note));
    assert_eq!(form.name(), "old");
    assert_eq!(form.folder_index(&tree()), Some(1));
    assert_eq!(form.kept_extension().as_deref(), Some("md"));
    assert_eq!(form.problem(&tree()), Some(Problem::Unchanged));

    form.set_name("older".into());
    assert_eq!(
        form.change(&tree()),
        Some(FileChange::Rename {
            from: path("projects/old.md"),
            to: path("projects/older.md"),
        })
    );
    // Moving to the top, where `plan.md` is taken but `older.md` is free.
    form.choose_folder(&tree(), 0);
    assert_eq!(form.problem(&tree()), None);
    form.set_name("plan".into());
    assert_eq!(form.problem(&tree()), Some(Problem::Taken));
}

#[test]
fn an_image_keeps_its_own_extension_through_a_rename() {
    let mut form = FileForm::rename(entry("projects/Shot.PNG", EntryKind::Image));
    assert_eq!(form.name(), "Shot");
    assert_eq!(form.kept_extension().as_deref(), Some("PNG"));
    form.set_name("Screen".into());
    assert_eq!(
        form.change(&tree()),
        Some(FileChange::Rename {
            from: path("projects/Shot.PNG"),
            to: path("projects/Screen.PNG"),
        })
    );
    // A typed extension in another letter case is not doubled.
    form.set_name("Screen.png".into());
    assert_eq!(
        form.change(&tree()),
        Some(FileChange::Rename {
            from: path("projects/Shot.PNG"),
            to: path("projects/Screen.PNG"),
        })
    );
    let trash = FileForm::trash(entry("a.webp", EntryKind::Image));
    assert_eq!(trash.name(), "a");
    assert_eq!(
        folder_for_new(&entry("pics/a.webp", EntryKind::Image)),
        Some(path("pics"))
    );
}

#[test]
fn a_folder_being_moved_is_not_offered_as_its_own_destination() {
    let tree = tree();
    let note = FileForm::rename(entry("plan.md", EntryKind::Note));
    assert_eq!(
        note.folder_choices(&tree),
        [None, Some(path("projects")), Some(path("projects/archive"))]
    );
    let folder = FileForm::rename(entry("projects", EntryKind::Folder));
    assert_eq!(folder.folder_choices(&tree), [None]);
    let inner = FileForm::rename(entry("projects/archive", EntryKind::Folder));
    assert_eq!(inner.folder_choices(&tree), [None, Some(path("projects"))]);
}

#[test]
fn trashing_needs_only_confirmation() {
    let form = FileForm::trash(entry("projects", EntryKind::Folder));
    assert_eq!(form.name(), "projects");
    assert_eq!(form.kept_extension(), None);
    assert_eq!(
        form.purpose(),
        &Purpose::Trash(entry("projects", EntryKind::Folder))
    );
    assert_eq!(form.problem(&tree()), None);
    assert_eq!(
        form.change(&tree()),
        Some(FileChange::Trash(path("projects")))
    );
}

#[test]
fn only_a_real_extension_is_dropped() {
    assert_eq!(without_extension("plan.md", "md"), "plan");
    assert_eq!(without_extension("plan.Md", "md"), "plan");
    assert_eq!(without_extension("plan", "md"), "plan");
    assert_eq!(without_extension("md", "md"), "md");
    assert_eq!(without_extension(".md", "md"), ".md");
    assert_eq!(without_extension("planxmd", "md"), "planxmd");
    assert_eq!(without_extension("shot.JPEG", "jpeg"), "shot");
    // A cut that would land inside a multi-byte character finds no extension.
    assert_eq!(without_extension("\u{e9}ab", "md"), "\u{e9}ab");
}

#[test]
fn the_folder_is_picked_by_its_place_among_the_choices() {
    let tree = tree();
    let mut form = FileForm::new_note(None);
    assert_eq!(form.folder_index(&tree), Some(0));
    form.choose_folder(&tree, 2);
    assert_eq!(form.folder_index(&tree), Some(2));
    assert_eq!(
        named(form.clone(), "x").change(&tree),
        Some(FileChange::CreateNote(path("projects/archive/x.md")))
    );
    form.choose_folder(&tree, 9);
    assert_eq!(form.folder_index(&tree), Some(2));
    let gone = FileForm::new_note(Some(path("gone")));
    assert_eq!(gone.folder_index(&tree), None);
}

#[test]
fn new_entries_from_a_menu_go_in_the_folder_or_beside_the_note() {
    assert_eq!(
        folder_for_new(&entry("projects", EntryKind::Folder)),
        Some(path("projects"))
    );
    assert_eq!(
        folder_for_new(&entry("projects/old.md", EntryKind::Note)),
        Some(path("projects"))
    );
    assert_eq!(folder_for_new(&entry("plan.md", EntryKind::Note)), None);
}
