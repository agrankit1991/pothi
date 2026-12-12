// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the user is working on: the text in the editor, the note it belongs
//! to, whether it has unsaved changes, and the questions Pothi asks before
//! anything would drop them.
//!
//! The session is the app's functional core. It changes only its own state
//! and hands back an [`Effect`] for the app to carry out; note work comes
//! back as an [`Outcome`] through [`Session::finish`]. So every path through
//! the unsaved-changes guard is tested without a window, and with a disk only
//! where [`NoteWork::run`] touches one.
//!
//! The guard's rules:
//! - A request that would replace dirty text waits for the user's answer.
//! - Only one save runs at a time; a save asked for meanwhile follows it.
//! - A waiting request goes ahead only once the text is saved or the user
//!   chose to drop it.
//! - Results for a note that is no longer open are ignored, and edits wait
//!   while a note loads, so a slow disk can't mix up two notes.

use crate::fl;
use pothi_editor::{Action, Document};
use pothi_vault::{Note, Vault, VaultError, VaultPath, Version};
use std::path::PathBuf;

/// Something the user asked for that replaces the text in the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Intent {
    /// Open this note of the current vault.
    Open(VaultPath),
    /// Open this folder as the vault.
    OpenVault(PathBuf),
    /// Close Pothi.
    Exit,
}

/// Work the session needs the app to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Effect {
    /// Read or write a note, away from the UI, then report its
    /// [`Outcome`] to [`Session::finish`].
    Note(NoteWork),
    /// Open this folder as the vault, then [`Session::reset`] on success or
    /// [`Session::fail`] on failure.
    OpenVault(PathBuf),
    /// Close Pothi.
    Exit,
}

/// Reading or writing one note: the work behind [`Effect::Note`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NoteWork {
    /// Read the note.
    Load(VaultPath),
    /// Write the note if it is still the `expected` version on disk.
    Save {
        /// The note to write.
        path: VaultPath,
        /// Its new text.
        text: String,
        /// The version on disk when the note was read or last saved.
        expected: Version,
        /// The document revision the text was taken at.
        revision: u64,
    },
    /// Write the note whatever is on disk.
    Overwrite {
        /// The note to write.
        path: VaultPath,
        /// Its new text.
        text: String,
        /// The document revision the text was taken at.
        revision: u64,
    },
}

impl NoteWork {
    /// Does the work on `vault`. It blocks on the disk, so the app runs it
    /// off the UI thread.
    pub(crate) fn run(self, vault: &Vault) -> Outcome {
        match self {
            Self::Load(path) => {
                let result = vault.read(&path).map_err(|error| error.to_string());
                Outcome::Loaded { path, result }
            }
            Self::Save {
                path,
                text,
                expected,
                revision,
            } => {
                let result = vault.write(&path, &text, expected);
                Outcome::Saved {
                    result: result.map_err(|error| SaveFailure::from(&error)),
                    path,
                    revision,
                }
            }
            Self::Overwrite {
                path,
                text,
                revision,
            } => {
                let result = vault.overwrite(&path, &text);
                Outcome::Saved {
                    result: result.map_err(|error| SaveFailure::from(&error)),
                    path,
                    revision,
                }
            }
        }
    }
}

/// How a piece of [`NoteWork`] turned out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// A note was read, or why it could not be.
    Loaded {
        /// The note.
        path: VaultPath,
        /// Its text and version, or the failure described for the user.
        result: Result<Note, String>,
    },
    /// A note was written, or why it could not be.
    Saved {
        /// The note.
        path: VaultPath,
        /// The document revision the written text was taken at.
        revision: u64,
        /// The new version on disk, or the failure.
        result: Result<Version, SaveFailure>,
    },
}

/// A question the user answers before Pothi goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Prompt {
    /// The note has unsaved changes and the user asked for something that
    /// replaces it.
    UnsavedChanges,
    /// Saving found that another program changed the note on disk.
    ChangedOnDisk,
    /// Saving found that the note was deleted or moved on disk.
    DeletedOnDisk,
}

/// The user's answer to the current [`Prompt`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Answer {
    /// Keep the user's text: save it, overwriting or recreating the note on
    /// disk when the prompt was about a conflict.
    Keep,
    /// Let the user's changes go: discard them and go ahead with the request,
    /// or reload the note when it changed on disk.
    Discard,
    /// Back to editing; the request is dropped.
    Cancel,
}

/// Why a save failed, in the terms the session acts on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SaveFailure {
    /// The note changed on disk since it was read.
    Changed,
    /// The note vanished from disk since it was read.
    Deleted,
    /// Anything else, described for the user.
    Other(String),
}

impl From<&VaultError> for SaveFailure {
    fn from(error: &VaultError) -> Self {
        match error {
            VaultError::Changed(_) => Self::Changed,
            VaultError::Deleted(_) => Self::Deleted,
            other => Self::Other(other.to_string()),
        }
    }
}

/// The note the editor shows, as it is on disk.
#[derive(Debug)]
struct OpenNote {
    path: VaultPath,
    /// The version on disk, as last read or saved.
    version: Version,
    /// The document revision that matches the note on disk.
    saved_revision: u64,
}

/// The editing session: one document, maybe backed by a note.
#[derive(Debug)]
pub(crate) struct Session {
    document: Document,
    note: Option<OpenNote>,
    prompt: Option<Prompt>,
    /// What the user asked for while unsaved changes stand in the way.
    pending: Option<Intent>,
    error: Option<String>,
    /// The note being read to replace the document; edits wait meanwhile.
    loading: Option<VaultPath>,
    /// Whether a save of the open note is on its way to disk.
    saving: bool,
    /// Whether the user asked to save while a save was on its way.
    save_queued: bool,
}

impl Session {
    /// Starts with `text` in the editor and no note open.
    pub(crate) fn new(text: &str) -> Self {
        Self {
            document: Document::new(text),
            note: None,
            prompt: None,
            pending: None,
            error: None,
            loading: None,
            saving: false,
            save_queued: false,
        }
    }

    /// The text being edited.
    pub(crate) fn document(&self) -> &Document {
        &self.document
    }

    /// The open note, if the text belongs to one.
    pub(crate) fn note(&self) -> Option<&VaultPath> {
        self.note.as_ref().map(|note| &note.path)
    }

    /// Whether the open note has changes that are not on disk.
    pub(crate) fn is_dirty(&self) -> bool {
        self.note
            .as_ref()
            .is_some_and(|note| note.saved_revision != self.document.revision())
    }

    /// The question waiting for the user, if any.
    pub(crate) fn prompt(&self) -> Option<Prompt> {
        self.prompt
    }

    /// Whether the current prompt offers [`Answer::Discard`]. A deleted note
    /// offers it only when a request is waiting, since otherwise there is
    /// nothing to go ahead with.
    pub(crate) fn offers_discard(&self) -> bool {
        match self.prompt {
            Some(Prompt::DeletedOnDisk) => self.pending.is_some(),
            Some(Prompt::UnsavedChanges | Prompt::ChangedOnDisk) => true,
            None => false,
        }
    }

    /// The last failure to report, if any.
    pub(crate) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Clears the reported failure once the user has seen it.
    pub(crate) fn dismiss_error(&mut self) {
        self.error = None;
    }

    /// The window title: the note's name, marked while it has unsaved
    /// changes, or Pothi's welcome title.
    pub(crate) fn title(&self) -> String {
        match &self.note {
            None => fl!("welcome-title"),
            Some(note) if self.is_dirty() => {
                fl!("window-title-unsaved", note = note.path.stem().to_owned())
            }
            Some(note) => fl!("window-title", note = note.path.stem().to_owned()),
        }
    }

    /// Applies an edit from the editor, unless a note is loading to replace
    /// the text.
    pub(crate) fn edit(&mut self, action: Action) {
        if self.loading.is_none() {
            self.document.perform(action);
        }
    }

    /// Asks for `intent`. It goes ahead unless unsaved changes are in the
    /// way; then the user is asked first. Opening the note already open does
    /// nothing.
    pub(crate) fn request(&mut self, intent: Intent) -> Option<Effect> {
        if let Intent::Open(path) = &intent
            && self.loading.is_none()
            && self.note() == Some(path)
        {
            return None;
        }
        if self.is_dirty() {
            self.prompt = Some(Prompt::UnsavedChanges);
            self.pending = Some(intent);
            None
        } else {
            Some(self.carry_out(intent))
        }
    }

    /// Saves the open note if it has unsaved changes. While a prompt waits
    /// for an answer nothing is saved; while a save is on its way, this one
    /// follows it.
    pub(crate) fn save(&mut self) -> Option<Effect> {
        if !self.is_dirty() || self.prompt.is_some() {
            return None;
        }
        if self.saving {
            self.save_queued = true;
            return None;
        }
        let note = self.note.as_ref()?;
        self.saving = true;
        Some(Effect::Note(NoteWork::Save {
            path: note.path.clone(),
            text: self.document.text(),
            expected: note.version,
            revision: self.document.revision(),
        }))
    }

    /// Acts on the user's answer to the current prompt.
    pub(crate) fn answer(&mut self, answer: Answer) -> Option<Effect> {
        let prompt = self.prompt.take()?;
        match (prompt, answer) {
            (_, Answer::Cancel) => {
                self.pending = None;
                None
            }
            (Prompt::UnsavedChanges, Answer::Keep) => self.save_then_go_ahead(),
            (Prompt::UnsavedChanges | Prompt::DeletedOnDisk, Answer::Discard) => {
                self.pending.take().map(|intent| self.carry_out(intent))
            }
            (Prompt::ChangedOnDisk | Prompt::DeletedOnDisk, Answer::Keep) => {
                let note = self.note.as_ref()?;
                self.saving = true;
                Some(Effect::Note(NoteWork::Overwrite {
                    path: note.path.clone(),
                    text: self.document.text(),
                    revision: self.document.revision(),
                }))
            }
            (Prompt::ChangedOnDisk, Answer::Discard) => {
                self.pending = None;
                let path = self.note()?.clone();
                Some(self.carry_out(Intent::Open(path)))
            }
        }
    }

    /// Takes in how a piece of [`NoteWork`] turned out, and goes on with
    /// whatever was waiting for it.
    pub(crate) fn finish(&mut self, outcome: Outcome) -> Option<Effect> {
        match outcome {
            Outcome::Loaded { path, result } => {
                self.loaded(path, result);
                None
            }
            Outcome::Saved {
                path,
                revision,
                result,
            } => self.saved(&path, revision, result),
        }
    }

    /// Starts over with `text` and no note open, as when another vault was
    /// opened.
    pub(crate) fn reset(&mut self, text: &str) {
        *self = Self::new(text);
    }

    /// Reports a failure the session did not cause, such as a vault that
    /// would not open.
    pub(crate) fn fail(&mut self, error: String) {
        self.error = Some(error);
    }

    fn carry_out(&mut self, intent: Intent) -> Effect {
        match intent {
            Intent::Open(path) => {
                self.loading = Some(path.clone());
                Effect::Note(NoteWork::Load(path))
            }
            Intent::OpenVault(folder) => Effect::OpenVault(folder),
            Intent::Exit => Effect::Exit,
        }
    }

    /// Saves when changes remain, otherwise goes ahead with the waiting
    /// request.
    fn save_then_go_ahead(&mut self) -> Option<Effect> {
        if self.is_dirty() {
            self.save()
        } else {
            self.pending.take().map(|intent| self.carry_out(intent))
        }
    }

    fn loaded(&mut self, path: VaultPath, result: Result<Note, String>) {
        if self.loading.as_ref() != Some(&path) {
            return;
        }
        self.loading = None;
        match result {
            Ok(note) => {
                self.document = Document::new(&note.text);
                self.note = Some(OpenNote {
                    path,
                    version: note.version,
                    saved_revision: self.document.revision(),
                });
                self.error = None;
                self.pending = None;
                self.saving = false;
                self.save_queued = false;
            }
            Err(error) => self.error = Some(error),
        }
    }

    fn saved(
        &mut self,
        path: &VaultPath,
        revision: u64,
        result: Result<Version, SaveFailure>,
    ) -> Option<Effect> {
        if self.note() != Some(path) {
            return None;
        }
        self.saving = false;
        let queued = std::mem::take(&mut self.save_queued);
        match result {
            Ok(version) => {
                let note = self.note.as_mut()?;
                note.version = version;
                note.saved_revision = revision;
                if self.prompt.is_none() && (queued || self.pending.is_some()) {
                    self.save_then_go_ahead()
                } else {
                    None
                }
            }
            Err(SaveFailure::Changed) => {
                self.prompt = Some(Prompt::ChangedOnDisk);
                None
            }
            Err(SaveFailure::Deleted) => {
                self.prompt = Some(Prompt::DeletedOnDisk);
                None
            }
            Err(SaveFailure::Other(error)) => {
                self.error = Some(error);
                self.pending = None;
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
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
        // Without a note there is nothing to save, and edits never block.
        session.edit(Action::Insert("x".into()));
        assert_eq!(session.save(), None);
        assert_eq!(session.request(Intent::Exit), Some(Effect::Exit));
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
        assert_eq!(open, Some(Effect::Note(NoteWork::Load(path("other.md")))));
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
    fn typing_during_a_save_keeps_the_note_dirty() {
        let (_folder, vault) = vault();
        let mut session = edited(&vault);
        let Some(Effect::Note(work)) = session.save() else {
            panic!("a dirty note saves")
        };
        type_text(&mut session, "more");
        assert_eq!(session.finish(work.run(&vault)), None);
        assert!(session.is_dirty());
        assert_eq!(on_disk(&vault, "plan.md"), "plan!");
    }

    #[test]
    fn a_save_asked_for_during_a_save_follows_it() {
        let (_folder, vault) = vault();
        let mut session = edited(&vault);
        let Some(Effect::Note(first)) = session.save() else {
            panic!("a dirty note saves")
        };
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
            // Saving waits for the answer.
            assert_eq!(session.save(), None);

            // Discarding goes ahead with what was asked.
            let expected = Session::new("").carry_out(intent);
            assert_eq!(session.answer(Answer::Discard), Some(expected));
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
        let Some(Effect::Note(save)) = session.answer(Answer::Keep) else {
            panic!("keeping saves")
        };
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
        let Some(Effect::Note(save)) = session.save() else {
            panic!("a dirty note saves")
        };
        session.request(Intent::Exit);
        assert_eq!(session.finish(save.run(&vault)), None);
        assert_eq!(session.prompt(), Some(Prompt::UnsavedChanges));
        // Everything is saved now, so keeping goes straight ahead.
        assert_eq!(session.answer(Answer::Keep), Some(Effect::Exit));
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
        session.request(Intent::Exit);
        let save = session.answer(Answer::Keep);
        settle(&mut session, &vault, save);

        let reload = session.answer(Answer::Discard);
        assert_eq!(reload, Some(Effect::Note(NoteWork::Load(path("plan.md")))));
        assert_eq!(settle(&mut session, &vault, reload), None);
        assert_eq!(session.document().text(), "theirs");
        assert!(!session.is_dirty());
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
        session.answer(Answer::Keep);
        let failure = Outcome::Saved {
            path: path("plan.md"),
            revision: session.document().revision(),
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
    fn edits_wait_while_a_note_loads() {
        let (_folder, vault) = vault();
        let mut session = with_plan(&vault);
        let Some(Effect::Note(load)) = session.request(Intent::Open(path("other.md"))) else {
            panic!("a clean note opens another")
        };
        type_text(&mut session, "lost?");
        assert_eq!(session.document().text(), "plan");
        session.finish(load.run(&vault));
        assert_eq!(session.document().text(), "other");
    }

    #[test]
    fn results_for_a_note_no_longer_open_are_ignored() {
        let (_folder, vault) = vault();
        // A slow save of plan.md lands after other.md was opened.
        let mut session = edited(&vault);
        let Some(Effect::Note(save)) = session.save() else {
            panic!("a dirty note saves")
        };
        session.request(Intent::Open(path("other.md")));
        let open = session.answer(Answer::Discard);
        settle(&mut session, &vault, open);
        type_text(&mut session, "!");
        assert_eq!(session.finish(save.run(&vault)), None);
        assert!(session.is_dirty(), "other.md's edit is still unsaved");
        // other.md saves normally; the stale save did not block it.
        let save = session.save();
        assert_eq!(settle(&mut session, &vault, save), None);
        assert_eq!(on_disk(&vault, "other.md"), "other!");

        // A load that was overtaken by a later one is ignored too.
        let first = session.request(Intent::Open(path("plan.md")));
        let second = session.request(Intent::Open(path("other.md")));
        settle(&mut session, &vault, second);
        settle(&mut session, &vault, first);
        assert_eq!(session.note(), Some(&path("other.md")));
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
            SaveFailure::from(&VaultError::Symlink("a.md".into())),
            SaveFailure::Other("a.md is a link; Pothi only writes regular files".into())
        );
    }
}
