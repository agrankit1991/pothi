// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `plugin_notes.rs`, on a temporary vault.

use super::*;
use std::fs;
use tempfile::TempDir;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

/// A vault of `home.md` and `work/plan.md`, each with a task, and the
/// notes over it.
fn notes() -> (TempDir, PluginNotes) {
    let folder = TempDir::new().unwrap();
    fs::write(folder.path().join("home.md"), "- [ ] Buy milk\n").unwrap();
    fs::create_dir(folder.path().join("work")).unwrap();
    fs::write(folder.path().join("work/plan.md"), "# Plan\n- [ ] Write\n").unwrap();
    let notes = PluginNotes::new(Vault::open(folder.path()).unwrap());
    (folder, notes)
}

/// A view whose index holds `notes`, given as (path, text).
fn view(notes: &[(&str, &str)], open: Option<(&str, &str)>) -> VaultView {
    VaultView {
        index: Arc::new(Index::new(
            notes.iter().map(|&(note, text)| (path(note), text)),
        )),
        open: open.map(|(note, text)| (path(note), text.to_owned())),
    }
}

fn edit(note: &str, line: u32, expected: &str, replacement: &str) -> LineEdit {
    LineEdit::new(path(note), line, expected, replacement).unwrap()
}

#[test]
fn a_plugin_is_told_the_open_tasks_of_the_index_shown() {
    let (_folder, mut notes) = notes();
    assert_eq!(notes.open_tasks(), []);
    notes.show(view(
        &[
            ("home.md", "- [ ] Buy milk\n- [x] Done\n"),
            ("work/plan.md", "# Plan\n- [ ] Write\n"),
        ],
        None,
    ));
    let told: Vec<(String, u32, String)> = notes
        .open_tasks()
        .into_iter()
        .map(|task| (task.note.as_str().to_owned(), task.line, task.text))
        .collect();
    assert_eq!(
        told,
        [
            ("home.md".to_owned(), 0, "Buy milk".to_owned()),
            ("work/plan.md".to_owned(), 1, "Write".to_owned())
        ]
    );
}

#[test]
fn the_tasks_told_are_bounded() {
    let (_folder, mut notes) = notes();
    let many = "- [ ] again\n".repeat(TASKS_TOLD + 5);
    notes.show(view(&[("many.md", &many)], None));
    assert_eq!(notes.open_tasks().len(), TASKS_TOLD);
}

#[test]
fn a_notes_text_is_the_editors_when_open_and_the_files_otherwise() {
    let (_folder, mut notes) = notes();
    assert_eq!(
        notes.note_text(&path("home.md")).as_deref(),
        Ok("- [ ] Buy milk\n")
    );
    notes.show(view(&[], Some(("home.md", "- [ ] Buy oat milk\n"))));
    assert_eq!(
        notes.note_text(&path("home.md")).as_deref(),
        Ok("- [ ] Buy oat milk\n")
    );
    assert_eq!(
        notes.note_text(&path("work/plan.md")).as_deref(),
        Ok("# Plan\n- [ ] Write\n")
    );
    // The reason names nothing but what the plugin asked for.
    assert_eq!(
        notes.note_text(&path("away.md")),
        Err("the note cannot be read".to_owned())
    );
}

#[test]
fn an_edit_that_fits_is_kept_for_the_app_and_one_that_does_not_is_refused() {
    let (folder, mut notes) = notes();
    let tick = edit("work/plan.md", 1, "[ ] Write", "[x] Write");
    assert_eq!(notes.replace_on_line(tick.clone()), Ok(()));
    let stale = "the line does not hold the expected text exactly once".to_owned();
    assert_eq!(
        notes.replace_on_line(edit("work/plan.md", 0, "[ ] Write", "[x] Write")),
        Err(stale.clone())
    );
    assert_eq!(
        notes.replace_on_line(edit("away.md", 0, "a", "b")),
        Err("the note cannot be read".to_owned())
    );
    // Nothing was written: the app makes the edit.
    assert_eq!(
        fs::read_to_string(folder.path().join("work/plan.md")).unwrap(),
        "# Plan\n- [ ] Write\n"
    );
    assert_eq!(notes.take_asked(), [tick]);
    assert_eq!(notes.take_asked(), []);

    // The open note is checked as the editor holds it, not as its file.
    notes.show(view(&[], Some(("home.md", "- [x] Buy milk\n"))));
    assert_eq!(
        notes.replace_on_line(edit("home.md", 0, "[ ] Buy milk", "[x] Buy milk")),
        Err(stale)
    );
    assert_eq!(
        notes.replace_on_line(edit("home.md", 0, "[x] Buy milk", "[ ] Buy milk")),
        Ok(())
    );
    assert_eq!(notes.take_asked().len(), 1);
}

#[test]
fn what_was_shown_outlasts_a_call_that_panicked() {
    let (_folder, mut notes) = notes();
    notes.show(view(&[("home.md", "- [ ] Buy milk\n")], None));
    let shared = notes.clone();
    let panicked = std::thread::spawn(move || {
        let _held = shared.seen.lock().unwrap();
        panic!("a call went wrong while holding what is shared");
    })
    .join();
    assert!(panicked.is_err());
    assert_eq!(notes.open_tasks().len(), 1);
}
