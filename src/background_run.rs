// SPDX-License-Identifier: MIT OR Apache-2.0

//! Runs of long work the app starts in the background and follows by
//! messages: the copying of an import, the check of its copies, the
//! writing of an export. Each [`Run`] has a [`RunTicket`], so a run the
//! app gave up on (the vault locked, another opened) changes nothing when
//! it reports, and a flag the work reads between two steps, so it stops
//! when asked.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Names one run, so its messages are told from another run's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RunTicket(u64);

/// A run of work for the app to start in the background.
#[derive(Debug, Clone)]
pub(crate) struct Run {
    /// Names the run in the messages it sends.
    pub(crate) ticket: RunTicket,
    /// Set when the run is to stop before its end.
    pub(crate) stop: Arc<AtomicBool>,
}

impl Run {
    /// Asks the work to stop after the step it is on.
    pub(crate) fn ask_to_stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Whether the work was asked to stop.
    pub(crate) fn is_stopping(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

/// The runs one flow has begun, each under a ticket no other of them has.
#[derive(Debug, Default)]
pub(crate) struct Runs {
    /// The number of the last ticket handed out.
    last: u64,
}

impl Runs {
    /// A new run, not yet asked to stop.
    pub(crate) fn begin(&mut self) -> Run {
        self.last += 1;
        Run {
            ticket: RunTicket(self.last),
            stop: Arc::default(),
        }
    }
}

#[cfg(test)]
mod tests;
