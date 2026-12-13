// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Context panel's version history (D53): the open note's earlier
//! versions, newest first, and one of them opened to see what restoring it
//! would change.
//!
//! Versions are listed and read in the background: each piece of
//! [`HistoryWork`] carries a ticket, and only the newest request's outcome
//! is taken in, so a slow listing never lands on a note opened after it.

use crate::comparison::Comparison;
use pothi_vault::{NoteVersion, Vault, VaultPath};

/// The version history of the open note.
#[derive(Debug, Default)]
pub(crate) struct VersionHistory {
    last_ticket: u64,
    note: Option<VaultPath>,
    versions: Vec<NoteVersion>,
    listing: Option<u64>,
    failure: Option<String>,
    opened: Option<OpenedVersion>,
}

/// A version opened to compare with the note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OpenedVersion {
    /// The version.
    pub(crate) version: NoteVersion,
    /// How far reading it has come.
    pub(crate) reading: Reading,
}

/// How far reading an opened version has come.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reading {
    /// On its way, under this ticket.
    Waiting(u64),
    /// Read: its text, and what restoring it would change.
    Read {
        /// The version's text.
        text: String,
        /// The note at the time of opening compared with the version.
        comparison: Comparison,
    },
    /// It could not be read, for this reason.
    Failed(String),
}

/// Reading versions from the vault, for the shell to run off the UI thread
/// with [`HistoryWork::run`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HistoryWork {
    /// List the note's versions.
    List {
        /// The note.
        note: VaultPath,
        /// The request this answers.
        ticket: u64,
    },
    /// Read a version and compare the note's text with it.
    Read {
        /// The note.
        note: VaultPath,
        /// The version.
        version: NoteVersion,
        /// The note's text now, to compare.
        now: String,
        /// The request this answers.
        ticket: u64,
    },
}

/// How a piece of [`HistoryWork`] turned out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HistoryOutcome {
    /// The note's versions, newest first, or why they could not be listed.
    Listed {
        /// The request this answers.
        ticket: u64,
        /// The versions, or the failure described for the user.
        result: Result<Vec<NoteVersion>, String>,
    },
    /// A version's text with the comparison, or why it could not be read.
    Read {
        /// The request this answers.
        ticket: u64,
        /// The text and comparison, or the failure described for the user.
        result: Result<(String, Comparison), String>,
    },
}

impl HistoryWork {
    /// Does the work on `vault`. It blocks on the disk, and comparing a long
    /// note takes a moment, so the shell runs it off the UI thread.
    pub(crate) fn run(self, vault: &Vault) -> HistoryOutcome {
        match self {
            Self::List { note, ticket } => HistoryOutcome::Listed {
                ticket,
                result: vault.versions(&note).map_err(|error| error.to_string()),
            },
            Self::Read {
                note,
                version,
                now,
                ticket,
            } => HistoryOutcome::Read {
                ticket,
                result: vault
                    .read_version(&note, &version)
                    .map(|text| {
                        let comparison = Comparison::of(&now, &text);
                        (text, comparison)
                    })
                    .map_err(|error| error.to_string()),
            },
        }
    }
}

impl VersionHistory {
    /// Lists `note`'s versions again: when the panel opens, when another
    /// note opens, and after the note was saved or changed on disk. The
    /// versions listed before stay on show until the new list lands; a
    /// different note starts empty and closes the opened version. With no
    /// note open there is nothing to list.
    pub(crate) fn list(&mut self, note: Option<&VaultPath>) -> Option<HistoryWork> {
        if self.note.as_ref() != note {
            self.forget();
            self.note = note.cloned();
        }
        let note = self.note.clone()?;
        let ticket = self.next_ticket();
        self.listing = Some(ticket);
        Some(HistoryWork::List { note, ticket })
    }

    /// Opens the version at `index` in the list, to compare the note's text
    /// `now` with it; `None` when there is no such version.
    pub(crate) fn open(&mut self, index: usize, now: String) -> Option<HistoryWork> {
        let version = self.versions.get(index)?.clone();
        let note = self.note.clone()?;
        let ticket = self.next_ticket();
        self.opened = Some(OpenedVersion {
            version: version.clone(),
            reading: Reading::Waiting(ticket),
        });
        Some(HistoryWork::Read {
            note,
            version,
            now,
            ticket,
        })
    }

    /// Starts over with no note, as when another vault opens, whose notes
    /// may share paths with this one's. Tickets stay unique, so a late
    /// outcome for the previous vault is dropped.
    pub(crate) fn forget(&mut self) {
        *self = Self {
            last_ticket: self.last_ticket,
            ..Self::default()
        };
    }

    /// Closes the opened version, back to the list.
    pub(crate) fn close(&mut self) {
        self.opened = None;
    }

    /// Takes in finished work; outcomes of requests overtaken by newer ones
    /// are dropped.
    pub(crate) fn finish(&mut self, outcome: HistoryOutcome) {
        match outcome {
            HistoryOutcome::Listed { ticket, result } => {
                if self.listing != Some(ticket) {
                    return;
                }
                self.listing = None;
                match result {
                    Ok(versions) => {
                        self.versions = versions;
                        self.failure = None;
                    }
                    Err(failure) => {
                        self.versions.clear();
                        self.failure = Some(failure);
                    }
                }
            }
            HistoryOutcome::Read { ticket, result } => {
                let Some(opened) = self
                    .opened
                    .as_mut()
                    .filter(|opened| opened.reading == Reading::Waiting(ticket))
                else {
                    return;
                };
                opened.reading = match result {
                    Ok((text, comparison)) => Reading::Read { text, comparison },
                    Err(failure) => Reading::Failed(failure),
                };
            }
        }
    }

    /// The versions listed, newest first.
    pub(crate) fn versions(&self) -> &[NoteVersion] {
        &self.versions
    }

    /// Whether a listing is on its way.
    pub(crate) fn is_listing(&self) -> bool {
        self.listing.is_some()
    }

    /// Why the versions could not be listed, when they couldn't.
    pub(crate) fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }

    /// The version opened to compare, if any.
    pub(crate) fn opened(&self) -> Option<&OpenedVersion> {
        self.opened.as_ref()
    }

    /// The opened version's text, when it is read and restoring it would
    /// change the note.
    pub(crate) fn restorable(&self) -> Option<&str> {
        match &self.opened.as_ref()?.reading {
            Reading::Read { text, comparison } if !comparison.is_same() => Some(text),
            _ => None,
        }
    }

    fn next_ticket(&mut self) -> u64 {
        self.last_ticket += 1;
        self.last_ticket
    }
}

#[cfg(test)]
mod tests;
