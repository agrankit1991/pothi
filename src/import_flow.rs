// SPDX-License-Identifier: MIT OR Apache-2.0

//! One import as the app follows it (D66): the question which folder of
//! the vault the chosen files go into, the copying in the background, the
//! questions about files whose names are taken, asked once the copying is
//! done, the copying of the ones to keep, and the report.
//!
//! The copying is `pothi_vault::Import`'s, driven off the UI thread by
//! [`copy`]. This module is what the app knows between that work's
//! messages. Each run of copying has a [`RunTicket`], so a run the app gave
//! up on (the vault locked, another opened) changes nothing when it
//! reports, and a flag the run reads between two steps, so it stops when
//! asked.

use crate::file_form;
use pothi_vault::{Clash, EntryKind, Import, ImportReport, Tree, VaultPath};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// How many steps of copying pass between two reports of progress: often
/// enough to see the count move, seldom enough to cost nothing.
const PROGRESS_EVERY: usize = 32;

/// Names one run of copying, so its messages are told from another run's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RunTicket(u64);

/// A run of copying for the app to start in the background.
#[derive(Debug, Clone)]
pub(crate) struct Run {
    /// Names the run in the messages it sends.
    pub(crate) ticket: RunTicket,
    /// Set when the run is to stop before its end.
    pub(crate) stop: Arc<AtomicBool>,
}

/// What the user chose for a file whose name is taken in the vault.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClashChoice {
    /// The file stays out of the vault.
    LeaveOut,
    /// The file comes in beside the other, under a numbered name.
    KeepBoth,
}

/// What an import shows while it is under way or just done.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Stage<'a> {
    /// The user is asked which folder what they chose goes into.
    Confirming {
        /// The files and folders chosen, outside the vault.
        sources: &'a [PathBuf],
        /// The folder picked so far; `None` is the vault's top level.
        into: Option<&'a VaultPath>,
    },
    /// Files are being copied.
    Copying {
        /// How many files and folders are in so far.
        brought_in: usize,
        /// Whether the run was asked to stop.
        is_stopping: bool,
        /// The folder they go into; `None` is the vault's top level.
        into: Option<&'a VaultPath>,
    },
    /// The user is asked about a file whose name is taken.
    Asking {
        /// The file asked about.
        clash: &'a Clash,
        /// How many more wait to be asked about.
        others: usize,
        /// Whether the answer goes for all of them.
        is_for_all: bool,
    },
    /// The import is over.
    Finished {
        /// What it did. Its clashes are the files the user left out.
        report: &'a ImportReport,
        /// Whether it was stopped before its end.
        was_stopped: bool,
        /// The folder it went into; `None` is the vault's top level.
        into: Option<&'a VaultPath>,
    },
}

/// An import from the moment its files are chosen until its report is
/// closed. One import runs at a time.
#[derive(Debug, Default)]
pub(crate) struct ImportFlow {
    /// The number of the last ticket handed out.
    last_ticket: u64,
    /// The vault folder the import under way goes into; `None` is the
    /// vault's top level.
    into: Option<VaultPath>,
    state: State,
}

#[derive(Debug, Default)]
enum State {
    /// No import is under way.
    #[default]
    Idle,
    /// The user is asked where `sources` go.
    Confirming { sources: Vec<PathBuf> },
    Copying {
        run: Run,
        /// What this run has brought in so far.
        brought_in: usize,
        /// What the runs before it did.
        earlier: ImportReport,
    },
    Asking {
        /// The clashes not yet answered; the first is asked about.
        waiting: VecDeque<Clash>,
        /// The files to bring in beside the entries of their names.
        kept: Vec<Clash>,
        is_for_all: bool,
        /// What was done so far; its clashes are the files left out.
        report: ImportReport,
    },
    Finished {
        report: ImportReport,
        was_stopped: bool,
    },
}

impl ImportFlow {
    /// Whether an import is under way or its report still shows.
    pub(crate) fn is_active(&self) -> bool {
        !matches!(self.state, State::Idle)
    }

    /// What to show of the import, when there is one.
    pub(crate) fn stage(&self) -> Option<Stage<'_>> {
        let into = self.into.as_ref();
        match &self.state {
            State::Idle => None,
            State::Confirming { sources } => Some(Stage::Confirming { sources, into }),
            State::Copying {
                run,
                brought_in,
                earlier,
            } => Some(Stage::Copying {
                brought_in: earlier.brought_in() + brought_in,
                is_stopping: run.stop.load(Ordering::Relaxed),
                into,
            }),
            State::Asking {
                waiting,
                is_for_all,
                ..
            } => waiting.front().map(|clash| Stage::Asking {
                clash,
                others: waiting.len() - 1,
                is_for_all: *is_for_all,
            }),
            State::Finished {
                report,
                was_stopped,
            } => Some(Stage::Finished {
                report,
                was_stopped: *was_stopped,
                into,
            }),
        }
    }

    /// Takes in the files and folders the user chose, with the vault
    /// folder proposed for them (`None` for the vault's top level), and
    /// asks the user to confirm where they go: nothing is copied before
    /// [`confirm`](Self::confirm). Returns whether the question is asked;
    /// it is not for nothing chosen, nor while another import is under way
    /// or its report still shows.
    pub(crate) fn propose(&mut self, sources: Vec<PathBuf>, into: Option<VaultPath>) -> bool {
        if self.is_active() || sources.is_empty() {
            return false;
        }
        self.into = into;
        self.state = State::Confirming { sources };
        true
    }

    /// Takes in the folder at `index` of [`file_form::folder_choices`] for
    /// `tree`, as a dropdown reports the user's pick, while the user is
    /// asked where the import goes; an index past the end changes nothing.
    pub(crate) fn choose_folder(&mut self, tree: &Tree, index: usize) {
        if !matches!(self.state, State::Confirming { .. }) {
            return;
        }
        if let Some(folder) = file_form::folder_choices(tree, None).into_iter().nth(index) {
            self.into = folder;
        }
    }

    /// Begins the import the user confirmed, and gives the run of copying
    /// to start with what to copy and the vault folder it goes into.
    /// `None` when no question is waiting, and while the folder picked is
    /// not among the folders of `tree`, such as one another program
    /// removed since: the question keeps waiting for another folder.
    pub(crate) fn confirm(
        &mut self,
        tree: &Tree,
    ) -> Option<(Run, Vec<PathBuf>, Option<VaultPath>)> {
        let State::Confirming { sources } = &mut self.state else {
            return None;
        };
        let is_there = self
            .into
            .as_ref()
            .is_none_or(|folder| tree.kind_of(folder) == Some(EntryKind::Folder));
        if !is_there {
            return None;
        }
        let sources = std::mem::take(sources);
        let run = self.copy_after(ImportReport::default());
        Some((run, sources, self.into.clone()))
    }

    /// Takes in how many files and folders the run `ticket` names has
    /// brought in so far. Returns whether that run is the one under way.
    pub(crate) fn progress(&mut self, ticket: RunTicket, so_far: usize) -> bool {
        match &mut self.state {
            State::Copying {
                run, brought_in, ..
            } if run.ticket == ticket => {
                *brought_in = so_far;
                true
            }
            _ => false,
        }
    }

    /// Asks the run under way to stop after the file it is copying.
    pub(crate) fn stop(&mut self) {
        if let State::Copying { run, .. } = &self.state {
            run.stop.store(true, Ordering::Relaxed);
        }
    }

    /// Takes in what the run `ticket` names did. The files whose names are
    /// taken are asked about next, unless the run was stopped; with none,
    /// the import is over. Returns whether that run is the one under way,
    /// so the vault's files changed and are worth listing again.
    pub(crate) fn finish(&mut self, ticket: RunTicket, done: ImportReport) -> bool {
        let State::Copying { run, earlier, .. } = &mut self.state else {
            return false;
        };
        if run.ticket != ticket {
            return false;
        }
        let was_stopped = run.stop.load(Ordering::Relaxed);
        let mut report = std::mem::take(earlier);
        // The clashes already in the report are the files the user left
        // out; the ones this run met are still to be asked about.
        let met = done.clashes.len();
        report.absorb(done);
        self.state = if was_stopped || met == 0 {
            State::Finished {
                report,
                was_stopped,
            }
        } else {
            let left_out = report.clashes.len() - met;
            let waiting = report.clashes.split_off(left_out).into();
            State::Asking {
                waiting,
                kept: Vec::new(),
                is_for_all: false,
                report,
            }
        };
        true
    }

    /// Sets whether the next answer goes for every file still waiting.
    pub(crate) fn set_for_all(&mut self, for_all: bool) {
        if let State::Asking { is_for_all, .. } = &mut self.state {
            *is_for_all = for_all;
        }
    }

    /// Takes the user's choice for the file asked about, and for all the
    /// others when that was asked for. Once every file is answered, the
    /// ones to keep are returned with the run that copies them; with none
    /// to keep the import is over.
    pub(crate) fn choose(&mut self, choice: ClashChoice) -> Option<(Run, Vec<Clash>)> {
        let State::Asking {
            waiting,
            kept,
            is_for_all,
            report,
        } = &mut self.state
        else {
            return None;
        };
        let answered = if *is_for_all { waiting.len() } else { 1 };
        let chosen = waiting.drain(..answered.min(waiting.len()));
        match choice {
            ClashChoice::KeepBoth => kept.extend(chosen),
            ClashChoice::LeaveOut => report.clashes.extend(chosen),
        }
        if !waiting.is_empty() {
            return None;
        }
        let (kept, report) = (std::mem::take(kept), std::mem::take(report));
        if kept.is_empty() {
            self.state = State::Finished {
                report,
                was_stopped: false,
            };
            return None;
        }
        Some((self.copy_after(report), kept))
    }

    /// Closes what waits for the user with no copying behind it: the
    /// question where an import goes, which gives the import up, or the
    /// report of an import that is over.
    pub(crate) fn close(&mut self) {
        if matches!(
            self.state,
            State::Confirming { .. } | State::Finished { .. }
        ) {
            self.state = State::Idle;
        }
    }

    /// Gives the import up, whatever its stage, and stops its copying: for
    /// when its vault closes or locks. A run still copying reports to
    /// nobody.
    pub(crate) fn abandon(&mut self) {
        self.stop();
        self.state = State::Idle;
    }

    /// Enters the copying stage with a new run, after runs that did
    /// `earlier`.
    fn copy_after(&mut self, earlier: ImportReport) -> Run {
        self.last_ticket += 1;
        let run = Run {
            ticket: RunTicket(self.last_ticket),
            stop: Arc::default(),
        };
        self.state = State::Copying {
            run: run.clone(),
            brought_in: 0,
            earlier,
        };
        run
    }
}

/// Drives `import` to its end, or until `stop` is set, on the thread that
/// calls it, and gives what it did. `progress` hears how many files and
/// folders are in, every few steps.
pub(crate) fn copy(
    mut import: Import,
    stop: &AtomicBool,
    mut progress: impl FnMut(usize),
) -> ImportReport {
    let mut steps = 0;
    while !stop.load(Ordering::Relaxed) && import.step() {
        steps += 1;
        if steps % PROGRESS_EVERY == 0 {
            progress(import.report().brought_in());
        }
    }
    import.into_report()
}

#[cfg(test)]
mod tests;
