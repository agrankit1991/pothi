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
        Some(Effect::Work(work)) => {
            let next = session.finish(work.run(vault));
            settle(session, vault, next)
        }
        other => other,
    }
}

/// The note work an effect asks for; panics on any other effect.
fn work(effect: Option<Effect>) -> VaultWork {
    match effect {
        Some(Effect::Work(work)) => work,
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
    assert!(opens_vault(
        session.answer(Answer::Discard).as_ref(),
        "/notes"
    ));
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
    assert!(opens_vault(
        session.request(Intent::OpenVault("/notes".into())).as_ref(),
        "/notes"
    ));
    assert_eq!(session.request(Intent::Exit), Some(Effect::Exit));
    let open = session.request(Intent::Open(path("other.md")));
    assert!(
        matches!(&open, Some(Effect::Work(VaultWork::Load { path: p, .. })) if *p == path("other.md"))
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
    assert!(matches!(save, Some(Effect::Work(VaultWork::Save { .. }))));
    assert_eq!(settle(&mut session, &vault, save), None);
    assert_eq!(on_disk(&vault, "plan.md"), "plan!");
    assert!(!session.is_dirty());

    // The next save expects the fingerprint just written, so it succeeds.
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
    // A second save now would expect the old fingerprint and see a false
    // conflict, so it waits for the first.
    assert_eq!(session.save(), None);
    let next = session.finish(first.run(&vault));
    assert!(matches!(next, Some(Effect::Work(VaultWork::Save { .. }))));
    assert_eq!(settle(&mut session, &vault, next), None);
    assert_eq!(on_disk(&vault, "plan.md"), "plan!?");
    assert!(!session.is_dirty());
}

#[test]
fn leaving_an_edited_note_saves_it_first_then_goes_ahead() {
    for intent in [
        Intent::Open(path("other.md")),
        Intent::CloseTab(None),
        Intent::OpenVault("/notes".into()),
        Intent::Lock,
        Intent::Exit,
    ] {
        let (_folder, vault) = vault();
        let mut session = edited(&vault);
        let save = session.request(intent.clone());
        assert!(matches!(save, Some(Effect::Work(VaultWork::Save { .. }))));
        assert!(session.has_waiting_request());
        let effect = settle(&mut session, &vault, save);
        match intent {
            Intent::Open(_) => {
                assert_eq!(effect, None);
                assert_eq!(session.note(), Some(&path("other.md")));
            }
            Intent::CloseTab(_) => {
                assert_eq!(effect, None);
                assert_eq!(session.note(), None);
                assert_eq!(session.tabs().len(), 0);
            }
            Intent::OpenVault(folder) => {
                assert!(opens_vault(effect.as_ref(), folder.to_str().unwrap()));
            }
            Intent::Lock => assert_eq!(effect, Some(Effect::Lock)),
            Intent::Exit => assert_eq!(effect, Some(Effect::Exit)),
        }
        assert_eq!(session.prompt(), None);
        assert_eq!(on_disk(&vault, "plan.md"), "plan!");
    }
}

/// `edited`, with `plan.md` made read-only so saving it fails.
#[cfg(unix)]
fn locked(vault: &Vault) -> Session {
    use std::os::unix::fs::PermissionsExt as _;
    let session = edited(vault);
    let file = vault.root().join("plan.md");
    fs::set_permissions(file, fs::Permissions::from_mode(0o444)).unwrap();
    session
}

#[cfg(unix)]
fn unlock(vault: &Vault) {
    use std::os::unix::fs::PermissionsExt as _;
    let file = vault.root().join("plan.md");
    fs::set_permissions(file, fs::Permissions::from_mode(0o644)).unwrap();
}

#[cfg(unix)]
#[test]
fn a_failed_save_asks_before_leaving_and_trying_again_saves() {
    let (_folder, vault) = vault();
    let mut session = locked(&vault);
    let save = session.request(Intent::Open(path("other.md")));
    assert_eq!(settle(&mut session, &vault, save), None);
    assert_eq!(session.prompt(), Some(Prompt::SaveFailed));
    assert_eq!(session.error(), Some("plan.md is read-only"));
    assert!(session.offers_discard());
    assert_eq!(session.note(), Some(&path("plan.md")));

    unlock(&vault);
    let again = session.answer(Answer::Keep);
    assert!(matches!(again, Some(Effect::Work(VaultWork::Save { .. }))));
    assert_eq!(settle(&mut session, &vault, again), None);
    assert_eq!(on_disk(&vault, "plan.md"), "plan!");
    assert_eq!(session.note(), Some(&path("other.md")));
}

#[cfg(unix)]
#[test]
fn letting_go_after_a_failed_save_goes_ahead_unsaved() {
    let (_folder, vault) = vault();
    let mut session = locked(&vault);
    let save = session.request(Intent::Exit);
    assert_eq!(settle(&mut session, &vault, save), None);
    assert_eq!(session.answer(Answer::Discard), Some(Effect::Exit));
    assert_eq!(on_disk(&vault, "plan.md"), "plan");
}

#[cfg(unix)]
#[test]
fn a_failed_save_with_nothing_waiting_only_reports() {
    let (_folder, vault) = vault();
    let mut session = locked(&vault);
    let save = session.save();
    assert_eq!(settle(&mut session, &vault, save), None);
    assert_eq!(session.prompt(), None);
    assert_eq!(session.error(), Some("plan.md is read-only"));
    assert!(session.is_dirty());
}

#[test]
fn a_request_waits_for_edits_made_while_its_save_ran() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let save = work(session.request(Intent::Exit));
    type_text(&mut session, "late");
    // The late edit is saved before Pothi exits.
    let next = session.finish(save.run(&vault));
    assert!(matches!(next, Some(Effect::Work(VaultWork::Save { .. }))));
    assert_eq!(settle(&mut session, &vault, next), Some(Effect::Exit));
    assert_eq!(on_disk(&vault, "plan.md"), "plan!late");
}

#[test]
fn leaving_while_a_save_runs_waits_for_it() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let save = work(session.save());
    assert_eq!(session.request(Intent::Exit), None);
    assert_eq!(session.finish(save.run(&vault)), Some(Effect::Exit));
    assert_eq!(on_disk(&vault, "plan.md"), "plan!");
}

#[test]
fn exiting_saves_edits_made_while_a_save_runs() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let save = work(session.save());
    type_text(&mut session, "x");
    assert_eq!(session.request(Intent::Exit), None);
    let next = session.finish(save.run(&vault));
    assert!(matches!(next, Some(Effect::Work(VaultWork::Save { .. }))));
    assert_eq!(settle(&mut session, &vault, next), Some(Effect::Exit));
    assert_eq!(on_disk(&vault, "plan.md"), "plan!x");
}

#[cfg(unix)]
#[test]
fn cancelling_keeps_editing_and_forgets_the_request() {
    let (_folder, vault) = vault();
    let mut session = locked(&vault);
    let save = session.request(Intent::Exit);
    settle(&mut session, &vault, save);
    assert_eq!(session.answer(Answer::Cancel), None);
    assert_eq!(session.prompt(), None);
    assert!(!session.offers_discard());
    assert!(session.is_dirty());
    // A later save does not resume the forgotten request.
    unlock(&vault);
    let save = session.save();
    assert_eq!(settle(&mut session, &vault, save), None);
    assert_eq!(on_disk(&vault, "plan.md"), "plan!");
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
    let save = session.request(Intent::Exit);
    assert_eq!(settle(&mut session, &vault, save), None);
    assert_eq!(session.prompt(), Some(Prompt::ChangedOnDisk));
    assert!(session.offers_discard());
    assert_eq!(on_disk(&vault, "plan.md"), "theirs");

    // Keeping overwrites; once that lands, the exit goes ahead.
    let overwrite = session.answer(Answer::Keep);
    assert!(matches!(
        overwrite,
        Some(Effect::Work(VaultWork::Overwrite { .. }))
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
    assert!(matches!(reload, Some(Effect::Work(VaultWork::Load { .. }))));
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
    let save = session.request(Intent::Open(path("other.md")));
    settle(&mut session, &vault, save);
    assert!(session.offers_discard());
    let open = session.answer(Answer::Discard);
    assert_eq!(settle(&mut session, &vault, open), None);
    assert_eq!(session.document().text(), "other");
    assert!(!vault.root().join("plan.md").exists());
}

#[test]
fn other_save_failures_are_reported_and_saving_works_again() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let Some(Effect::Work(VaultWork::Save { ticket, .. })) = session.request(Intent::Exit) else {
        panic!("leaving saves first")
    };
    let failure = Outcome::Saved {
        ticket,
        text_id: session.document().text_id(),
        result: Err(SaveFailure::Other("disk full".into())),
    };
    assert_eq!(session.finish(failure), None);
    assert_eq!(session.error(), Some("disk full"));
    assert!(session.is_dirty());
    assert_eq!(session.prompt(), Some(Prompt::SaveFailed));
    assert_eq!(session.answer(Answer::Cancel), None);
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
    let save = work(session.request(Intent::Open(path("other.md"))));
    let load = work(session.finish(save.run(&vault)));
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
    // Undone back to the text on disk, the note leaves without a save, and
    // the save still on its way no longer speaks for what is shown.
    session.edit(Action::Undo);
    let open = session.request(Intent::Open(path("other.md")));
    settle(&mut session, &vault, open);
    let reopen = session.request(Intent::Open(path("plan.md")));
    settle(&mut session, &vault, reopen);
    type_text(&mut session, "Y");

    assert_eq!(session.finish(slow.run(&vault)), None);
    assert!(session.is_dirty(), "the new edit is still unsaved");
    assert_eq!(session.save_state(), Some(SaveState::Unsaved));
}

#[test]
fn a_save_asked_for_while_a_let_go_write_runs_follows_it() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let slow = work(session.save());
    session.edit(Action::Undo);
    let open = session.request(Intent::Open(path("other.md")));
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
    session.edit(Action::Undo);
    let slow_load = work(session.request(Intent::Open(path("other.md"))));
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

/// Finishes a change as though it was made, without running it: running a
/// trash here would reach the desktop's trash. The test makes the change on
/// disk itself where it matters.
fn pretend_done(session: &mut Session, effect: Option<Effect>) -> Option<Effect> {
    let Some(Effect::Work(VaultWork::Change { change, ticket, .. })) = effect else {
        panic!("expected a change, got {effect:?}")
    };
    session.finish(Outcome::Changed {
        ticket,
        change,
        result: Ok(()),
        links: None,
    })
}

fn rename(from: &str, to: &str) -> FileChange {
    FileChange::Rename {
        from: path(from),
        to: path(to),
    }
}

/// `vault()` plus `projects/a.md` ("a") and `projects/b.md` ("b"), with
/// `projects/a.md` open and an unsaved "!".
fn editing_in_projects(vault: &Vault) -> Session {
    fs::create_dir(vault.root().join("projects")).unwrap();
    fs::write(vault.root().join("projects/a.md"), "a").unwrap();
    fs::write(vault.root().join("projects/b.md"), "b").unwrap();
    let mut session = Session::new("welcome");
    let open = session.request(Intent::Open(path("projects/a.md")));
    settle(&mut session, vault, open);
    type_text(&mut session, "!");
    session
}

#[test]
fn a_created_note_opens_once_it_exists() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    let create = session.change_files(FileChange::CreateNote(path("new.md")));
    assert!(matches!(
        create,
        Some(Effect::Work(VaultWork::Change { .. }))
    ));
    assert_eq!(settle(&mut session, &vault, create), None);
    assert_eq!(session.note(), Some(&path("new.md")));
    assert_eq!(session.document().text(), "");
    assert_eq!(on_disk(&vault, "new.md"), "");
}

#[test]
fn a_created_note_opens_once_the_edited_note_is_saved() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let create = session.change_files(FileChange::CreateNote(path("new.md")));
    assert_eq!(settle(&mut session, &vault, create), None);
    assert_eq!(session.prompt(), None);
    assert_eq!(on_disk(&vault, "plan.md"), "plan!");
    assert_eq!(session.note(), Some(&path("new.md")));
}

#[test]
fn a_renamed_note_stays_open_with_its_unsaved_changes() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let change = session.change_files(rename("plan.md", "renamed.md"));
    assert_eq!(settle(&mut session, &vault, change), None);
    assert_eq!(session.note(), Some(&path("renamed.md")));
    assert!(session.is_dirty());
    assert_eq!(session.title(), "*\u{2068}renamed\u{2069} - Pothi");
    let save = session.save();
    assert_eq!(settle(&mut session, &vault, save), None);
    assert_eq!(on_disk(&vault, "renamed.md"), "plan!");
    assert!(!vault.root().join("plan.md").exists());
}

#[test]
fn the_open_note_and_a_waiting_request_follow_their_folder() {
    let (_folder, vault) = vault();
    let mut session = editing_in_projects(&vault);
    let change = work(session.change_files(rename("projects", "work")));
    // Asked for while the folder moves: it waits for the save it needs.
    assert_eq!(session.request(Intent::Open(path("projects/b.md"))), None);
    let save = session.finish(change.run(&vault));
    assert_eq!(session.note(), Some(&path("work/a.md")));
    assert!(matches!(save, Some(Effect::Work(VaultWork::Save { .. }))));
    assert_eq!(settle(&mut session, &vault, save), None);
    assert_eq!(on_disk(&vault, "work/a.md"), "a!");
    assert_eq!(session.note(), Some(&path("work/b.md")));
    assert_eq!(session.document().text(), "b");
}

#[test]
fn a_change_and_a_save_take_turns() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let save = work(session.save());
    // The rename waits for the save on its way...
    assert_eq!(session.change_files(rename("plan.md", "renamed.md")), None);
    let change = session.finish(save.run(&vault));
    assert!(matches!(
        change,
        Some(Effect::Work(VaultWork::Change { .. }))
    ));
    // ...and a save asked for meanwhile waits for the rename, then writes
    // the note where it now is.
    type_text(&mut session, "?");
    assert_eq!(session.save(), None);
    let next = session.finish(work(change).run(&vault));
    assert!(
        matches!(&next, Some(Effect::Work(VaultWork::Save { path: p, .. })) if *p == path("renamed.md"))
    );
    assert_eq!(settle(&mut session, &vault, next), None);
    assert_eq!(on_disk(&vault, "renamed.md"), "plan!?");
    assert!(!session.is_dirty());
}

#[test]
fn a_change_waits_while_a_question_is_open() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    fs::write(vault.root().join("plan.md"), "theirs").unwrap();
    let save = session.save();
    settle(&mut session, &vault, save);
    assert_eq!(session.prompt(), Some(Prompt::ChangedOnDisk));
    let folder = FileChange::CreateFolder(path("projects"));
    assert_eq!(session.change_files(folder), None);
    let change = session.answer(Answer::Cancel);
    assert_eq!(settle(&mut session, &vault, change), None);
    assert!(vault.root().join("projects").is_dir());
}

#[test]
fn a_change_waits_for_a_note_to_load() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let save = work(session.save());
    // Back at the text on disk, the note leaves without waiting.
    session.edit(Action::Undo);
    let load = session.request(Intent::Open(path("other.md")));
    assert_eq!(
        session.change_files(FileChange::CreateFolder(path("x"))),
        None
    );
    let after_save = session.finish(save.run(&vault));
    // The load was due first; the change starts once it has landed.
    assert_eq!(after_save, None);
    let change = session.finish(work(load).run(&vault));
    assert_eq!(settle(&mut session, &vault, change), None);
    assert!(vault.root().join("x").is_dir());
    assert_eq!(session.document().text(), "other");
}

#[test]
fn a_failed_change_is_reported_and_changes_nothing() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    let change = session.change_files(rename("missing.md", "new.md"));
    assert_eq!(settle(&mut session, &vault, change), None);
    assert!(
        session
            .error()
            .is_some_and(|error| error.starts_with("missing.md: "))
    );
    assert_eq!(session.note(), Some(&path("plan.md")));
}

#[test]
fn a_change_from_the_previous_vault_changes_nothing_here() {
    let (_other_folder, other_vault) = vault();
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    let slow = work(session.change_files(rename("plan.md", "renamed.md")));
    assert_eq!(
        session.change_files(FileChange::CreateFolder(path("dropped"))),
        None
    );
    session.reset("welcome");
    // The note waits for the change on its way, which might touch the same
    // folder, then loads where it is: the change no longer applies here.
    assert_eq!(session.request(Intent::Open(path("plan.md"))), None);
    let open = session.finish(slow.run(&vault));
    settle(&mut session, &other_vault, open);
    type_text(&mut session, "!");
    assert_eq!(session.note(), Some(&path("plan.md")));
    // The write is done, so saving goes ahead, and the waiting change was
    // dropped with the previous vault.
    let save = session.save();
    assert_eq!(settle(&mut session, &other_vault, save), None);
    assert_eq!(on_disk(&other_vault, "plan.md"), "plan!");
    assert!(!other_vault.root().join("dropped").exists());
}

#[test]
fn exiting_waits_for_a_change_on_its_way_and_those_waiting() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    let first = work(session.change_files(FileChange::CreateFolder(path("a"))));
    assert_eq!(
        session.change_files(FileChange::CreateFolder(path("b"))),
        None
    );
    assert_eq!(session.request(Intent::Exit), None);
    let second = session.finish(first.run(&vault));
    assert!(matches!(
        second,
        Some(Effect::Work(VaultWork::Change { .. }))
    ));
    assert_eq!(settle(&mut session, &vault, second), Some(Effect::Exit));
    assert!(vault.root().join("a").is_dir());
    assert!(vault.root().join("b").is_dir());
}

#[test]
fn exiting_runs_a_change_left_waiting_behind_a_question() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let save = work(session.save());
    assert_eq!(
        session.change_files(FileChange::CreateFolder(path("kept"))),
        None
    );
    fs::write(vault.root().join("plan.md"), "theirs").unwrap();
    assert_eq!(session.finish(save.run(&vault)), None);
    assert_eq!(session.prompt(), Some(Prompt::ChangedOnDisk));
    assert_eq!(session.request(Intent::Exit), None);
    let change = session.answer(Answer::Discard);
    assert_eq!(settle(&mut session, &vault, change), Some(Effect::Exit));
    assert!(vault.root().join("kept").is_dir());
}

#[test]
fn a_save_finishing_while_exiting_runs_the_waiting_changes_first() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let save = work(session.save());
    assert_eq!(
        session.change_files(FileChange::CreateFolder(path("kept"))),
        None
    );
    assert_eq!(session.request(Intent::Exit), None);
    assert_eq!(session.answer(Answer::Discard), None);
    let change = session.finish(save.run(&vault));
    assert_eq!(settle(&mut session, &vault, change), Some(Effect::Exit));
    assert!(vault.root().join("kept").is_dir());
}

#[test]
fn a_note_sent_to_the_trash_closes_and_its_unsaved_changes_go() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let trash = session.change_files(FileChange::Trash(path("plan.md")));
    fs::remove_file(vault.root().join("plan.md")).unwrap();
    assert_eq!(pretend_done(&mut session, trash), None);
    assert_eq!(session.note(), None);
    assert_eq!(session.document().text(), "welcome");
    assert!(!session.is_dirty());
    assert_eq!(session.request(Intent::Exit), Some(Effect::Exit));
}

#[test]
fn trashing_another_note_leaves_the_open_one() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let trash = session.change_files(FileChange::Trash(path("other.md")));
    assert_eq!(pretend_done(&mut session, trash), None);
    assert_eq!(session.note(), Some(&path("plan.md")));
    assert!(session.is_dirty());
}

#[test]
fn a_request_waiting_on_a_note_sent_to_the_trash_goes_ahead() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let trash = session.change_files(FileChange::Trash(path("plan.md")));
    // The save it needs first waits for the trash, which ends the note.
    assert_eq!(session.request(Intent::Open(path("other.md"))), None);
    assert_eq!(session.prompt(), None);
    let open = pretend_done(&mut session, trash);
    assert_eq!(settle(&mut session, &vault, open), None);
    assert_eq!(session.note(), Some(&path("other.md")));
}

#[test]
fn a_waiting_request_inside_a_trashed_folder_is_dropped() {
    let (_folder, vault) = vault();
    let mut session = editing_in_projects(&vault);
    let trash = session.change_files(FileChange::Trash(path("projects")));
    assert_eq!(session.request(Intent::Open(path("projects/b.md"))), None);
    assert_eq!(pretend_done(&mut session, trash), None);
    assert_eq!(session.prompt(), None);
    assert_eq!(session.note(), None);
    assert_eq!(session.document().text(), "welcome");
}

#[test]
fn a_note_asked_for_while_a_change_runs_loads_where_the_change_left_it() {
    let (_folder, vault) = vault();
    let mut session = editing_in_projects(&vault);
    let save = session.save();
    settle(&mut session, &vault, save);
    let change = work(session.change_files(rename("projects", "work")));
    assert_eq!(session.request(Intent::Open(path("projects/b.md"))), None);
    // Edits wait, as for any note on its way in.
    type_text(&mut session, "?");
    assert_eq!(session.document().text(), "a!");
    let load = session.finish(change.run(&vault));
    assert!(
        matches!(&load, Some(Effect::Work(VaultWork::Load { path: p, .. })) if *p == path("work/b.md"))
    );
    assert_eq!(settle(&mut session, &vault, load), None);
    assert_eq!(session.note(), Some(&path("work/b.md")));
    assert_eq!(session.document().text(), "b");
}

#[test]
fn a_note_asked_for_while_it_goes_to_the_trash_is_not_loaded() {
    let (_folder, vault) = vault();
    let mut session = editing_in_projects(&vault);
    let save = session.save();
    settle(&mut session, &vault, save);
    let trash = session.change_files(FileChange::Trash(path("projects")));
    assert_eq!(session.request(Intent::Open(path("projects/b.md"))), None);
    assert_eq!(pretend_done(&mut session, trash), None);
    assert_eq!(session.note(), None);
    assert_eq!(session.document().text(), "welcome");
    type_text(&mut session, "!");
    assert_eq!(session.document().text(), "welcome!");
}

#[test]
fn a_note_asked_for_while_a_change_fails_still_loads() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    let change = work(session.change_files(rename("missing.md", "new.md")));
    assert_eq!(session.request(Intent::Open(path("other.md"))), None);
    let load = session.finish(change.run(&vault));
    assert_eq!(settle(&mut session, &vault, load), None);
    assert_eq!(session.note(), Some(&path("other.md")));
}

#[test]
fn a_created_note_gives_way_to_a_note_asked_for_meanwhile() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    let create = work(session.change_files(FileChange::CreateNote(path("new.md"))));
    assert_eq!(session.request(Intent::Open(path("other.md"))), None);
    let load = session.finish(create.run(&vault));
    assert_eq!(settle(&mut session, &vault, load), None);
    assert_eq!(session.note(), Some(&path("other.md")));
    assert_eq!(on_disk(&vault, "new.md"), "");
}

#[test]
fn a_note_asked_for_during_a_creation_waits_for_the_save_it_needs() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let create = work(session.change_files(FileChange::CreateNote(path("new.md"))));
    assert_eq!(session.request(Intent::Open(path("other.md"))), None);
    let next = session.finish(create.run(&vault));
    assert_eq!(settle(&mut session, &vault, next), None);
    assert_eq!(on_disk(&vault, "plan.md"), "plan!");
    assert_eq!(session.note(), Some(&path("other.md")));
}

#[test]
fn only_a_change_made_in_this_vault_is_reported_once() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    let folder = FileChange::CreateFolder(path("projects"));
    let change = session.change_files(folder.clone());
    settle(&mut session, &vault, change);
    assert_eq!(session.take_made_change(), Some(folder));
    assert_eq!(session.take_made_change(), None);

    let failed = session.change_files(FileChange::CreateFolder(path("projects")));
    settle(&mut session, &vault, failed);
    assert_eq!(session.take_made_change(), None);

    let stale = work(session.change_files(FileChange::CreateFolder(path("late"))));
    session.reset("welcome");
    session.finish(stale.run(&vault));
    assert_eq!(session.take_made_change(), None);
}

/// Whether `effect` opens `folder` as the vault.
fn opens_vault(effect: Option<&Effect>, folder: &str) -> bool {
    matches!(effect, Some(Effect::OpenVault { folder: f, .. }) if f.as_os_str() == folder)
}

/// Asks to open a vault and returns the opening's ticket.
fn start_opening(session: &mut Session) -> Ticket {
    match session.request(Intent::OpenVault("/notes".into())) {
        Some(Effect::OpenVault { ticket, .. }) => ticket,
        effect => panic!("expected a vault to open, got {effect:?}"),
    }
}

#[test]
fn an_opened_vault_starts_over_and_edits_wait_meanwhile() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    let ticket = start_opening(&mut session);
    type_text(&mut session, "lost?");
    assert_eq!(session.document().text(), "plan");
    assert!(session.vault_opened(ticket, Ok(())));
    assert_eq!(session.note(), None);
    assert_eq!(session.document().text(), "welcome");
    assert_eq!(session.title(), "Welcome - Pothi");
    type_text(&mut session, "!");
    assert_eq!(session.document().text(), "welcome!");
}

#[test]
fn a_vault_that_fails_to_open_leaves_the_note_and_reports_why() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let save = session.request(Intent::OpenVault("/notes".into()));
    let Some(Effect::OpenVault { ticket, .. }) = settle(&mut session, &vault, save) else {
        panic!("the vault opens once the note is saved")
    };
    // Edits wait while the vault opens.
    type_text(&mut session, "lost?");
    assert!(!session.vault_opened(ticket, Err("/notes: denied".into())));
    assert_eq!(session.error(), Some("/notes: denied"));
    assert_eq!(session.note(), Some(&path("plan.md")));
    assert_eq!(session.document().text(), "plan!");
    assert_eq!(on_disk(&vault, "plan.md"), "plan!");
    assert!(!session.is_dirty());
}

#[test]
fn only_the_newest_vault_opening_counts() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    let first = start_opening(&mut session);
    let second = start_opening(&mut session);
    assert!(!session.vault_opened(first, Ok(())));
    assert!(!session.vault_opened(first, Err("late".into())));
    assert_eq!(session.error(), None);
    assert_eq!(session.note(), Some(&path("plan.md")));
    assert!(session.vault_opened(second, Ok(())));
    assert!(!session.vault_opened(second, Ok(())));
}

#[test]
fn closing_while_a_vault_opens_asks_nothing() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let save = session.request(Intent::OpenVault("/notes".into()));
    assert!(settle(&mut session, &vault, save).is_some());
    assert_eq!(session.request(Intent::Exit), Some(Effect::Exit));
}

#[test]
fn a_clean_note_changed_elsewhere_reloads() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    fs::write(vault.root().join("plan.md"), "theirs").unwrap();
    let check = session.files_changed();
    assert_eq!(settle(&mut session, &vault, check), None);
    assert_eq!(session.document().text(), "theirs");
    assert!(!session.is_dirty());
    // Saving after more edits writes over the text just read.
    type_text(&mut session, "!");
    let save = session.save();
    assert_eq!(settle(&mut session, &vault, save), None);
    assert_eq!(on_disk(&vault, "plan.md"), "theirs!");
}

#[test]
fn a_note_changed_elsewhere_keeps_the_place_and_the_folds() {
    let (_folder, vault) = vault();
    let text = "# One\nfirst\n# Two\nsecond\n# Three\nthird";
    fs::write(vault.root().join("plan.md"), text).unwrap();
    let mut session = with_plan(&vault);
    session.edit(Action::ToggleFold { line: 0 });
    session.edit(Action::MoveTo {
        position: Position::new(5, 3),
        select: false,
    });
    let opened = session.document().id();

    fs::write(
        vault.root().join("plan.md"),
        "# One\nfirst\nmore\n# Two\nsecond\n# Three\nthird",
    )
    .unwrap();
    let check = session.files_changed();
    assert_eq!(settle(&mut session, &vault, check), None);
    // The same document, so the view stays where it was scrolled to.
    assert_eq!(session.document().id(), opened);
    assert_eq!(session.document().head(), Position::new(6, 3));
    assert_eq!(session.document().folded_headings(), [0]);
    assert!(!session.is_dirty());

    // Undo takes the other program's change back as an edit of the user's.
    session.edit(Action::Undo);
    assert_eq!(session.document().text(), text);
    assert!(session.is_dirty());
    let save = session.save();
    assert_eq!(settle(&mut session, &vault, save), None);
    assert_eq!(on_disk(&vault, "plan.md"), text);
}

#[test]
fn the_text_another_program_replaces_or_deletes_is_kept_as_a_version() {
    let (_folder, vault) = vault();
    fs::write(vault.root().join("plan.md"), "plan\r\nline").unwrap();
    let mut session = with_plan(&vault);
    fs::write(vault.root().join("plan.md"), "theirs").unwrap();
    let check = session.files_changed();
    settle(&mut session, &vault, check);
    let versions = |vault: &Vault| -> Vec<String> {
        let note = path("plan.md");
        vault
            .versions(&note)
            .unwrap()
            .iter()
            .map(|version| vault.read_version(&note, version).unwrap())
            .collect()
    };
    // Kept as it was on disk, line breaks included.
    assert_eq!(versions(&vault), ["plan\r\nline"]);
    fs::remove_file(vault.root().join("plan.md")).unwrap();
    let check = session.files_changed();
    settle(&mut session, &vault, check);
    assert_eq!(versions(&vault), ["theirs", "plan\r\nline"]);
}

#[test]
fn a_version_that_cant_be_kept_never_stops_a_reload() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    fs::write(vault.root().join(".pothi"), "in the way").unwrap();
    fs::write(vault.root().join("plan.md"), "theirs").unwrap();
    let check = session.files_changed();
    assert_eq!(settle(&mut session, &vault, check), None);
    assert_eq!(session.document().text(), "theirs");
}

/// The texts of `note`'s versions in `vault`, newest first.
fn versions_of(vault: &Vault, note: &str) -> Vec<String> {
    let note = path(note);
    vault
        .versions(&note)
        .unwrap()
        .iter()
        .map(|version| vault.read_version(&note, version).unwrap())
        .collect()
}

#[test]
fn restoring_a_version_is_one_undoable_edit_saved_at_once() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let save = session.save();
    settle(&mut session, &vault, save);
    // The save just now kept "plan"; restoring keeps "plan!" too.
    let restore = session.restore("old\r\ntext");
    assert!(matches!(
        &restore,
        Some(Effect::Work(VaultWork::Save {
            is_rewrite: true,
            ..
        }))
    ));
    assert_eq!(settle(&mut session, &vault, restore), None);
    assert_eq!(on_disk(&vault, "plan.md"), "old\ntext");
    assert_eq!(versions_of(&vault, "plan.md"), ["plan!", "plan"]);
    assert!(!session.is_dirty());
    session.edit(Action::Undo);
    assert_eq!(session.document().text(), "plan!");
    // Later saves are the user's own again.
    let save = session.save();
    assert!(matches!(
        save,
        Some(Effect::Work(VaultWork::Save {
            is_rewrite: false,
            ..
        }))
    ));
}

#[test]
fn a_restore_waiting_for_a_write_keeps_its_kind() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let first = session.save();
    assert_eq!(session.restore("old"), None);
    let next = session.finish(work(first).run(&vault));
    assert!(matches!(
        next,
        Some(Effect::Work(VaultWork::Save {
            is_rewrite: true,
            ..
        }))
    ));
}

#[test]
fn restoring_the_text_shown_or_with_no_note_saves_nothing() {
    let (_folder, vault) = vault();
    let mut session = Session::new("welcome");
    assert_eq!(session.restore("old"), None);
    assert_eq!(session.document().text(), "welcome");
    let mut session = with_plan(&vault);
    assert_eq!(session.restore("plan"), None);
    // A later edit saves as the user's own.
    type_text(&mut session, "!");
    assert!(matches!(
        session.save(),
        Some(Effect::Work(VaultWork::Save {
            is_rewrite: false,
            ..
        }))
    ));
}

#[test]
fn an_unchanged_note_is_left_as_it_is() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    let save = session.save();
    settle(&mut session, &vault, save);
    let shown = session.document().text_id();
    // Pothi's own save is a change on disk too.
    let check = session.files_changed();
    assert_eq!(settle(&mut session, &vault, check), None);
    assert_eq!(session.document().text_id(), shown);
    // The save kept "plan"; reading its own save back keeps nothing more.
    assert_eq!(vault.versions(&path("plan.md")).unwrap().len(), 1);
}

#[test]
fn a_clean_note_deleted_elsewhere_closes() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    fs::remove_file(vault.root().join("plan.md")).unwrap();
    let check = session.files_changed();
    assert_eq!(settle(&mut session, &vault, check), None);
    assert_eq!(session.note(), None);
    assert_eq!(session.document().text(), "welcome");
}

#[test]
fn unsaved_changes_are_never_replaced_from_disk() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    fs::write(vault.root().join("plan.md"), "theirs").unwrap();
    assert_eq!(session.files_changed(), None);
    assert_eq!(session.document().text(), "plan!");
    // Saving meets the change on disk, as always.
    let save = session.save();
    settle(&mut session, &vault, save);
    assert_eq!(session.prompt(), Some(Prompt::ChangedOnDisk));
}

#[test]
fn a_read_overtaken_by_an_edit_or_a_save_changes_nothing() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    fs::write(vault.root().join("plan.md"), "theirs").unwrap();
    let check = work(session.files_changed());
    type_text(&mut session, "!");
    assert_eq!(session.finish(check.run(&vault)), None);
    assert_eq!(session.document().text(), "plan!");

    // Overwritten by the user's save before the read lands.
    let (_folder, vault) = self::vault();
    let mut session = with_plan(&vault);
    let check = work(session.files_changed());
    let read_then = check.run(&vault);
    type_text(&mut session, "!");
    let save = session.save();
    settle(&mut session, &vault, save);
    assert_eq!(session.finish(read_then), None);
    assert_eq!(session.document().text(), "plan!");
    assert!(!session.is_dirty());
}

#[test]
fn only_the_newest_read_applies_and_failures_leave_the_note() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    let older = work(session.files_changed());
    fs::write(vault.root().join("plan.md"), "theirs").unwrap();
    let newer = session.files_changed();
    assert_eq!(session.finish(older.run(&vault)), None);
    assert_eq!(session.document().text(), "plan");
    assert_eq!(settle(&mut session, &vault, newer), None);
    assert_eq!(session.document().text(), "theirs");

    fs::write(vault.root().join("plan.md"), [0xff, 0xfe]).unwrap();
    let check = session.files_changed();
    assert_eq!(settle(&mut session, &vault, check), None);
    assert_eq!(session.document().text(), "theirs");
    assert_eq!(session.error(), None);
}

#[test]
fn nothing_is_read_without_a_note_or_while_other_text_is_due() {
    let (_folder, vault) = vault();
    let mut session = Session::new("welcome");
    assert_eq!(session.files_changed(), None);
    let open = session.request(Intent::Open(path("plan.md")));
    assert_eq!(session.files_changed(), None);
    settle(&mut session, &vault, open);
    start_opening(&mut session);
    assert_eq!(session.files_changed(), None);

    let mut session = with_plan(&vault);
    fs::write(vault.root().join("plan.md"), "theirs").unwrap();
    let check = work(session.files_changed());
    // A question showing when the read lands leaves the note alone.
    type_text(&mut session, "!");
    session.request(Intent::Exit);
    assert_eq!(session.files_changed(), None);
    session.answer(Answer::Cancel);
    session.edit(Action::Undo);
    assert!(!session.is_dirty());
    session.request(Intent::Open(path("other.md")));
    assert_eq!(session.finish(check.run(&vault)), None);
    assert_eq!(session.document().text(), "plan");
}

/// A session showing "Top" and a line of links, with no note open.
fn with_links() -> Session {
    Session::new("Top\nGo to [[other]], [[#Top]] or [web](https://example.org).")
}

#[test]
fn the_link_at_a_position_is_found_in_the_text() {
    let session = with_links();
    let target = |line, byte| {
        session
            .link_at(Position::new(line, byte))
            .map(|link| link.target)
    };
    assert_eq!(target(1, 8).as_deref(), Some("other"));
    assert_eq!(target(1, 6).as_deref(), Some("other"));
    assert_eq!(target(1, 20).as_deref(), Some(""));
    // A web link, plain text and the first line hold no link to a note.
    assert_eq!(target(1, 32), None);
    assert_eq!(target(1, 2), None);
    assert_eq!(target(0, 1), None);
}

fn recent(session: &Session) -> Vec<&str> {
    session
        .recent_notes()
        .iter()
        .map(VaultPath::as_str)
        .collect()
}

#[test]
fn shown_notes_are_remembered_newest_first_and_follow_renames() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    let open = session.request(Intent::Open(path("other.md")));
    assert_eq!(settle(&mut session, &vault, open), None);
    assert_eq!(recent(&session), ["other.md", "plan.md"]);
    let change = session.change_files(rename("plan.md", "renamed.md"));
    assert_eq!(settle(&mut session, &vault, change), None);
    assert_eq!(recent(&session), ["other.md", "renamed.md"]);
}

#[test]
fn opening_a_vault_starts_the_recent_notes_over() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    let ticket = start_opening(&mut session);
    assert!(session.vault_opened(ticket, Ok(())));
    assert_eq!(recent(&session), [] as [&str; 0]);
}

#[test]
fn the_save_state_follows_edits_and_saves() {
    let (_folder, vault) = vault();
    assert_eq!(Session::new("welcome").save_state(), None);
    let mut session = with_plan(&vault);
    assert_eq!(session.save_state(), Some(SaveState::Saved));
    type_text(&mut session, "!");
    assert_eq!(session.save_state(), Some(SaveState::Unsaved));
    let save = session.save();
    assert_eq!(session.save_state(), Some(SaveState::Saving));
    assert_eq!(settle(&mut session, &vault, save), None);
    assert_eq!(session.save_state(), Some(SaveState::Saved));
}

/// Opens `name` in `session` and lets it load.
fn open(session: &mut Session, vault: &Vault, name: &str) {
    let effect = session.request(Intent::Open(path(name)));
    assert_eq!(settle(session, vault, effect), None);
}

#[test]
fn going_back_and_forward_opens_the_notes_shown_before() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    assert!(!session.navigation().can_go(Direction::Back));
    open(&mut session, &vault, "other.md");
    let back = session.go(Direction::Back);
    assert_eq!(settle(&mut session, &vault, back), None);
    assert_eq!(session.note(), Some(&path("plan.md")));
    assert!(session.navigation().can_go(Direction::Forward));
    let forward = session.go(Direction::Forward);
    assert_eq!(settle(&mut session, &vault, forward), None);
    assert_eq!(session.note(), Some(&path("other.md")));
    assert_eq!(session.go(Direction::Forward), None);
}

#[test]
fn going_back_from_an_edited_note_saves_it_first() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    open(&mut session, &vault, "other.md");
    type_text(&mut session, "!");
    let save = session.go(Direction::Back);
    assert_eq!(settle(&mut session, &vault, save), None);
    assert_eq!(on_disk(&vault, "other.md"), "other!");
    assert_eq!(session.note(), Some(&path("plan.md")));
    assert!(session.navigation().can_go(Direction::Forward));
}

#[test]
fn notes_gone_from_the_vault_leave_the_way_back() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    open(&mut session, &vault, "other.md");
    session.forget_missing(|note| note.as_str() != "plan.md");
    assert!(!session.navigation().can_go(Direction::Back));
}

#[test]
fn autosave_saves_once_the_text_stood_still_for_a_tick() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    // The first tick sees the text; typing meanwhile starts the wait over.
    assert_eq!(session.autosave(), None);
    type_text(&mut session, "?");
    assert_eq!(session.autosave(), None);
    let save = session.autosave();
    assert!(matches!(save, Some(Effect::Work(VaultWork::Save { .. }))));
    assert_eq!(settle(&mut session, &vault, save), None);
    assert_eq!(on_disk(&vault, "plan.md"), "plan!?");
    assert!(!session.is_dirty());
}

#[cfg(unix)]
#[test]
fn autosave_tries_each_text_once() {
    let (_folder, vault) = vault();
    let mut session = locked(&vault);
    assert_eq!(session.autosave(), None);
    let save = session.autosave();
    assert_eq!(settle(&mut session, &vault, save), None);
    assert_eq!(session.error(), Some("plan.md is read-only"));
    // The failed text is not tried again until the next edit.
    assert_eq!(session.autosave(), None);
    assert_eq!(session.autosave(), None);
    unlock(&vault);
    type_text(&mut session, "?");
    assert_eq!(session.autosave(), None);
    let save = session.autosave();
    assert_eq!(settle(&mut session, &vault, save), None);
    assert_eq!(on_disk(&vault, "plan.md"), "plan!?");
}

#[test]
fn autosave_starts_over_with_each_note() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    assert_eq!(session.autosave(), None);
    let save = session.request(Intent::Open(path("other.md")));
    settle(&mut session, &vault, save);
    type_text(&mut session, "!");
    // The new note's text ids start over, so its first tick only looks.
    assert_eq!(session.autosave(), None);
    assert!(session.autosave().is_some());
}

#[cfg(unix)]
#[test]
fn autosave_waits_while_a_question_shows() {
    let (_folder, vault) = vault();
    let mut session = locked(&vault);
    let save = session.request(Intent::Exit);
    settle(&mut session, &vault, save);
    unlock(&vault);
    type_text(&mut session, "?");
    assert_eq!(session.autosave(), None);
    assert_eq!(session.autosave(), None);
    assert_eq!(session.prompt(), Some(Prompt::SaveFailed));
}

#[test]
fn a_rename_points_links_on_disk_and_in_the_open_notes_unsaved_text() {
    let (folder, vault) = vault();
    fs::write(folder.path().join("third.md"), "see [[other]]").unwrap();
    let mut session = with_plan(&vault);
    type_text(&mut session, " [[other]]");
    let effect = session.change_files(rename("other.md", "Elsewhere.md"));
    assert!(matches!(
        &effect,
        Some(Effect::Work(VaultWork::Change { open_note: Some(note), .. })) if *note == path("plan.md")
    ));
    assert_eq!(settle(&mut session, &vault, effect), None);
    assert_eq!(
        fs::read_to_string(folder.path().join("third.md")).unwrap(),
        "see [[Elsewhere]]"
    );
    // The open note's links change in the editor, unsaved, as one step.
    assert_eq!(session.document().text(), "plan [[Elsewhere]]");
    assert_eq!(session.save_state(), Some(SaveState::Unsaved));
    assert_eq!(
        session.link_report(),
        Some(&LinkReport {
            updated: vec![path("third.md"), path("plan.md")],
            missed: Vec::new(),
        })
    );
    session.edit(Action::Undo);
    assert_eq!(session.document().text(), "plan [[other]]");

    // Another note opening ends the news.
    let effect = session.request(Intent::Open(path("third.md")));
    settle(&mut session, &vault, effect);
    assert_eq!(session.note(), Some(&path("third.md")));
    assert_eq!(session.link_report(), None);
}

#[test]
fn links_the_open_note_cant_rewrite_are_reported_and_quiet_renames_report_nothing() {
    let (folder, vault) = vault();
    fs::write(folder.path().join("plan.md"), "[r][x]\n\n[x]: other.md\n").unwrap();
    let mut session = with_plan(&vault);
    let effect = session.change_files(rename("other.md", "Elsewhere.md"));
    assert_eq!(settle(&mut session, &vault, effect), None);
    assert_eq!(
        session.link_report(),
        Some(&LinkReport {
            updated: Vec::new(),
            missed: vec![path("plan.md")],
        })
    );
    session.dismiss_link_report();
    assert_eq!(session.link_report(), None);

    // A rename no link names reports nothing, and the next change clears
    // any report.
    let effect = session.change_files(rename("Elsewhere.md", "Further.md"));
    assert_eq!(settle(&mut session, &vault, effect), None);
    assert_eq!(session.link_report(), None);
    assert_eq!(session.document().text(), "[r][x]\n\n[x]: other.md\n");
}

/// A vault holding `sections.md`, whose headings sit on lines 0 and 3,
/// and `other.md`.
fn vault_with_sections() -> (TempDir, Vault) {
    let (folder, vault) = vault();
    fs::write(
        folder.path().join("sections.md"),
        "# One\nalpha\n\n# Two\nbeta\n",
    )
    .unwrap();
    (folder, vault)
}

#[test]
fn a_note_comes_back_folded_as_it_was_left() {
    let (_folder, vault) = vault_with_sections();
    let mut session = Session::new("welcome");
    open(&mut session, &vault, "sections.md");
    assert_eq!(session.document().folded_headings(), [0_usize; 0]);
    session.edit(Action::ToggleFold { line: 3 });
    assert!(!session.is_dirty(), "folding changes no text");
    open(&mut session, &vault, "other.md");
    assert_eq!(session.document().folded_headings(), [0_usize; 0]);
    open(&mut session, &vault, "sections.md");
    assert_eq!(session.document().folded_headings(), [3]);
    assert!(!session.is_dirty());
    // Left with everything showing, it comes back that way.
    session.edit(Action::ToggleFold { line: 3 });
    open(&mut session, &vault, "other.md");
    open(&mut session, &vault, "sections.md");
    assert_eq!(session.document().folded_headings(), [0_usize; 0]);
}

#[test]
fn folds_follow_a_renamed_note_and_end_with_the_vault() {
    let (_folder, vault) = vault_with_sections();
    let mut session = Session::new("welcome");
    open(&mut session, &vault, "sections.md");
    session.edit(Action::ToggleFold { line: 0 });
    open(&mut session, &vault, "other.md");
    let change = session.change_files(rename("sections.md", "parts.md"));
    assert_eq!(settle(&mut session, &vault, change), None);
    open(&mut session, &vault, "parts.md");
    assert_eq!(session.document().folded_headings(), [0]);
    // Another vault's notes share nothing with this one's.
    open(&mut session, &vault, "other.md");
    let ticket = start_opening(&mut session);
    assert!(session.vault_opened(ticket, Ok(())));
    open(&mut session, &vault, "parts.md");
    assert_eq!(session.document().folded_headings(), [0_usize; 0]);
}

#[test]
fn a_note_reloaded_from_disk_keeps_the_folds_that_still_fit() {
    let (folder, vault) = vault_with_sections();
    let mut session = Session::new("welcome");
    open(&mut session, &vault, "sections.md");
    session.edit(Action::ToggleFold { line: 0 });
    session.edit(Action::ToggleFold { line: 3 });
    fs::write(
        folder.path().join("sections.md"),
        "# One\nalpha\n\nTwo\nbeta\n",
    )
    .unwrap();
    let check = session.files_changed();
    assert_eq!(settle(&mut session, &vault, check), None);
    assert_eq!(session.document().line(3), "Two");
    assert_eq!(session.document().folded_headings(), [0]);
}

#[test]
fn an_opening_called_off_leaves_the_note_open_and_editable() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    let first = start_opening(&mut session);
    let second = start_opening(&mut session);
    assert!(!session.abandon_opening(first), "only the newest counts");
    assert!(session.abandon_opening(second));
    assert!(!session.abandon_opening(second), "it is called off once");

    assert_eq!(session.note(), Some(&path("plan.md")));
    type_text(&mut session, "!");
    assert!(session.is_dirty(), "edits no longer wait");
    assert!(
        !session.vault_opened(second, Ok(())),
        "a late result is ignored"
    );
    assert_eq!(session.document().text(), "plan!");
}

#[test]
fn locking_saves_the_open_note_then_starts_over() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    session.keep_names_secret(true);
    let save = session.request(Intent::Lock);
    assert_eq!(settle(&mut session, &vault, save), Some(Effect::Lock));
    assert_eq!(on_disk(&vault, "plan.md"), "plan!");
    assert_eq!(session.document().text(), "welcome");
    assert_eq!(session.note(), None);
    assert_eq!(session.recent_notes().iter().count(), 0);

    // Locked again with nothing open, the session starts over the same.
    assert_eq!(session.request(Intent::Lock), Some(Effect::Lock));
    assert_eq!(session.document().text(), "welcome");
}

#[test]
fn an_error_about_a_vault_with_secret_names_is_shown_and_not_logged() {
    use crate::diagnostic_log::tests::recorded;
    let error = "projects/Plan.md is read-only";

    let mut session = Session::new("welcome");
    let named = recorded(|| session.fail(error.into()));
    assert!(named.contains(error), "{named}");

    session.keep_names_secret(true);
    let unnamed = recorded(|| session.fail(error.into()));
    assert!(
        unnamed.contains("an error was shown to the user"),
        "{unnamed}"
    );
    assert!(!unnamed.contains("Plan"), "{unnamed}");
    assert_eq!(session.error(), Some(error));
}

#[test]
fn a_session_is_going_elsewhere_from_a_request_until_its_note_shows() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    assert!(!session.is_going_elsewhere());
    // The edited note is saved first: the request waits for the save.
    let save = session.request(Intent::Open(path("other.md")));
    assert!(session.is_going_elsewhere());
    let load = session.finish(work(save).run(&vault));
    assert!(session.is_going_elsewhere());
    assert_eq!(session.finish(work(load).run(&vault)), None);
    assert!(!session.is_going_elsewhere());
    assert_eq!(session.note(), Some(&path("other.md")));

    // A note that cannot be read ends the request too.
    let load = session.request(Intent::Open(path("gone.md")));
    assert!(session.is_going_elsewhere());
    session.finish(work(load).run(&vault));
    assert!(!session.is_going_elsewhere());
    assert_eq!(session.note(), Some(&path("other.md")));
}

#[test]
fn a_web_link_is_found_under_a_position_and_a_link_to_a_note_is_none() {
    let session = Session::new("intro\nSee [the site](https://example.org) or [[plan]].");
    let at = |byte: usize| {
        session
            .web_address_at(Position::new(1, byte))
            .map(|address| address.as_str().to_owned())
    };
    assert_eq!(at(4).as_deref(), Some("https://example.org"));
    assert_eq!(at(34).as_deref(), Some("https://example.org"));
    assert_eq!(at(3), None);
    assert_eq!(at(42), None);
    assert_eq!(session.web_address_at(Position::new(0, 2)), None);
    // The link to a note is one of the other kind.
    assert!(session.link_at(Position::new(1, 42)).is_some());
    assert!(session.link_at(Position::new(1, 4)).is_none());
}

fn tab_names(session: &Session) -> Vec<&str> {
    session.tabs().iter().map(VaultPath::as_str).collect()
}

/// Saves the session's text and waits for the write.
fn save(session: &mut Session, vault: &Vault) {
    let effect = session.save();
    assert_eq!(settle(session, vault, effect), None);
}

#[test]
fn every_note_opened_gets_a_tab_and_keeps_it() {
    let (_folder, vault) = vault();
    let mut session = Session::new("welcome");
    assert_eq!(session.tabs().len(), 0);
    open(&mut session, &vault, "plan.md");
    open(&mut session, &vault, "other.md");
    open(&mut session, &vault, "plan.md");
    assert_eq!(tab_names(&session), ["plan.md", "other.md"]);
    assert_eq!(session.note(), Some(&path("plan.md")));
    // Another vault starts with no tabs.
    session.reset("welcome");
    assert_eq!(session.tabs().len(), 0);
}

#[test]
fn a_tab_comes_back_with_its_undo_history_and_its_caret() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    save(&mut session, &vault);
    let document = session.document().id();
    let caret = session.document().head();

    open(&mut session, &vault, "other.md");
    assert_eq!(session.document().text(), "other");
    open(&mut session, &vault, "plan.md");
    assert_eq!(session.document().id(), document);
    assert_eq!(session.document().head(), caret);
    assert_eq!(session.document().text(), "plan!");
    assert!(!session.is_dirty());
    // What was typed before the tab was left can still be taken back.
    session.edit(Action::Undo);
    assert_eq!(session.document().text(), "plan");
    assert!(session.is_dirty());
}

#[test]
fn a_tab_left_with_unsaved_text_is_saved_first_and_comes_back_clean() {
    let (_folder, vault) = vault();
    let mut session = edited(&vault);
    open(&mut session, &vault, "other.md");
    assert_eq!(on_disk(&vault, "plan.md"), "plan!");
    open(&mut session, &vault, "plan.md");
    assert_eq!(session.document().text(), "plan!");
    assert!(!session.is_dirty());
    session.edit(Action::Undo);
    assert_eq!(session.document().text(), "plan");
}

#[test]
fn a_tab_takes_in_what_another_program_changed_while_it_was_away() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    let document = session.document().id();
    open(&mut session, &vault, "other.md");
    fs::write(vault.root().join("plan.md"), "plan, changed elsewhere").unwrap();
    open(&mut session, &vault, "plan.md");
    // The same document, with the change in it as one step.
    assert_eq!(session.document().id(), document);
    assert_eq!(session.document().text(), "plan, changed elsewhere");
    assert!(!session.is_dirty());
    // Saving it now meets no conflict: it was read as it is on disk.
    type_text(&mut session, "!");
    save(&mut session, &vault);
    assert_eq!(session.prompt(), None);
    assert_eq!(on_disk(&vault, "plan.md"), "plan, changed elsewhere!");
}

#[cfg(unix)]
#[test]
fn text_the_user_let_go_is_not_kept_for_its_tab() {
    let (_folder, vault) = vault();
    let mut session = locked(&vault);
    let save = session.request(Intent::Open(path("other.md")));
    assert_eq!(settle(&mut session, &vault, save), None);
    assert_eq!(session.prompt(), Some(Prompt::SaveFailed));
    let load = session.answer(Answer::Discard);
    assert_eq!(settle(&mut session, &vault, load), None);
    assert_eq!(session.note(), Some(&path("other.md")));
    unlock(&vault);
    open(&mut session, &vault, "plan.md");
    assert_eq!(session.document().text(), "plan");
    assert!(!session.is_dirty());
}

#[test]
fn a_tab_that_is_not_showing_closes_at_once() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    open(&mut session, &vault, "other.md");
    assert_eq!(session.close_tab(&path("plan.md")), None);
    assert_eq!(tab_names(&session), ["other.md"]);
    assert_eq!(session.note(), Some(&path("other.md")));
    // Its document went with it: the note is read again.
    let document = session.document().id();
    open(&mut session, &vault, "plan.md");
    assert_ne!(session.document().id(), document);
    assert_eq!(session.close_tab(&path("nowhere.md")), None);
    assert_eq!(tab_names(&session), ["other.md", "plan.md"]);
}

#[test]
fn the_tab_showing_gives_way_to_the_one_beside_it() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    open(&mut session, &vault, "other.md");
    type_text(&mut session, "!");
    // Its unsaved text is saved before it goes.
    let close = session.close_tab(&path("other.md"));
    assert!(matches!(close, Some(Effect::Work(VaultWork::Save { .. }))));
    assert_eq!(settle(&mut session, &vault, close), None);
    assert_eq!(on_disk(&vault, "other.md"), "other!");
    assert_eq!(session.note(), Some(&path("plan.md")));
    assert_eq!(tab_names(&session), ["plan.md"]);

    // The only tab leaves no note open.
    let close = session.close_tab(&path("plan.md"));
    assert_eq!(settle(&mut session, &vault, close), None);
    assert_eq!(session.note(), None);
    assert_eq!(session.document().text(), "welcome");
    assert_eq!(session.tabs().len(), 0);
    assert!(!session.is_dirty());
}

#[cfg(unix)]
#[test]
fn a_tab_whose_save_fails_stays_until_the_user_answers() {
    let (_folder, vault) = vault();
    let mut session = locked(&vault);
    let close = session.close_tab(&path("plan.md"));
    assert_eq!(settle(&mut session, &vault, close), None);
    assert_eq!(session.prompt(), Some(Prompt::SaveFailed));
    assert_eq!(tab_names(&session), ["plan.md"]);
    // Back to editing: the tab stays, with its text.
    assert_eq!(session.answer(Answer::Cancel), None);
    assert_eq!(session.note(), Some(&path("plan.md")));
    assert!(session.is_dirty());
    // Letting the text go closes it.
    let close = session.close_tab(&path("plan.md"));
    assert_eq!(settle(&mut session, &vault, close), None);
    assert_eq!(session.answer(Answer::Discard), None);
    assert_eq!(session.note(), None);
    assert_eq!(session.tabs().len(), 0);
    unlock(&vault);
    assert_eq!(on_disk(&vault, "plan.md"), "plan");
}

#[test]
fn steps_go_from_tab_to_tab_and_round() {
    let (_folder, vault) = vault();
    let mut session = Session::new("welcome");
    assert_eq!(session.step_tab(true), None);
    open(&mut session, &vault, "plan.md");
    assert_eq!(session.step_tab(true), None);
    open(&mut session, &vault, "other.md");
    let step = session.step_tab(true);
    assert_eq!(settle(&mut session, &vault, step), None);
    assert_eq!(session.note(), Some(&path("plan.md")));
    let step = session.step_tab(false);
    assert_eq!(settle(&mut session, &vault, step), None);
    assert_eq!(session.note(), Some(&path("other.md")));
}

#[test]
fn a_trashed_note_gives_its_place_to_the_tab_beside_it() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    open(&mut session, &vault, "other.md");
    let trash = session.change_files(FileChange::Trash(path("other.md")));
    fs::remove_file(vault.root().join("other.md")).unwrap();
    let load = pretend_done(&mut session, trash);
    assert_eq!(settle(&mut session, &vault, load), None);
    assert_eq!(session.note(), Some(&path("plan.md")));
    assert_eq!(tab_names(&session), ["plan.md"]);
}

#[test]
fn tabs_follow_a_rename_and_leave_when_their_notes_vanish() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    open(&mut session, &vault, "other.md");
    let rename = session.change_files(FileChange::Rename {
        from: path("plan.md"),
        to: path("roadmap.md"),
    });
    assert_eq!(settle(&mut session, &vault, rename), None);
    assert_eq!(tab_names(&session), ["roadmap.md", "other.md"]);
    // The kept document moved with its note.
    open(&mut session, &vault, "roadmap.md");
    assert_eq!(session.document().text(), "plan");

    // A note another program deleted loses its tab; the open one keeps
    // its own until it closes itself.
    session.forget_missing(|_| false);
    assert_eq!(tab_names(&session), ["roadmap.md"]);
}

#[test]
fn a_waiting_close_follows_a_change_to_the_tab_beside_it() {
    let (_folder, vault) = vault();
    let mut session = with_plan(&vault);
    open(&mut session, &vault, "other.md");
    type_text(&mut session, "!");
    // The save the close needs waits behind the rename.
    let rename = session.change_files(FileChange::Rename {
        from: path("plan.md"),
        to: path("roadmap.md"),
    });
    assert_eq!(session.close_tab(&path("other.md")), None);
    let next = settle(&mut session, &vault, rename);
    assert_eq!(settle(&mut session, &vault, next), None);
    assert_eq!(session.note(), Some(&path("roadmap.md")));
    assert_eq!(tab_names(&session), ["roadmap.md"]);
}

#[test]
fn a_footnotes_end_is_found_from_its_other_end() {
    let session = Session::new("Top\nA claim[^1], twice[^1].\n\n[^1]: The source.");
    let other_end = |line, byte| session.footnote_other_end(Position::new(line, byte));
    // A reference leads to its definition, the definition to the first
    // reference.
    assert_eq!(other_end(1, 8), Some(Position::new(3, 0)));
    assert_eq!(other_end(1, 19), Some(Position::new(3, 0)));
    assert_eq!(other_end(3, 2), Some(Position::new(1, 7)));
    assert_eq!(other_end(1, 2), None);
    assert_eq!(other_end(3, 8), None);
}
