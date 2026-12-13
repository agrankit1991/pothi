// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `session.rs`. As its child module they reach its
//! private items.

use super::*;
use pothi_editor::Motion;
use std::fs;
use tempfile::TempDir;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

/// A vault in a fresh temporary folder holding `plan.md` ("plan") and
/// `other.md` ("other").
fn vault() -> (TempDir, Vault) {
    let folder = TempDir::new().unwrap();
    fs::write(folder.path().join("plan.md"), "plan").unwrap();
    fs::write(folder.path().join("other.md"), "other").unwrap();
    let vault = Vault::open(folder.path()).unwrap();
    (folder, vault)
}

/// Runs an effect's note work, as the app does off the UI thread, and
/// feeds the outcome back; returns what the session asks for next.
fn settle(session: &mut Session, vault: &Vault, effect: Option<Effect>) -> Option<Effect> {
    match effect {
        Some(Effect::Note(work)) => {
            let next = session.finish(work.run(vault));
            settle(session, vault, next)
        }
        other => other,
    }
}

/// The note work an effect asks for; panics on any other effect.
fn work(effect: Option<Effect>) -> NoteWork {
    match effect {
        Some(Effect::Note(work)) => work,
        other => panic!("expected note work, got {other:?}"),
    }
}

/// A session with `plan.md` open from `vault`.
fn with_plan(vault: &Vault) -> Session {
    let mut session = Session::new("welcome");
    let effect = session.request(Intent::Open(path("plan.md")));
    assert_eq!(settle(&mut session, vault, effect), None);
    session
}

/// Types `text` at the end of the document.
fn type_text(session: &mut Session, text: &str) {
    session.edit(Action::Move {
        motion: Motion::DocumentEnd,
        select: false,
    });
    session.edit(Action::Insert(text.into()));
}

/// `with_plan` plus an unsaved "!".
fn edited(vault: &Vault) -> Session {
    let mut session = with_plan(vault);
    type_text(&mut session, "!");
    session
}

fn on_disk(vault: &Vault, name: &str) -> String {
    fs::read_to_string(vault.root().join(name)).unwrap()
}

#[test]
fn a_new_session_shows_its_text_with_no_note() {
    let mut session = Session::new("welcome");
    assert_eq!(session.document().text(), "welcome");
    assert_eq!(session.note(), None);
    assert!(!session.is_dirty());
    assert_eq!(session.title(), "Welcome - Pothi");
    assert_eq!(session.save(), None);
    assert_eq!(session.request(Intent::Exit), Some(Effect::Exit));
}

#[test]
fn text_typed_with_no_note_open_is_not_dropped_unasked() {
    let mut session = Session::new("welcome");
    type_text(&mut session, " and my idea");
    session.edit(Action::Undo);
    session.edit(Action::Undo);
    session.edit(Action::Undo);
    assert_eq!(
        session.request(Intent::Exit),
        Some(Effect::Exit),
        "all undone"
    );
    session.edit(Action::Redo);
    session.edit(Action::Redo);
    session.edit(Action::Redo);
    // There is nowhere to save it, so Save does nothing...
    assert_eq!(session.save(), None);
    // ...and replacing it asks first.
    assert_eq!(session.request(Intent::Exit), None);
    assert_eq!(session.prompt(), Some(Prompt::UnsavedScratch));
    assert!(session.offers_discard());
    // Keep can't save it; it goes back to editing, like Cancel.
    assert_eq!(session.answer(Answer::Keep), None);
    assert_eq!(session.document().text(), "welcome and my idea");
    session.request(Intent::OpenVault("/notes".into()));
    assert_eq!(
        session.answer(Answer::Discard),
        Some(Effect::OpenVault("/notes".into()))
    );
}

#[test]
fn an_opened_note_replaces_the_text_and_starts_clean() {
    let (_folder, vault) = vault();
    let session = with_plan(&vault);
    assert_eq!(session.document().text(), "plan");
    assert_eq!(session.note(), Some(&path("plan.md")));
    assert!(!session.is_dirty());
    assert_eq!(session.title(), "\u{2068}plan\u{2069} - Pothi");
}

#[test]
fn an_edit_makes_the_note_dirty_and_the_title_says_so() {
    let (_folder, vault) = vault();
    let session = edited(&vault);
    assert!(session.is_dirty());
    assert_eq!(session.title(), "*\u{2068}plan\u{2069} - Pothi");
}

#[test]
fn a_clean_note_lets_every_request_through() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    assert_eq!(session.save(), None);
    assert_eq!(
        session.request(Intent::OpenVault("/notes".into())),
        Some(Effect::OpenVault("/notes".into()))
    );
    assert_eq!(session.request(Intent::Exit), Some(Effect::Exit));
    let open = session.request(Intent::Open(path("other.md")));
    assert!(
        matches!(&open, Some(Effect::Note(NoteWork::Load { path: p, .. })) if *p == path("other.md"))
    );
    assert_eq!(settle(&mut session, &vault, open), None);
    assert_eq!(session.document().text(), "other");
    assert_eq!(session.prompt(), None);
}

#[test]
fn opening_the_note_already_open_does_nothing() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    assert_eq!(session.request(Intent::Open(path("plan.md"))), None);
    assert_eq!(session.prompt(), None);
    assert_eq!(session.document().text(), "plan!");
}

#[test]
fn saving_writes_the_note_and_makes_it_clean() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let save = session.save();
    assert!(matches!(save, Some(Effect::Note(NoteWork::Save { .. }))));
    assert_eq!(settle(&mut session, &vault, save), None);
    assert_eq!(on_disk(&vault, "plan.md"), "plan!");
    assert!(!session.is_dirty());

    // The next save expects the version just written, so it succeeds.
    type_text(&mut session, "?");
    let save = session.save();
    assert_eq!(settle(&mut session, &vault, save), None);
    assert_eq!(on_disk(&vault, "plan.md"), "plan!?");
}

#[test]
fn a_note_with_windows_line_breaks_keeps_them() {
    let (_folder, vault) = vault();
    fs::write(vault.root().join("plan.md"), "plan\r\nmore").unwrap();
    let mut session = edited(&vault);
    let save = session.save();
    settle(&mut session, &vault, save);
    assert_eq!(on_disk(&vault, "plan.md"), "plan\r\nmore!");
}

#[test]
fn undoing_back_to_the_saved_text_makes_the_note_clean() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    session.edit(Action::Undo);
    assert!(!session.is_dirty());
    assert_eq!(session.title(), "\u{2068}plan\u{2069} - Pothi");
    session.edit(Action::Redo);
    let save = session.save();
    settle(&mut session, &vault, save);
    type_text(&mut session, "?");
    session.edit(Action::Undo);
    assert!(!session.is_dirty(), "back to what was saved");
    assert_eq!(session.request(Intent::Exit), Some(Effect::Exit));
}

#[test]
fn typing_during_a_save_keeps_the_note_dirty() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let save = work(session.save());
    type_text(&mut session, "more");
    assert_eq!(session.finish(save.run(&vault)), None);
    assert!(session.is_dirty());
    assert_eq!(on_disk(&vault, "plan.md"), "plan!");
}

#[test]
fn a_save_asked_for_during_a_save_follows_it() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let first = work(session.save());
    type_text(&mut session, "?");
    // A second save now would expect the old version and see a false
    // conflict, so it waits for the first.
    assert_eq!(session.save(), None);
    let next = session.finish(first.run(&vault));
    assert!(matches!(next, Some(Effect::Note(NoteWork::Save { .. }))));
    assert_eq!(settle(&mut session, &vault, next), None);
    assert_eq!(on_disk(&vault, "plan.md"), "plan!?");
    assert!(!session.is_dirty());
}

#[test]
fn unsaved_changes_stop_a_request_until_the_user_answers() {
    for intent in [
        Intent::Open(path("other.md")),
        Intent::OpenVault("/notes".into()),
        Intent::Exit,
    ] {
        let (_folder, vault) = vault();
        let mut session = edited(&vault);
        assert_eq!(session.request(intent.clone()), None);
        assert_eq!(session.prompt(), Some(Prompt::UnsavedChanges));
        assert!(session.offers_discard());
        assert!(session.has_waiting_request());
        // Saving waits for the answer.
        assert_eq!(session.save(), None);

        // Discarding goes ahead with what was asked.
        let effect = session.answer(Answer::Discard);
        match intent {
            Intent::Open(_) => assert!(matches!(effect, Some(Effect::Note(_)))),
            Intent::OpenVault(folder) => assert_eq!(effect, Some(Effect::OpenVault(folder))),
            Intent::Exit => assert_eq!(effect, Some(Effect::Exit)),
        }
        assert_eq!(session.prompt(), None);
        assert_eq!(on_disk(&vault, "plan.md"), "plan");
    }
}

#[test]
fn keeping_saves_first_then_goes_ahead() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    session.request(Intent::Open(path("other.md")));
    let save = session.answer(Answer::Keep);
    assert!(matches!(save, Some(Effect::Note(NoteWork::Save { .. }))));
    assert_eq!(settle(&mut session, &vault, save), None);
    assert_eq!(on_disk(&vault, "plan.md"), "plan!");
    assert_eq!(session.note(), Some(&path("other.md")));
    assert_eq!(session.document().text(), "other");
}

#[test]
fn a_request_waits_for_edits_made_while_its_save_ran() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    session.request(Intent::Exit);
    let save = work(session.answer(Answer::Keep));
    type_text(&mut session, "late");
    // The late edit is saved before Pothi exits.
    let next = session.finish(save.run(&vault));
    assert!(matches!(next, Some(Effect::Note(NoteWork::Save { .. }))));
    assert_eq!(settle(&mut session, &vault, next), Some(Effect::Exit));
    assert_eq!(on_disk(&vault, "plan.md"), "plan!late");
}

#[test]
fn a_save_that_lands_while_the_user_decides_leaves_the_question_open() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let save = work(session.save());
    session.request(Intent::Exit);
    assert_eq!(session.finish(save.run(&vault)), None);
    assert_eq!(session.prompt(), Some(Prompt::UnsavedChanges));
    // Everything is saved now, so keeping goes straight ahead.
    assert_eq!(session.answer(Answer::Keep), Some(Effect::Exit));
}

#[test]
fn exiting_waits_for_a_write_on_its_way() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let save = work(session.save());
    type_text(&mut session, "x");
    session.request(Intent::Exit);
    // "Don't save" lets the newest edit go, but the write already
    // running finishes before Pothi exits, so no temporary file is left.
    assert_eq!(session.answer(Answer::Discard), None);
    assert_eq!(session.finish(save.run(&vault)), Some(Effect::Exit));
    assert_eq!(on_disk(&vault, "plan.md"), "plan!");
}

#[test]
fn cancelling_keeps_editing_and_forgets_the_request() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    session.request(Intent::Exit);
    assert_eq!(session.answer(Answer::Cancel), None);
    assert_eq!(session.prompt(), None);
    assert!(!session.offers_discard());
    assert!(session.is_dirty());
    // A later save does not resume the forgotten request.
    let save = session.save();
    assert_eq!(settle(&mut session, &vault, save), None);
}

#[test]
fn an_answer_without_a_prompt_does_nothing() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    assert_eq!(session.answer(Answer::Keep), None);
    assert_eq!(Session::new("x").answer(Answer::Discard), None);
}

#[test]
fn a_note_changed_on_disk_asks_and_can_overwrite() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    fs::write(vault.root().join("plan.md"), "theirs").unwrap();
    session.request(Intent::Exit);
    let save = session.answer(Answer::Keep);
    assert_eq!(settle(&mut session, &vault, save), None);
    assert_eq!(session.prompt(), Some(Prompt::ChangedOnDisk));
    assert!(session.offers_discard());
    assert_eq!(on_disk(&vault, "plan.md"), "theirs");

    // Keeping overwrites; once that lands, the exit goes ahead.
    let overwrite = session.answer(Answer::Keep);
    assert!(matches!(
        overwrite,
        Some(Effect::Note(NoteWork::Overwrite { .. }))
    ));
    assert_eq!(settle(&mut session, &vault, overwrite), Some(Effect::Exit));
    assert_eq!(on_disk(&vault, "plan.md"), "plan!");
}

#[test]
fn a_note_changed_on_disk_can_be_reloaded_instead() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    fs::write(vault.root().join("plan.md"), "theirs").unwrap();
    let save = session.save();
    settle(&mut session, &vault, save);
    assert!(!session.has_waiting_request());

    let reload = session.answer(Answer::Discard);
    assert!(matches!(reload, Some(Effect::Note(NoteWork::Load { .. }))));
    assert_eq!(settle(&mut session, &vault, reload), None);
    assert_eq!(session.document().text(), "theirs");
    assert!(!session.is_dirty());
}

#[test]
fn a_request_made_during_a_conflict_waits_on_its_answer() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    fs::write(vault.root().join("plan.md"), "theirs").unwrap();
    let save = session.save();
    settle(&mut session, &vault, save);
    // Closing while the conflict is shown keeps that question.
    assert_eq!(session.request(Intent::Exit), None);
    assert_eq!(session.prompt(), Some(Prompt::ChangedOnDisk));
    assert!(session.has_waiting_request());
    // "Don't save" now goes ahead with closing.
    assert_eq!(session.answer(Answer::Discard), Some(Effect::Exit));
    assert_eq!(on_disk(&vault, "plan.md"), "theirs");
}

#[test]
fn a_note_deleted_on_disk_can_be_saved_again() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    fs::remove_file(vault.root().join("plan.md")).unwrap();
    let save = session.save();
    assert_eq!(settle(&mut session, &vault, save), None);
    assert_eq!(session.prompt(), Some(Prompt::DeletedOnDisk));
    // With no request waiting there is nothing to discard towards.
    assert!(!session.offers_discard());
    let overwrite = session.answer(Answer::Keep);
    assert_eq!(settle(&mut session, &vault, overwrite), None);
    assert_eq!(on_disk(&vault, "plan.md"), "plan!");
}

#[test]
fn a_note_deleted_on_disk_can_be_let_go_for_the_waiting_request() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    fs::remove_file(vault.root().join("plan.md")).unwrap();
    session.request(Intent::Open(path("other.md")));
    let save = session.answer(Answer::Keep);
    settle(&mut session, &vault, save);
    assert!(session.offers_discard());
    let open = session.answer(Answer::Discard);
    assert_eq!(settle(&mut session, &vault, open), None);
    assert_eq!(session.document().text(), "other");
    assert!(!vault.root().join("plan.md").exists());
}

#[test]
fn other_save_failures_are_reported_and_drop_the_request() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    session.request(Intent::Exit);
    let Some(Effect::Note(NoteWork::Save { ticket, .. })) = session.answer(Answer::Keep) else {
        panic!("keeping saves")
    };
    let failure = Outcome::Saved {
        ticket,
        text_id: session.document().text_id(),
        result: Err(SaveFailure::Other("disk full".into())),
    };
    assert_eq!(session.finish(failure), None);
    assert_eq!(session.error(), Some("disk full"));
    assert!(session.is_dirty());
    assert_eq!(session.prompt(), None);
    session.dismiss_error();
    assert_eq!(session.error(), None);
    // Saving works again after a failure.
    let save = session.save();
    assert_eq!(settle(&mut session, &vault, save), None);
    assert!(!session.is_dirty());
}

#[test]
fn a_note_that_fails_to_load_leaves_the_open_note_in_place() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    let open = session.request(Intent::Open(path("missing.md")));
    assert_eq!(settle(&mut session, &vault, open), None);
    assert!(
        session
            .error()
            .is_some_and(|error| error.starts_with("missing.md: "))
    );
    assert_eq!(session.note(), Some(&path("plan.md")));
    // Editing resumes once the load is over.
    type_text(&mut session, "!");
    assert_eq!(session.document().text(), "plan!");
}

#[test]
fn edits_and_saves_wait_while_a_note_loads_and_requests_go_ahead() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    session.request(Intent::Open(path("other.md")));
    let load = work(session.answer(Answer::Discard));
    type_text(&mut session, "lost?");
    assert_eq!(session.document().text(), "plan!");
    assert_eq!(session.save(), None);
    // The text is being replaced, so closing needs no question.
    assert_eq!(session.request(Intent::Exit), Some(Effect::Exit));
    session.finish(load.run(&vault));
    assert_eq!(session.document().text(), "other");
}

/// The review case: a slow save of a note lands after the note was let
/// go and reopened. Text ids restart with each opened note, so its id
/// can match the new edits by chance, and matching on path and id would
/// mark them saved.
#[test]
fn a_late_save_never_marks_a_reopened_note_saved() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let slow = work(session.save());
    session.request(Intent::Open(path("other.md")));
    let open = session.answer(Answer::Discard);
    settle(&mut session, &vault, open);
    let reopen = session.request(Intent::Open(path("plan.md")));
    settle(&mut session, &vault, reopen);
    type_text(&mut session, "Y");

    assert_eq!(session.finish(slow.run(&vault)), None);
    assert!(session.is_dirty(), "the new edit is still unsaved");
    assert_eq!(session.request(Intent::Exit), None);
    assert_eq!(session.prompt(), Some(Prompt::UnsavedChanges));
}

#[test]
fn a_save_asked_for_while_a_let_go_write_runs_follows_it() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let slow = work(session.save());
    session.request(Intent::Open(path("other.md")));
    let open = session.answer(Answer::Discard);
    settle(&mut session, &vault, open);
    type_text(&mut session, "!");
    // One write at a time: other.md waits for plan.md's write.
    assert_eq!(session.save(), None);
    let next = session.finish(slow.run(&vault));
    assert_eq!(settle(&mut session, &vault, next), None);
    assert_eq!(on_disk(&vault, "other.md"), "other!");
    assert!(!session.is_dirty());
}

/// The review case: results from the previous vault land after another
/// vault was opened; they must not touch the new vault's note.
#[test]
fn results_from_a_previous_vault_are_ignored() {
    let (_other_folder, other_vault) = vault();
    let (_folder, vault) = vault();
    fs::write(other_vault.root().join("plan.md"), "B text").unwrap();

    let mut session = edited(&vault);
    let slow_save = work(session.save());
    let slow_load = work(
        session
            .request(Intent::Open(path("other.md")))
            .or_else(|| session.answer(Answer::Discard)),
    );
    session.reset("welcome");
    let open = session.request(Intent::Open(path("plan.md")));
    settle(&mut session, &other_vault, open);
    type_text(&mut session, "!");

    session.finish(slow_load.run(&vault));
    session.finish(slow_save.run(&vault));
    assert_eq!(session.document().text(), "B text!");
    assert!(session.is_dirty());
    let save = session.save();
    assert_eq!(settle(&mut session, &other_vault, save), None);
    assert_eq!(on_disk(&other_vault, "plan.md"), "B text!");
    assert_eq!(session.prompt(), None, "no false conflict");
}

#[test]
fn a_load_overtaken_by_a_later_one_is_ignored() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    let first = session.request(Intent::Open(path("other.md")));
    let second = session.request(Intent::Open(path("plan.md")));
    settle(&mut session, &vault, second);
    settle(&mut session, &vault, first);
    assert_eq!(session.note(), Some(&path("plan.md")));
    assert_eq!(session.document().text(), "plan");
}

#[test]
fn resetting_and_failing_report_and_start_over() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    session.fail("no vault".into());
    assert_eq!(session.error(), Some("no vault"));
    session.reset("welcome");
    assert_eq!(session.document().text(), "welcome");
    assert_eq!(session.note(), None);
    assert_eq!(session.error(), None);
}

#[test]
fn vault_errors_map_to_what_the_session_does_about_them() {
    assert_eq!(
        SaveFailure::from(&VaultError::Changed("a.md".into())),
        SaveFailure::Changed
    );
    assert_eq!(
        SaveFailure::from(&VaultError::Deleted("a.md".into())),
        SaveFailure::Deleted
    );
    assert_eq!(
        SaveFailure::from(&VaultError::ReadOnly("a.md".into())),
        SaveFailure::Other("a.md is read-only".into())
    );
}
