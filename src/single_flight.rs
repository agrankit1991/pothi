// SPDX-License-Identifier: MIT OR Apache-2.0

//! Background work that is asked for again and again and runs one at a
//! time (the single-flight pattern): listing the vault and reading its
//! index, which every change to its files asks for. A request that comes
//! while a run is under way is remembered, and one more run follows that
//! one, so a burst of changes costs two runs however long it lasts and
//! runs never pile up.

/// Names one run, so its result is told from a run that was given up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FlightTicket(u64);

/// What the end of a run means for its result and for what comes next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Landing {
    /// Whether the work was asked for again while this run was under way,
    /// so its result may miss what that request was about.
    pub(crate) is_overtaken: bool,
    /// The run to start now, when the work was asked for again.
    pub(crate) next: Option<FlightTicket>,
}

/// Which run of some background work is under way, and whether another is
/// due after it.
#[derive(Debug, Default)]
pub(crate) struct SingleFlight {
    /// The newest ticket given out.
    last: u64,
    is_under_way: bool,
    /// Whether the work was asked for while the run under way ran.
    is_due: bool,
}

impl SingleFlight {
    /// Asks for the work to be done. `Some` is the run to start now; `None`
    /// says a run is under way, and that another follows it: its ticket
    /// comes from [`landed`](Self::landed).
    pub(crate) fn request(&mut self) -> Option<FlightTicket> {
        if self.is_under_way {
            self.is_due = true;
            return None;
        }
        Some(self.start())
    }

    /// Takes in the end of the run `ticket` names. `None` for a run that
    /// was given up: its result is dropped and nothing follows it.
    pub(crate) fn landed(&mut self, ticket: FlightTicket) -> Option<Landing> {
        if !self.is_under_way || ticket != FlightTicket(self.last) {
            return None;
        }
        self.is_under_way = false;
        let is_overtaken = std::mem::take(&mut self.is_due);
        Some(Landing {
            is_overtaken,
            next: is_overtaken.then(|| self.start()),
        })
    }

    /// Gives up the run under way and the one due after it, such as when
    /// another vault opens: a result still on its way is dropped.
    pub(crate) fn abandon(&mut self) {
        // A ticket never given out, so the run under way can't land.
        self.last += 1;
        self.is_under_way = false;
        self.is_due = false;
    }

    fn start(&mut self) -> FlightTicket {
        self.last += 1;
        self.is_under_way = true;
        FlightTicket(self.last)
    }
}

#[cfg(test)]
mod tests;
