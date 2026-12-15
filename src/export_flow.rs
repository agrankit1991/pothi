// SPDX-License-Identifier: MIT OR Apache-2.0

//! One export as the app follows it (D75): the question whether to write
//! the plain copy where it would go, the writing in the background, and
//! the report.
//!
//! The writing is `pothi_vault::Export`'s, driven off the UI thread by
//! [`write()`]. This module is what the app knows between that work's
//! messages.

use crate::background_run::{Run, RunTicket, Runs};
use pothi_vault::{Export, ExportReport};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// How many steps of writing pass between two reports of progress: often
/// enough to see the count move, seldom enough to cost nothing.
const PROGRESS_EVERY: usize = 32;

/// What an export shows while it is under way or just done.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Stage<'a> {
    /// The user is asked whether to write the plain copy.
    Confirming {
        /// The new file or folder it would be written as.
        target: &'a Path,
    },
    /// Files are being written.
    Writing {
        /// How many files and folders are written so far.
        written: usize,
        /// Whether the run was asked to stop.
        is_stopping: bool,
        /// The new file or folder being written.
        target: &'a Path,
    },
    /// The export is over.
    Finished {
        /// What it did.
        report: &'a ExportReport,
        /// Whether it was stopped before its end.
        was_stopped: bool,
        /// The new file or folder it wrote.
        target: &'a Path,
    },
}

/// An export from the moment its place is settled until its report is
/// closed. One export runs at a time.
#[derive(Debug, Default)]
pub(crate) struct ExportFlow {
    runs: Runs,
    state: State,
}

#[derive(Debug, Default)]
enum State {
    /// No export is under way.
    #[default]
    Idle,
    /// The user is asked whether to write what `export` holds. Boxed, so
    /// an idle flow costs no more than its tag.
    Confirming { export: Box<Export> },
    Writing {
        run: Run,
        written: usize,
        target: PathBuf,
    },
    Finished {
        report: ExportReport,
        was_stopped: bool,
        target: PathBuf,
    },
}

impl ExportFlow {
    /// Whether an export is under way or its report still shows.
    pub(crate) fn is_active(&self) -> bool {
        !matches!(self.state, State::Idle)
    }

    /// What to show of the export, when there is one.
    pub(crate) fn stage(&self) -> Option<Stage<'_>> {
        match &self.state {
            State::Idle => None,
            State::Confirming { export } => Some(Stage::Confirming {
                target: export.target(),
            }),
            State::Writing {
                run,
                written,
                target,
            } => Some(Stage::Writing {
                written: *written,
                is_stopping: run.is_stopping(),
                target,
            }),
            State::Finished {
                report,
                was_stopped,
                target,
            } => Some(Stage::Finished {
                report,
                was_stopped: *was_stopped,
                target,
            }),
        }
    }

    /// Takes in an export whose place is settled, and asks the user
    /// whether to write it: nothing is written before
    /// [`confirm`](Self::confirm). Returns whether the question is asked;
    /// it is not while another export is under way or its report still
    /// shows.
    pub(crate) fn propose(&mut self, export: Export) -> bool {
        if self.is_active() {
            return false;
        }
        self.state = State::Confirming {
            export: Box::new(export),
        };
        true
    }

    /// Begins the export the user confirmed, and gives the run of writing
    /// to start with what to write. `None` when no question is waiting.
    pub(crate) fn confirm(&mut self) -> Option<(Run, Export)> {
        let State::Confirming { export } = std::mem::take(&mut self.state) else {
            return None;
        };
        let run = self.runs.begin();
        self.state = State::Writing {
            run: run.clone(),
            written: 0,
            target: export.target().to_path_buf(),
        };
        Some((run, *export))
    }

    /// Takes in how many files and folders the run `ticket` names has
    /// written so far. Returns whether that run is the one under way.
    pub(crate) fn progress(&mut self, ticket: RunTicket, so_far: usize) -> bool {
        match &mut self.state {
            State::Writing { run, written, .. } if run.ticket == ticket => {
                *written = so_far;
                true
            }
            _ => false,
        }
    }

    /// Asks the run under way to stop after the file it is writing.
    pub(crate) fn stop(&mut self) {
        if let State::Writing { run, .. } = &self.state {
            run.ask_to_stop();
        }
    }

    /// Takes in what the run `ticket` names did, which ends the export
    /// with its report. Returns whether that run is the one under way.
    pub(crate) fn finish(&mut self, ticket: RunTicket, report: ExportReport) -> bool {
        let State::Writing { run, target, .. } = &mut self.state else {
            return false;
        };
        if run.ticket != ticket {
            return false;
        }
        self.state = State::Finished {
            report,
            was_stopped: run.is_stopping(),
            target: std::mem::take(target),
        };
        true
    }

    /// Closes what waits for the user with no writing behind it: the
    /// question whether to export, which gives the export up, or the
    /// report of an export that is over.
    pub(crate) fn close(&mut self) {
        if matches!(
            self.state,
            State::Confirming { .. } | State::Finished { .. }
        ) {
            self.state = State::Idle;
        }
    }

    /// Gives the export up, whatever its stage, and stops its writing: for
    /// when its vault closes or locks. A run still writing reports to
    /// nobody.
    pub(crate) fn abandon(&mut self) {
        self.stop();
        self.state = State::Idle;
    }
}

/// Drives `export` to its end, or until `stop` is set, on the thread that
/// calls it, and gives what it did. `progress` hears how many files and
/// folders are written, every few steps.
pub(crate) fn write(
    mut export: Export,
    stop: &AtomicBool,
    mut progress: impl FnMut(usize),
) -> ExportReport {
    let mut steps = 0;
    while !stop.load(Ordering::Relaxed) && export.step() {
        steps += 1;
        if steps % PROGRESS_EVERY == 0 {
            progress(export.report().written());
        }
    }
    export.into_report()
}

#[cfg(test)]
mod tests;
