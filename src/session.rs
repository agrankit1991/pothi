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
//! - A request that would replace unsaved text waits for the user's answer:
//!   a note's unsaved changes, or text typed with no note open.
//! - Every piece of note work carries a [`Ticket`] that is never reused, and
//!   an outcome counts only when it answers the request still waiting for
//!   it. A late result never lands on a note reopened since, or on a note of
//!   another vault.
//! - One write runs at a time, across notes and vaults, so two saves of one
//!   file never race. A save asked for meanwhile follows it, and Pothi exits
//!   only once it is done.
//! - A waiting request goes ahead only once the text is saved or the user
//!   chose to drop it. Edits wait while a note loads.

use crate::fl;
use pothi_editor::{Action, Document, TextId};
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

/// Names one request for note work, so its outcome can be matched to it.
/// Tickets are never reused within a run, not even after [`Session::reset`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Ticket(u64);

/// Reading or writing one note: the work behind [`Effect::Note`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NoteWork {
    /// Read the note.
    Load {
        /// The note to read.
        path: VaultPath,
        /// The request this answers.
        ticket: Ticket,
    },
    /// Write the note if it is still the `expected` version on disk.
    Save {
        /// The note to write.
        path: VaultPath,
        /// Its new text, with the note's own line breaks.
        text: String,
        /// The version on disk when the note was read or last saved.
        expected: Version,
        /// Names the text written, to tell afterwards whether the editor
        /// still shows it.
        text_id: TextId,
        /// The request this answers.
        ticket: Ticket,
    },
    /// Write the note whatever is on disk.
    Overwrite {
        /// The note to write.
        path: VaultPath,
        /// Its new text, with the note's own line breaks.
        text: String,
        /// Names the text written, to tell afterwards whether the editor
        /// still shows it.
        text_id: TextId,
        /// The request this answers.
        ticket: Ticket,
    },
}

impl NoteWork {
    /// Does the work on `vault`. It blocks on the disk, so the app runs it
    /// off the UI thread.
    pub(crate) fn run(self, vault: &Vault) -> Outcome {
        let failure = |error: VaultError| SaveFailure::from(&error);
        match self {
            Self::Load { path, ticket } => Outcome::Loaded {
                result: vault.read(&path).map_err(|error| error.to_string()),
                path,
                ticket,
            },
            Self::Save {
                path,
                text,
                expected,
                text_id,
                ticket,
            } => Outcome::Saved {
                ticket,
                text_id,
                result: vault.write(&path, &text, expected).map_err(failure),
            },
            Self::Overwrite {
                path,
                text,
                text_id,
                ticket,
            } => Outcome::Saved {
                ticket,
                text_id,
                result: vault.overwrite(&path, &text).map_err(failure),
            },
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
        /// The request this answers.
        ticket: Ticket,
        /// Its text and version, or the failure described for the user.
        result: Result<Note, String>,
    },
    /// A note was written, or why it could not be.
    Saved {
        /// The request this answers.
        ticket: Ticket,
        /// Names the text written.
        text_id: TextId,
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
    /// Text was typed with no note open, so it can't be saved, and the user
    /// asked for something that replaces it.
    UnsavedScratch,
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
    /// Let the user's changes go: go ahead with the waiting request, or
    /// reload the note when it changed on disk and nothing waits.
    Discard,
    /// Back to editing; the waiting request is dropped.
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
}

/// The write on its way to disk.
#[derive(Debug, Clone, Copy)]
struct Write {
    ticket: Ticket,
    /// Whether it writes the text the editor shows. It stops doing so when
    /// the user lets that text go, and its outcome then changes nothing.
    for_open_note: bool,
}

/// The editing session: one document, maybe backed by a note.
#[derive(Debug)]
pub(crate) struct Session {
    document: Document,
    note: Option<OpenNote>,
    /// The text nothing is lost by dropping: the open note as it is on
    /// disk, or the text the session started with.
    clean_text: TextId,
    prompt: Option<Prompt>,
    /// What the user asked for while unsaved text or a question stands in
    /// the way.
    pending: Option<Intent>,
    error: Option<String>,
    /// The load whose note will replace the document; edits wait meanwhile.
    loading: Option<Ticket>,
    writing: Option<Write>,
    /// Whether the user asked to save while a write was on its way.
    save_queued: bool,
    /// Whether Pothi should exit once the running write is done.
    exiting: bool,
    /// The last ticket handed out.
    last_ticket: u64,
}

impl Session {
    /// Starts with `text` in the editor and no note open.
    pub(crate) fn new(text: &str) -> Self {
        let document = Document::new(text);
        Self {
            clean_text: document.text_id(),
            document,
            note: None,
            prompt: None,
            pending: None,
            error: None,
            loading: None,
            writing: None,
            save_queued: false,
            exiting: false,
            last_ticket: 0,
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

    /// Whether the open note has changes that are not on disk. Undoing
    /// back to the saved text makes it clean again.
    pub(crate) fn is_dirty(&self) -> bool {
        self.note.is_some() && self.has_unsaved_text()
    }

    /// Whether replacing the text would lose something the user typed: the
    /// open note's unsaved changes, or text typed with no note open.
    fn has_unsaved_text(&self) -> bool {
        self.document.text_id() != self.clean_text
    }

    /// The question waiting for the user, if any.
    pub(crate) fn prompt(&self) -> Option<Prompt> {
        self.prompt
    }

    /// Whether a request waits on the current prompt, which changes what
    /// letting the text go means: going ahead with it, rather than
    /// reloading the note.
    pub(crate) fn has_waiting_request(&self) -> bool {
        self.pending.is_some()
    }

    /// Whether the current prompt offers [`Answer::Discard`]. A deleted note
    /// offers it only when a request is waiting, since otherwise there is
    /// nothing to go ahead with.
    pub(crate) fn offers_discard(&self) -> bool {
        match self.prompt {
            Some(Prompt::DeletedOnDisk) => self.pending.is_some(),
            Some(_) => true,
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

    /// Asks for `intent`. It goes ahead unless unsaved text is in the way,
    /// in which case the user is asked first; while a question is already
    /// showing, the request waits on that question's answer. Opening the
    /// note already open does nothing, and while a note loads the text is
    /// already being replaced, so nothing stands in the way.
    pub(crate) fn request(&mut self, intent: Intent) -> Option<Effect> {
        if let Intent::Open(path) = &intent
            && self.loading.is_none()
            && self.note() == Some(path)
        {
            return None;
        }
        if self.prompt.is_some() {
            self.pending = Some(intent);
            return None;
        }
        if self.has_unsaved_text() && self.loading.is_none() {
            self.prompt = Some(if self.note.is_some() {
                Prompt::UnsavedChanges
            } else {
                Prompt::UnsavedScratch
            });
            self.pending = Some(intent);
            return None;
        }
        self.carry_out(intent)
    }

    /// Saves the open note if it has unsaved changes. Nothing is saved while
    /// a prompt waits for an answer or a note loads; while a write is on its
    /// way, this save follows it.
    pub(crate) fn save(&mut self) -> Option<Effect> {
        if !self.is_dirty() || self.prompt.is_some() || self.loading.is_some() {
            return None;
        }
        if self.writing.is_some() {
            self.save_queued = true;
            return None;
        }
        let ticket = self.start_write();
        let note = self.note.as_ref()?;
        Some(Effect::Note(NoteWork::Save {
            path: note.path.clone(),
            text: self.document.file_text(),
            expected: note.version,
            text_id: self.document.text_id(),
            ticket,
        }))
    }

    /// Acts on the user's answer to the current prompt.
    pub(crate) fn answer(&mut self, answer: Answer) -> Option<Effect> {
        let prompt = self.prompt.take()?;
        match (prompt, answer) {
            (_, Answer::Cancel) | (Prompt::UnsavedScratch, Answer::Keep) => {
                self.pending = None;
                None
            }
            (Prompt::UnsavedChanges, Answer::Keep) => self.save_then_go_ahead(),
            (
                Prompt::UnsavedChanges | Prompt::UnsavedScratch | Prompt::DeletedOnDisk,
                Answer::Discard,
            ) => self.go_ahead(),
            (Prompt::ChangedOnDisk | Prompt::DeletedOnDisk, Answer::Keep) => {
                let ticket = self.start_write();
                let note = self.note.as_ref()?;
                Some(Effect::Note(NoteWork::Overwrite {
                    path: note.path.clone(),
                    text: self.document.file_text(),
                    text_id: self.document.text_id(),
                    ticket,
                }))
            }
            (Prompt::ChangedOnDisk, Answer::Discard) if self.pending.is_some() => self.go_ahead(),
            (Prompt::ChangedOnDisk, Answer::Discard) => {
                let path = self.note()?.clone();
                self.carry_out(Intent::Open(path))
            }
        }
    }

    /// Takes in how a piece of [`NoteWork`] turned out, and goes on with
    /// whatever was waiting for it. Outcomes of requests no longer waiting
    /// change nothing.
    pub(crate) fn finish(&mut self, outcome: Outcome) -> Option<Effect> {
        match outcome {
            Outcome::Loaded {
                path,
                ticket,
                result,
            } => {
                self.loaded(path, ticket, result);
                None
            }
            Outcome::Saved {
                ticket,
                text_id,
                result,
            } => self.saved(ticket, text_id, result),
        }
    }

    /// Starts over with `text` and no note open, as when another vault was
    /// opened. A write still on its way keeps later writes waiting, and
    /// tickets stay unique.
    pub(crate) fn reset(&mut self, text: &str) {
        let writing = self.writing.map(|write| Write {
            for_open_note: false,
            ..write
        });
        *self = Self {
            writing,
            last_ticket: self.last_ticket,
            ..Self::new(text)
        };
    }

    /// Reports a failure the session did not cause, such as a vault that
    /// would not open.
    pub(crate) fn fail(&mut self, error: String) {
        self.error = Some(error);
    }

    fn next_ticket(&mut self) -> Ticket {
        self.last_ticket += 1;
        Ticket(self.last_ticket)
    }

    fn start_write(&mut self) -> Ticket {
        let ticket = self.next_ticket();
        self.writing = Some(Write {
            ticket,
            for_open_note: true,
        });
        ticket
    }

    /// Carries out a request the user is clear to make: the text in the
    /// editor is saved, or the user let it go.
    fn carry_out(&mut self, intent: Intent) -> Option<Effect> {
        match intent {
            Intent::Open(path) => {
                // The shown text is being replaced, so a write still on its
                // way no longer speaks for it, and neither does a queued save.
                if let Some(write) = &mut self.writing {
                    write.for_open_note = false;
                }
                self.save_queued = false;
                let ticket = self.next_ticket();
                self.loading = Some(ticket);
                Some(Effect::Note(NoteWork::Load { path, ticket }))
            }
            Intent::OpenVault(folder) => Some(Effect::OpenVault(folder)),
            Intent::Exit if self.writing.is_some() => {
                self.exiting = true;
                None
            }
            Intent::Exit => Some(Effect::Exit),
        }
    }

    fn go_ahead(&mut self) -> Option<Effect> {
        self.pending
            .take()
            .and_then(|intent| self.carry_out(intent))
    }

    /// Saves when changes remain, otherwise goes ahead with the waiting
    /// request.
    fn save_then_go_ahead(&mut self) -> Option<Effect> {
        if self.is_dirty() {
            self.save()
        } else {
            self.go_ahead()
        }
    }

    fn loaded(&mut self, path: VaultPath, ticket: Ticket, result: Result<Note, String>) {
        if self.loading != Some(ticket) {
            return;
        }
        self.loading = None;
        match result {
            Ok(note) => {
                self.document = Document::new(&note.text);
                self.clean_text = self.document.text_id();
                self.note = Some(OpenNote {
                    path,
                    version: note.version,
                });
                self.error = None;
                self.prompt = None;
                self.pending = None;
            }
            Err(error) => self.error = Some(error),
        }
    }

    fn saved(
        &mut self,
        ticket: Ticket,
        text_id: TextId,
        result: Result<Version, SaveFailure>,
    ) -> Option<Effect> {
        let write = self.writing.filter(|write| write.ticket == ticket)?;
        self.writing = None;
        if self.exiting {
            return Some(Effect::Exit);
        }
        let queued = std::mem::take(&mut self.save_queued);
        if write.for_open_note {
            match result {
                Ok(version) => {
                    self.note.as_mut()?.version = version;
                    self.clean_text = text_id;
                }
                Err(SaveFailure::Changed) => {
                    self.prompt = Some(Prompt::ChangedOnDisk);
                    return None;
                }
                Err(SaveFailure::Deleted) => {
                    self.prompt = Some(Prompt::DeletedOnDisk);
                    return None;
                }
                Err(SaveFailure::Other(error)) => {
                    self.error = Some(error);
                    self.pending = None;
                    return None;
                }
            }
        }
        if self.prompt.is_none() && (queued || self.pending.is_some()) {
            self.save_then_go_ahead()
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests;
