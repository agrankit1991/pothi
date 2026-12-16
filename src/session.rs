// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the user is working on: the text in the editor, the note it belongs
//! to, whether it has unsaved changes, and the questions Pothi asks before
//! anything would drop them.
//!
//! The session is the app's functional core. It changes only its own state
//! and hands back an [`Effect`] for the app to carry out; note work comes
//! back as an [`Outcome`] through [`Session::finish`]. So every path through
//! the unsaved-changes guard is tested without a window, and with a disk only
//! where [`VaultWork::run`] touches one.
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
//! - Changes to the vault's files (create, rename, move, trash) are writes
//!   too: they take turns with saves, and one asked for while another write
//!   runs or a question waits for the user waits its turn. The open note
//!   follows a rename, closes once it goes to the trash, and a created note
//!   opens.

use crate::file_change::FileChange;
use crate::fl;
use crate::link_update::{LinkReport, LinkUpdate, files_in, update_links};
use crate::navigation_history::{Direction, NavigationHistory};
use crate::note_folds::NoteFolds;
use crate::note_tabs::NoteTabs;
use crate::recent_notes::RecentNotes;
use pothi_editor::{Action, Document, Position, TextId};
use pothi_index::FileMoves;
use pothi_markdown::{Link, WebAddress, footnotes, outline, web_links};
use pothi_vault::{Fingerprint, Note, Vault, VaultError, VaultPath};
use std::collections::VecDeque;
use std::path::PathBuf;

/// How the open note stands against the disk, for the status bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaveState {
    /// The note on disk holds the text shown.
    Saved,
    /// The text shown has changes the note on disk lacks.
    Unsaved,
    /// A save of the open note is on its way to disk.
    Saving,
}

/// Something the user asked for that replaces the text in the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Intent {
    /// Open this note of the current vault.
    Open(VaultPath),
    /// Close the open note's tab (D91) and show this note, the tab
    /// beside it, in its place; with none, no note is open.
    CloseTab(Option<VaultPath>),
    /// Open this folder as the vault.
    OpenVault(PathBuf),
    /// Lock the encrypted vault that is open (D56).
    Lock,
    /// Close Pothi.
    Exit,
}

/// Work the session needs the app to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Effect {
    /// Read or write a note, or change the vault's files, away from the UI,
    /// then report its [`Outcome`] to [`Session::finish`].
    Work(VaultWork),
    /// Open and list this folder as the vault away from the UI, then report
    /// how it went to [`Session::vault_opened`].
    OpenVault {
        /// The folder.
        folder: PathBuf,
        /// The request this answers.
        ticket: Ticket,
    },
    /// Forget the vault and everything read from it (D56). The session has
    /// already started over, with no note open.
    Lock,
    /// Close Pothi.
    Exit,
}

/// Names one request for note work, so its outcome can be matched to it.
/// Tickets are never reused within a run, not even after [`Session::reset`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Ticket(u64);

/// Work on the vault's files: reading or writing a note, or a change the
/// user asked for. It is what [`Effect::Work`] carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum VaultWork {
    /// Read the note.
    Load {
        /// The note to read.
        path: VaultPath,
        /// The request this answers.
        ticket: Ticket,
    },
    /// Write the note if the note on disk still has the `expected` fingerprint.
    Save {
        /// The note to write.
        path: VaultPath,
        /// Its new text, with the note's own line breaks.
        text: String,
        /// The fingerprint on disk when the note was read or last saved.
        expected: Fingerprint,
        /// Names the text written, to tell afterwards whether the editor
        /// still shows it.
        text_id: TextId,
        /// Whether the text holds a change Pothi made itself (a restored
        /// version), so the text it replaces is always kept as a version.
        is_rewrite: bool,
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
    /// Read the open note again, to see whether another program changed or
    /// deleted it. When it did, the text the editor shows is kept as a
    /// version first (D53), since the change replaced it on disk.
    Check {
        /// The note.
        path: VaultPath,
        /// The note as the editor shows it: its text, which matches the
        /// note as last read or saved, and that fingerprint.
        shown: Note,
        /// The request this answers.
        ticket: Ticket,
    },
    /// Make a change to the vault's files. A rename also points every link
    /// it would turn elsewhere back at its note (D54).
    Change {
        /// The change.
        change: FileChange,
        /// The open note as the change starts, at its path then. Its links
        /// are pointed in the editor, so it is left out of the notes
        /// rewritten on disk.
        open_note: Option<VaultPath>,
        /// The request this answers.
        ticket: Ticket,
    },
}

impl VaultWork {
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
                is_rewrite,
                ticket,
            } => Outcome::Saved {
                ticket,
                text_id,
                result: if is_rewrite {
                    vault.rewrite(&path, &text, expected)
                } else {
                    vault.write(&path, &text, expected)
                }
                .map_err(failure),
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
            Self::Check {
                path,
                shown,
                ticket,
            } => {
                let result = match vault.read(&path) {
                    Ok(note) => Ok(Some(note)),
                    Err(error) if error.is_not_found() => Ok(None),
                    Err(error) => Err(error.to_string()),
                };
                let replaced = match &result {
                    Ok(Some(note)) => note.fingerprint != shown.fingerprint,
                    Ok(None) => true,
                    Err(_) => false,
                };
                if replaced && let Err(error) = vault.keep_version(&path, &shown.text) {
                    let (name, reason) = (vault.log_name(&path), vault.log_text(&error));
                    tracing::warn!(
                        target: "pothi::session",
                        "{name}: the text another program replaced was not kept as a version: {reason}"
                    );
                }
                Outcome::Checked { ticket, result }
            }
            Self::Change {
                change,
                open_note,
                ticket,
            } => {
                let files = change.moves_files().then(|| files_in(vault)).flatten();
                let result = change.run(vault);
                let links = match (&result, files) {
                    (Ok(()), Some(files)) => {
                        let moves = FileMoves::new(files.iter().cloned(), |file| {
                            change.follow(file).unwrap_or_else(|| file.clone())
                        });
                        Some(update_links(vault, &files, moves, open_note.as_ref()))
                    }
                    _ => None,
                };
                Outcome::Changed {
                    ticket,
                    change,
                    result,
                    links,
                }
            }
        }
    }
}

/// How a piece of [`VaultWork`] turned out.
#[derive(Debug, Clone)]
pub(crate) enum Outcome {
    /// A note was read, or why it could not be.
    Loaded {
        /// The note.
        path: VaultPath,
        /// The request this answers.
        ticket: Ticket,
        /// Its text and fingerprint, or the failure described for the user.
        result: Result<Note, String>,
    },
    /// A note was written, or why it could not be.
    Saved {
        /// The request this answers.
        ticket: Ticket,
        /// Names the text written.
        text_id: TextId,
        /// The new fingerprint on disk, or the failure.
        result: Result<Fingerprint, SaveFailure>,
    },
    /// The open note was read again: as it is on disk, `None` when it is
    /// gone, or why it could not be read.
    Checked {
        /// The request this answers.
        ticket: Ticket,
        /// The note on disk, `None` when deleted, or the failure.
        result: Result<Option<Note>, String>,
    },
    /// A change to the vault's files was made, or why it could not be.
    Changed {
        /// The request this answers.
        ticket: Ticket,
        /// The change.
        change: FileChange,
        /// Nothing, or the failure described for the user.
        result: Result<(), String>,
        /// How links were kept on their notes, after a rename made.
        links: Option<LinkUpdate>,
    },
}

/// A question the user answers before Pothi goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Prompt {
    /// The user asked for something that replaces the open note, and saving
    /// its changes first failed (the reason is the session's error).
    SaveFailed,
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
#[derive(Debug, Clone, PartialEq, Eq)]
struct OpenNote {
    path: VaultPath,
    /// The fingerprint on disk, as last read or saved.
    fingerprint: Fingerprint,
}

/// A fresh read of the open note on its way, and the note as it was when
/// the read began. Its result applies only if that note is still open,
/// unchanged and unedited.
#[derive(Debug)]
struct NoteCheck {
    ticket: Ticket,
    note: OpenNote,
}

/// The write on its way to disk: a save, or a change to the vault's files.
#[derive(Debug, Clone, Copy)]
struct Write {
    ticket: Ticket,
    /// Whether it saves the editor's text, as opposed to changing files.
    is_save: bool,
    /// Whether its outcome still applies. A save stops applying when the
    /// user lets its text go, and any write when another vault opens; its
    /// outcome then changes nothing.
    applies: bool,
}

/// Whether the diagnostic log may name the open vault's notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NoteNames {
    /// A plain vault's: the record of an error shown carries its text.
    Loggable,
    /// An encrypted vault's: a record names none of them (D52).
    Secret,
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
    /// What the last rename did to links (D54), until another change starts
    /// or another note opens.
    link_report: Option<LinkReport>,
    /// The load whose note will replace the document; edits wait meanwhile.
    loading: Option<Ticket>,
    /// The fresh read of the open note on its way, if any.
    checking: Option<NoteCheck>,
    /// The vault opening in the background, if any. Like a load, it is about
    /// to replace the editor's text, so edits and saves wait.
    opening: Option<Ticket>,
    /// The note to load once the change on its way is made: the change may
    /// move or trash it, so the load reads it where the change leaves it.
    /// The load's ticket is `loading`.
    load_after_change: Option<VaultPath>,
    writing: Option<Write>,
    /// Whether the user asked to save while a write was on its way.
    save_queued: bool,
    /// Whether the next save writes a change Pothi made itself (a restored
    /// version, D53), which always keeps the text it replaces.
    next_save_is_rewrite: bool,
    /// The notes shown in this session, newest first.
    recent: RecentNotes,
    /// The sections folded in the notes left this session (D58).
    folds: NoteFolds,
    /// The notes to go back and forward to (D42).
    navigation: NavigationHistory,
    /// The notes open in tabs, with the documents of those not showing
    /// (D91).
    tabs: NoteTabs,
    /// Changes to files the user asked for, waiting for their turn.
    queued_changes: VecDeque<FileChange>,
    /// The change last made, until the shell takes it.
    made_change: Option<FileChange>,
    /// The text shown when no note is open, shown again when the open note
    /// goes to the trash.
    start_text: String,
    /// Whether Pothi should exit once the running write is done.
    exiting: bool,
    /// Whether the diagnostic log may name the open vault's notes (D52).
    note_names: NoteNames,
    /// The text the last autosave tick saw (D47). Text ids name states of
    /// one document only, so both autosave fields start over with each.
    autosave_seen: Option<TextId>,
    /// The text autosave last tried to save.
    autosave_tried: Option<TextId>,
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
            link_report: None,
            loading: None,
            opening: None,
            checking: None,
            load_after_change: None,
            writing: None,
            save_queued: false,
            next_save_is_rewrite: false,
            recent: RecentNotes::default(),
            folds: NoteFolds::default(),
            navigation: NavigationHistory::default(),
            tabs: NoteTabs::default(),
            queued_changes: VecDeque::new(),
            made_change: None,
            start_text: text.to_owned(),
            exiting: false,
            note_names: NoteNames::Loggable,
            autosave_seen: None,
            autosave_tried: None,
            last_ticket: 0,
        }
    }

    /// The text being edited.
    pub(crate) fn document(&self) -> &Document {
        &self.document
    }

    /// The link at `position` in the text, for following it; `None` when the
    /// position is on no link to a note or file.
    pub(crate) fn link_at(&self, position: Position) -> Option<Link> {
        let offset = self.offset_of(position);
        outline(&self.document.text())
            .links
            .into_iter()
            .find(|link| link.range.contains(&offset))
    }

    /// The web page or mail address the link at `position` in the
    /// editor's text leads to (D81), for opening it outside Pothi;
    /// `None` where no such link is. The text needs no note: the welcome
    /// text's links count too.
    pub(crate) fn web_address_at(&self, position: Position) -> Option<WebAddress> {
        let offset = self.offset_of(position);
        web_links(&self.document.text())
            .into_iter()
            .find(|link| link.range.contains(&offset))
            .map(|link| link.address)
    }

    /// Where the other end of the footnote at `position` starts (D106):
    /// a reference leads to its definition, and the `[^label]` that opens
    /// a definition to the first reference to it. `None` where no
    /// footnote is.
    pub(crate) fn footnote_other_end(&self, position: Position) -> Option<Position> {
        let text = self.document.text();
        let other_end = footnotes(&text).other_end(self.offset_of(position))?;
        let before = &text[..other_end];
        let line_start = before.rfind('\n').map_or(0, |line_break| line_break + 1);
        Some(Position::new(
            before.matches('\n').count(),
            other_end - line_start,
        ))
    }

    /// Where `position` is in the editor's text as one string, in bytes.
    fn offset_of(&self, position: Position) -> usize {
        (0..position.line)
            .map(|line| self.document.line(line).len() + 1)
            .sum::<usize>()
            + position.byte
    }

    /// The notes shown in this session, newest first, for the quick
    /// switcher. A vault opening starts the list over.
    pub(crate) fn recent_notes(&self) -> &RecentNotes {
        &self.recent
    }

    /// The notes to go back and forward to, for enabling the buttons.
    pub(crate) fn navigation(&self) -> &NavigationHistory {
        &self.navigation
    }

    /// Goes back or forward to the note `direction` leads to, as any open
    /// goes: asking first when there are unsaved changes. Nothing happens
    /// when the step leads nowhere.
    pub(crate) fn go(&mut self, direction: Direction) -> Option<Effect> {
        let open = self.note().cloned();
        let to = self.navigation.step(direction, open.as_ref())?;
        self.request(Intent::Open(to))
    }

    /// Drops notes `exists` says are gone from the vault, such as notes
    /// another program deleted, from the way back and forward and from
    /// the tabs; the open note keeps its tab until it closes itself.
    pub(crate) fn forget_missing(&mut self, exists: impl Fn(&VaultPath) -> bool) {
        let open = self.note().cloned();
        self.tabs
            .forget_missing(|note| Some(note) == open.as_ref() || exists(note));
        self.navigation.retain(exists);
    }

    /// The notes open in tabs, in the strip's order (D91). The open note
    /// is one of them.
    pub(crate) fn tabs(&self) -> &[VaultPath] {
        self.tabs.notes()
    }

    /// The document kept for the tab of `note`, which is not showing, as
    /// it was left: what the split view shows beside the open note
    /// (D96). `None` for the open note, for a note without a tab, and for
    /// a tab whose note was not read yet.
    pub(crate) fn kept_document(&self, note: &VaultPath) -> Option<&Document> {
        self.tabs.kept(note)
    }

    /// Gives each of `notes` a tab, in that order, after the tabs there
    /// are: the tabs remembered from the last run (D91), before the note
    /// that was showing opens. A tab's note is read when it first shows.
    pub(crate) fn restore_tabs(&mut self, notes: &[VaultPath]) {
        for note in notes {
            self.tabs.opened(note);
        }
    }

    /// Goes to the tab one step from the open note's along the strip,
    /// forward or back and round at its ends, as any open goes. Nothing
    /// happens with no other tab.
    pub(crate) fn step_tab(&mut self, forward: bool) -> Option<Effect> {
        let open = self.note()?;
        let to = self.tabs.beside(open, forward)?.clone();
        self.request(Intent::Open(to))
    }

    /// Closes the tab of `note` (D91). A tab that is not showing just
    /// goes, with the document kept for it. The tab showing gives way to
    /// the one beside it, or to no note when it is the only one, as any
    /// open goes: its unsaved text is saved first, and it stays while a
    /// save fails or a question waits.
    pub(crate) fn close_tab(&mut self, note: &VaultPath) -> Option<Effect> {
        if self.note() != Some(note) {
            self.tabs.close(note);
            return None;
        }
        let heir = self.tabs.heir_of(note).cloned();
        self.request(Intent::CloseTab(heir))
    }

    /// The open note, if the text belongs to one.
    pub(crate) fn note(&self) -> Option<&VaultPath> {
        self.note.as_ref().map(|note| &note.path)
    }

    /// How the open note stands against the disk; `None` with no note open.
    /// A save on its way shows as saving even when the text changed after
    /// it started, since that save is what the user waits for.
    pub(crate) fn save_state(&self) -> Option<SaveState> {
        self.note.as_ref()?;
        Some(
            if self
                .writing
                .is_some_and(|write| write.is_save && write.applies)
            {
                SaveState::Saving
            } else if self.has_unsaved_text() {
                SaveState::Unsaved
            } else {
                SaveState::Saved
            },
        )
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

    /// Whether the editor is on its way to other text: a request waits
    /// for a save or an answer, or a note or vault is being read. What
    /// the app means to do once a note it asked for shows waits while
    /// this holds.
    pub(crate) fn is_going_elsewhere(&self) -> bool {
        self.pending.is_some() || self.is_replacing_text()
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

    /// What the last rename did to links, while it is news.
    pub(crate) fn link_report(&self) -> Option<&LinkReport> {
        self.link_report.as_ref()
    }

    /// Clears the report on links once the user has seen it.
    pub(crate) fn dismiss_link_report(&mut self) {
        self.link_report = None;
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
        if !self.is_replacing_text() {
            self.document.perform(action);
        }
    }

    /// Asks for `intent`. The open note's unsaved changes are saved first
    /// (D47), and the user is asked only when that save fails; text typed
    /// with no note open can't be saved, so the user is asked about it.
    /// While a question is already showing, the request waits on that
    /// question's answer. Opening the note already open does nothing, and
    /// while a note loads the text is already being replaced, so nothing
    /// stands in the way.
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
        if self.has_unsaved_text() && !self.is_replacing_text() {
            self.pending = Some(intent);
            if self.note.is_some() {
                return self.save_then_go_ahead();
            }
            self.prompt = Some(Prompt::UnsavedScratch);
            return None;
        }
        self.carry_out(intent)
    }

    /// Takes a tick of the autosave timer (D47), which runs while the open
    /// note has unsaved changes: once its text has stood still for a whole
    /// tick, the note is saved, so a save lands between one and two ticks
    /// after the user stops typing. Each text is tried once: after a failed
    /// save or a question, the next autosave waits for the next edit, and
    /// Ctrl+S tries again at once.
    pub(crate) fn autosave(&mut self) -> Option<Effect> {
        let current = self.document.text_id();
        let stood_still = self.autosave_seen.replace(current) == Some(current);
        if !stood_still || self.autosave_tried == Some(current) {
            return None;
        }
        self.autosave_tried = Some(current);
        self.save()
    }

    /// Saves the open note if it has unsaved changes. Nothing is saved while
    /// a prompt waits for an answer or a note loads; while a write is on its
    /// way, this save follows it.
    pub(crate) fn save(&mut self) -> Option<Effect> {
        if !self.is_dirty() || self.prompt.is_some() || self.is_replacing_text() {
            return None;
        }
        if self.writing.is_some() {
            self.save_queued = true;
            return None;
        }
        let ticket = self.start_write();
        let note = self.note.as_ref()?;
        Some(Effect::Work(VaultWork::Save {
            path: note.path.clone(),
            text: self.document.file_text(),
            expected: note.fingerprint,
            text_id: self.document.text_id(),
            is_rewrite: std::mem::take(&mut self.next_save_is_rewrite),
            ticket,
        }))
    }

    /// Replaces the open note's text with `text`, a version being restored
    /// (D53), as one edit the user can undo, and saves it at once; that
    /// save keeps the text it replaces as a version, so the restore can be
    /// taken back after the note is closed too. Nothing happens with no
    /// note open, while a question waits or other text is on its way in.
    pub(crate) fn restore(&mut self, text: &str) -> Option<Effect> {
        if self.note.is_none() || self.prompt.is_some() || self.is_replacing_text() {
            return None;
        }
        self.document.perform(Action::ReplaceAll(text.to_owned()));
        self.next_save_is_rewrite = self.is_dirty();
        self.save()
    }

    /// Acts on the user's answer to the current prompt.
    pub(crate) fn answer(&mut self, answer: Answer) -> Option<Effect> {
        let effect = self.answer_prompt(answer);
        self.next_change(effect)
    }

    /// Reads the open note again after files changed on disk, so a note
    /// the user has not edited shows what is on disk: it reloads when
    /// another program changed it and closes when one deleted it. A note
    /// with unsaved changes keeps them, and saving it later meets the change
    /// on disk as usual. Nothing is read while a question waits or other
    /// text is on its way in.
    pub(crate) fn files_changed(&mut self) -> Option<Effect> {
        if self.is_dirty() || self.prompt.is_some() || self.is_replacing_text() || self.exiting {
            return None;
        }
        let note = self.note.clone()?;
        let ticket = self.next_ticket();
        let path = note.path.clone();
        let shown = Note {
            text: self.document.file_text(),
            fingerprint: note.fingerprint,
        };
        self.checking = Some(NoteCheck { ticket, note });
        Some(Effect::Work(VaultWork::Check {
            path,
            shown,
            ticket,
        }))
    }

    /// The change to files made since the last call, if any, so the shell
    /// can bring what refers to paths (the file tree) in line with it. A
    /// change that failed, or that was meant for a vault no longer open, is
    /// never reported.
    pub(crate) fn take_made_change(&mut self) -> Option<FileChange> {
        self.made_change.take()
    }

    /// Asks for a change to the vault's files. It starts at once unless a
    /// write is on its way or a question waits for the user; then it waits
    /// its turn.
    pub(crate) fn change_files(&mut self, change: FileChange) -> Option<Effect> {
        self.queued_changes.push_back(change);
        self.next_change(None)
    }

    /// What `answer` does to the prompt it answers.
    fn answer_prompt(&mut self, answer: Answer) -> Option<Effect> {
        let prompt = self.prompt.take()?;
        match (prompt, answer) {
            (_, Answer::Cancel) | (Prompt::UnsavedScratch, Answer::Keep) => {
                self.pending = None;
                None
            }
            (Prompt::SaveFailed, Answer::Keep) => self.save_then_go_ahead(),
            (
                Prompt::SaveFailed | Prompt::UnsavedScratch | Prompt::DeletedOnDisk,
                Answer::Discard,
            ) => self.go_ahead(),
            (Prompt::ChangedOnDisk | Prompt::DeletedOnDisk, Answer::Keep) => {
                let ticket = self.start_write();
                let note = self.note.as_ref()?;
                Some(Effect::Work(VaultWork::Overwrite {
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

    /// Takes in how a piece of [`VaultWork`] turned out, and goes on with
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
                self.next_change(None)
            }
            Outcome::Saved {
                ticket,
                text_id,
                result,
            } => {
                let effect = self.saved(ticket, text_id, result);
                self.next_change(effect)
            }
            Outcome::Checked { ticket, result } => {
                self.checked(ticket, result);
                None
            }
            Outcome::Changed {
                ticket,
                change,
                result,
                links,
            } => {
                let effect = self.changed(ticket, &change, result, links);
                self.next_change(effect)
            }
        }
    }

    /// Starts over with `text` and no note open, as when another vault was
    /// opened. A write still on its way keeps later writes waiting, and
    /// tickets stay unique. Changes still waiting for their turn are
    /// dropped: they were meant for the previous vault.
    pub(crate) fn reset(&mut self, text: &str) {
        let writing = self.writing.map(|write| Write {
            applies: false,
            ..write
        });
        *self = Self {
            writing,
            last_ticket: self.last_ticket,
            ..Self::new(text)
        };
    }

    /// Takes in how opening a vault went, and returns whether the app
    /// switches to it: only the newest opening counts, so a slow folder
    /// never replaces one the user chose after it. On success the session
    /// starts over with no note open, as with [`Session::reset`]; on failure
    /// the failure is reported and the open note stays.
    pub(crate) fn vault_opened(&mut self, ticket: Ticket, result: Result<(), String>) -> bool {
        if self.opening != Some(ticket) {
            return false;
        }
        self.opening = None;
        match result {
            Ok(()) => {
                let start_text = std::mem::take(&mut self.start_text);
                self.reset(&start_text);
                true
            }
            Err(error) => {
                self.show_error(error);
                false
            }
        }
    }

    /// Calls off the vault opening under `ticket`, leaving the open note
    /// as it is: the folder turned out to be an encrypted vault, which asks
    /// for its password first, or the user closed that question. Returns
    /// whether that opening was the newest; any other is already called
    /// off.
    pub(crate) fn abandon_opening(&mut self, ticket: Ticket) -> bool {
        if self.opening != Some(ticket) {
            return false;
        }
        self.opening = None;
        true
    }

    /// Says whether the vault now open keeps its names secret (an encrypted
    /// vault's, D52), so the session's log records name none of its notes.
    /// A session starting over takes names for loggable until told again.
    pub(crate) fn keep_names_secret(&mut self, secret: bool) {
        self.note_names = if secret {
            NoteNames::Secret
        } else {
            NoteNames::Loggable
        };
    }

    /// Reports a failure the session did not cause, such as a vault that
    /// would not open.
    pub(crate) fn fail(&mut self, error: String) {
        self.show_error(error);
    }

    /// Shows `error` to the user and records it in the diagnostic log
    /// (D41). Errors name notes and folders, never what notes say, so the
    /// record of one shown about an encrypted vault holds no text at all
    /// (D52).
    fn show_error(&mut self, error: String) {
        if self.note_names == NoteNames::Secret {
            tracing::warn!(target: "pothi::session", "an error was shown to the user");
        } else {
            tracing::warn!(target: "pothi::session", %error, "shown to the user");
        }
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
            is_save: true,
            applies: true,
        });
        ticket
    }

    fn start_change(&mut self, change: FileChange) -> Effect {
        let ticket = self.next_ticket();
        self.writing = Some(Write {
            ticket,
            is_save: false,
            applies: true,
        });
        self.link_report = None;
        Effect::Work(VaultWork::Change {
            change,
            open_note: self.note.as_ref().map(|note| note.path.clone()),
            ticket,
        })
    }

    /// Starts the next change waiting for its turn, when nothing is being
    /// written or loaded and no question waits for the user; an `effect`
    /// already due goes first. A load in flight could read a note the change
    /// moves away.
    fn next_change(&mut self, effect: Option<Effect>) -> Option<Effect> {
        if effect.is_some()
            || self.writing.is_some()
            || self.loading.is_some()
            || self.prompt.is_some()
        {
            return effect;
        }
        let change = self.queued_changes.pop_front()?;
        Some(self.start_change(change))
    }

    /// What follows a write while Pothi waits to exit: the next change still
    /// waiting for its turn, or the exit itself.
    fn exit_after_changes(&mut self) -> Effect {
        match self.queued_changes.pop_front() {
            Some(change) => self.start_change(change),
            None => Effect::Exit,
        }
    }

    /// Carries out a request the user is clear to make: the text in the
    /// editor is saved, or the user let it go.
    fn carry_out(&mut self, intent: Intent) -> Option<Effect> {
        match intent {
            Intent::CloseTab(heir) => {
                if let Some(note) = self.note().cloned() {
                    self.tabs.close(&note);
                }
                if let Some(path) = heir {
                    return self.carry_out(Intent::Open(path));
                }
                self.let_go_of_the_save();
                self.close_note();
                None
            }
            Intent::Open(path) => {
                self.let_go_of_the_save();
                let ticket = self.next_ticket();
                self.loading = Some(ticket);
                if self.writing.is_some_and(|write| !write.is_save) {
                    self.load_after_change = Some(path);
                    return None;
                }
                self.load_after_change = None;
                Some(Effect::Work(VaultWork::Load { path, ticket }))
            }
            Intent::OpenVault(folder) => {
                let ticket = self.next_ticket();
                self.opening = Some(ticket);
                Some(Effect::OpenVault { folder, ticket })
            }
            Intent::Lock => {
                let start_text = std::mem::take(&mut self.start_text);
                self.reset(&start_text);
                Some(Effect::Lock)
            }
            Intent::Exit if self.writing.is_some() || !self.queued_changes.is_empty() => {
                self.exiting = true;
                self.next_change(None)
            }
            Intent::Exit => Some(Effect::Exit),
        }
    }

    /// Stops a save from speaking for the shown text, which is being
    /// replaced: one still on its way changes nothing when it lands, and
    /// a queued one is dropped.
    fn let_go_of_the_save(&mut self) {
        if let Some(write) = &mut self.writing
            && write.is_save
        {
            write.applies = false;
        }
        self.save_queued = false;
    }

    /// Whether the editor's text is about to be replaced, by a note loading
    /// or a vault opening: edits and saves wait, and replacing it needs no
    /// question.
    fn is_replacing_text(&self) -> bool {
        self.loading.is_some() || self.opening.is_some()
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
                self.show(path, &note);
                self.error = None;
                self.link_report = None;
                self.prompt = None;
                self.pending = None;
            }
            Err(error) => self.show_error(error),
        }
    }

    /// Takes in a fresh read of the open note, when nothing happened to the
    /// note since the read began: the same note at the same fingerprint is
    /// open, unedited, with no question waiting and no other text on its
    /// way. A changed note takes the text on disk in place and a deleted
    /// one closes; a note that could not be read stays, since saving it
    /// reports the failure.
    fn checked(&mut self, ticket: Ticket, result: Result<Option<Note>, String>) {
        let Some(check) = self.checking.take_if(|check| check.ticket == ticket) else {
            return;
        };
        let untouched = self.note.as_ref() == Some(&check.note)
            && !self.is_dirty()
            && self.prompt.is_none()
            && !self.is_replacing_text();
        if !untouched {
            return;
        }
        match result {
            Ok(Some(note)) if note.fingerprint != check.note.fingerprint => {
                self.reread(check.note.path, &note);
            }
            Ok(None) => {
                self.tabs.close(&check.note.path);
                self.close_note();
            }
            Ok(Some(_)) | Err(_) => {}
        }
    }

    /// Takes in `note`, the open note at `path` as another program left it
    /// on disk, with nothing unsaved. The text changes in place, as one
    /// edit the user can undo, so the caret, the view and the folds keep
    /// their place around what changed.
    fn reread(&mut self, path: VaultPath, note: &Note) {
        self.document.perform(Action::Reread(note.text.clone()));
        self.clean_text = self.document.text_id();
        self.autosave_seen = None;
        self.autosave_tried = None;
        self.note = Some(OpenNote {
            path,
            fingerprint: note.fingerprint,
        });
    }

    /// Shows `note`, read from `path`, as the open note with nothing
    /// unsaved, in its tab (D91). A note coming back to its tab shows the
    /// document kept for it, with its undo history, caret and folds; what
    /// another program changed on disk meanwhile goes into it in place,
    /// as into the open note (D69). The document being left is kept for
    /// its own tab when it holds nothing unsaved: unsaved text that got
    /// this far is text the user let go.
    fn show(&mut self, path: VaultPath, note: &Note) {
        if let Some(left) = &self.note {
            self.folds
                .remember(&left.path, self.document.folded_headings());
        }
        let shown = if let Some((mut kept, read_at)) = self.tabs.take(&path) {
            if read_at != note.fingerprint {
                kept.perform(Action::Reread(note.text.clone()));
            }
            kept
        } else {
            let mut read = Document::new(&note.text);
            read.perform(Action::Fold {
                headings: self.folds.of(&path).to_vec(),
            });
            read
        };
        let left = std::mem::replace(&mut self.document, shown);
        if let Some(note_left) = &self.note
            && note_left.path != path
            && left.text_id() == self.clean_text
        {
            self.tabs.keep(&note_left.path, left, note_left.fingerprint);
        }
        self.tabs.opened(&path);
        self.clean_text = self.document.text_id();
        self.autosave_seen = None;
        self.autosave_tried = None;
        self.recent.opened(&path);
        let from = self.note.as_ref().map(|open| &open.path);
        self.navigation.shown(from, &path);
        self.note = Some(OpenNote {
            path,
            fingerprint: note.fingerprint,
        });
    }

    fn saved(
        &mut self,
        ticket: Ticket,
        text_id: TextId,
        result: Result<Fingerprint, SaveFailure>,
    ) -> Option<Effect> {
        let write = self.writing.filter(|write| write.ticket == ticket)?;
        self.writing = None;
        if self.exiting {
            return Some(self.exit_after_changes());
        }
        let queued = std::mem::take(&mut self.save_queued);
        if write.applies {
            match result {
                Ok(fingerprint) => {
                    self.note.as_mut()?.fingerprint = fingerprint;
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
                    self.show_error(error);
                    // Leaving the note waits on the user: try again, let the
                    // changes go, or stay.
                    if self.pending.is_some() {
                        self.prompt = Some(Prompt::SaveFailed);
                    }
                    return None;
                }
            }
        }
        self.go_on(queued)
    }

    fn changed(
        &mut self,
        ticket: Ticket,
        change: &FileChange,
        result: Result<(), String>,
        links: Option<LinkUpdate>,
    ) -> Option<Effect> {
        let write = self.writing.filter(|write| write.ticket == ticket)?;
        self.writing = None;
        if self.exiting {
            return Some(self.exit_after_changes());
        }
        let queued = std::mem::take(&mut self.save_queued);
        if write.applies {
            match result {
                Ok(()) => {
                    self.made_change = Some(change.clone());
                    if let Some(links) = links {
                        self.keep_links(links);
                    }
                    if let Some(effect) = self.follow(change) {
                        return Some(effect);
                    }
                }
                Err(error) => self.show_error(error),
            }
        }
        if let Some(path) = self.load_after_change.take() {
            return self
                .loading
                .map(|ticket| Effect::Work(VaultWork::Load { path, ticket }));
        }
        self.go_on(queued)
    }

    /// Goes on once a write is done: with a save asked for meanwhile, or the
    /// request waiting on it, unless a question now stands in the way.
    fn go_on(&mut self, save_queued: bool) -> Option<Effect> {
        if self.prompt.is_none() && (save_queued || self.pending.is_some()) {
            self.save_then_go_ahead()
        } else {
            None
        }
    }

    /// Points the open note's links at the notes they named before a move,
    /// as one undoable edit that autosave then saves, and keeps what the
    /// whole update did to tell the user. Runs before the open note follows
    /// the move, while it is still at its path before it.
    fn keep_links(&mut self, links: LinkUpdate) {
        let LinkUpdate {
            moves,
            mut updated,
            mut missed,
        } = links;
        if let Some(note) = &self.note {
            let retargeted = moves.retarget(&self.document.text(), &note.path);
            let path = moves.path_after(&note.path).clone();
            if !retargeted.edits.is_empty() {
                let edits = retargeted
                    .edits
                    .into_iter()
                    .map(|edit| (edit.range, edit.text))
                    .collect();
                self.document.perform(Action::ReplaceRanges(edits));
                updated.push(path.clone());
            }
            if retargeted.left > 0 {
                missed.push(path);
            }
        }
        if !updated.is_empty() || !missed.is_empty() {
            self.link_report = Some(LinkReport { updated, missed });
        }
    }

    /// Brings the session in line with a change made on disk: the open note,
    /// the tabs, a note waiting to load and a waiting request follow a
    /// rename, the open note closes once it went to the trash, giving way
    /// to the tab beside it, and a created note opens unless the user asked
    /// for another note meanwhile.
    fn follow(&mut self, change: &FileChange) -> Option<Effect> {
        self.recent.follow(change);
        self.folds.follow(change);
        self.navigation.follow(change);
        // The tab that takes the open note's place if the change trashes
        // it, where the change leaves that tab.
        let mut heir = None;
        if let Some(note) = self.note.take() {
            if let Some(path) = change.follow(&note.path) {
                self.note = Some(OpenNote { path, ..note });
            } else {
                heir = self
                    .tabs
                    .heir_of(&note.path)
                    .and_then(|heir| change.follow(heir));
                self.close_note();
            }
        }
        self.tabs.follow(change);
        self.pending = match self.pending.take() {
            Some(Intent::Open(path)) => change.follow(&path).map(Intent::Open),
            Some(Intent::CloseTab(heir)) => {
                Some(Intent::CloseTab(heir.and_then(|heir| change.follow(&heir))))
            }
            other => other,
        };
        if let Some(path) = self.load_after_change.take() {
            self.load_after_change = change.follow(&path);
            if self.load_after_change.is_none() {
                self.loading = None;
            }
        }
        if self.loading.is_some() || self.pending.is_some() {
            return None;
        }
        let to_show = change.created_note().cloned().or(heir)?;
        self.request(Intent::Open(to_show))
    }

    /// Closes the open note, as when it went to the trash: the start text
    /// shows, and the note's unsaved changes, which the user chose to let
    /// go, are dropped.
    fn close_note(&mut self) {
        self.note = None;
        self.document = Document::new(&self.start_text);
        self.clean_text = self.document.text_id();
        self.save_queued = false;
    }
}

#[cfg(test)]
mod tests;
