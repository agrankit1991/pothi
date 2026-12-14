// SPDX-License-Identifier: MIT OR Apache-2.0

//! One import as the app follows it (D66): the copying in the background,
//! the questions about files whose names are taken, asked once the copying
//! is done, the copying of the ones to keep, and the report.
//!
//! The copying is `pothi_vault::Import`'s, driven off the UI thread by
//! [`copy`]. This module is what the app knows between that work's
//! messages. Each run of copying has a [`RunTicket`], so a run the app gave
//! up on (the vault locked, another opened) changes nothing when it
//! reports, and a flag the run reads between two steps, so it stops when
//! asked.

use pothi_vault::{Clash, Import, ImportReport};
use std::collections::VecDeque;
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
    /// Files are being copied.
    Copying {
        /// How many files and folders are in so far.
        brought_in: usize,
        /// Whether the run was asked to stop.
        is_stopping: bool,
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
    },
}

/// An import from the moment its files are chosen until its report is
/// closed. One import runs at a time.
#[derive(Debug, Default)]
pub(crate) struct ImportFlow {
    /// The number of the last ticket handed out.
    last_ticket: u64,
    state: State,
}

#[derive(Debug, Default)]
enum State {
    /// No import is under way.
    #[default]
    Idle,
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
        match &self.state {
            State::Idle => None,
            State::Copying {
                run,
                brought_in,
                earlier,
            } => Some(Stage::Copying {
                brought_in: earlier.brought_in() + brought_in,
                is_stopping: run.stop.load(Ordering::Relaxed),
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
            }),
        }
    }

    /// Begins an import and gives the run of copying to start; `None`
    /// while another import is under way or its report still shows.
    pub(crate) fn start(&mut self) -> Option<Run> {
        if self.is_active() {
            return None;
        }
        Some(self.copy_after(ImportReport::default()))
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

    /// Closes the report of an import that is over.
    pub(crate) fn close(&mut self) {
        if matches!(self.state, State::Finished { .. }) {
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
