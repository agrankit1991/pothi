// SPDX-License-Identifier: MIT OR Apache-2.0

//! Keeps Pothi's memory to itself once it holds an encrypted vault's
//! secrets (D56): the password as it is typed, the vault's key, and the
//! notes it opens. With the memory closed no other program of the same
//! user attaches a debugger or reads `/proc/<pid>/mem`, and a crash writes
//! no core dump. A program running as root still can.
//!
//! The desktop portal refuses a caller whose `/proc/<pid>/root` it can't
//! open, which closing the memory brings about, so the memory opens again
//! for exactly as long as a portal call runs (checked 2026-12-14 against
//! xdg-desktop-portal 1.22.1).

use std::sync::{Mutex, PoisonError};

/// Whether the memory is to be closed, and how many portal calls want it
/// open meanwhile.
#[derive(Default)]
struct State {
    is_closed: bool,
    portal_calls: usize,
}

static STATE: Mutex<State> = Mutex::new(State {
    is_closed: false,
    portal_calls: 0,
});

/// Closes Pothi's memory to other programs from now until Pothi exits.
/// Called before the first secret is typed; calling it again changes
/// nothing.
pub(crate) fn close() {
    change(|state| state.is_closed = true);
}

/// Opens the memory for a call to the desktop portal, until the returned
/// value is dropped. Hold it across the whole call, the wait for the
/// user's answer included.
#[must_use]
pub(crate) fn open_for_portal() -> PortalCall {
    change(|state| state.portal_calls += 1);
    PortalCall(())
}

/// A call to the desktop portal under way; dropping it closes the memory
/// again, unless another call is still running.
pub(crate) struct PortalCall(());

impl Drop for PortalCall {
    fn drop(&mut self) {
        change(|state| state.portal_calls -= 1);
    }
}

/// Changes the state and brings the process in line with it, as one step,
/// so two threads never leave the process in the older state.
fn change(update: impl FnOnce(&mut State)) {
    let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    update(&mut state);
    set_readable(!state.is_closed || state.portal_calls > 0);
}

/// Tells the kernel whether other programs of the same user may read this
/// process (`PR_SET_DUMPABLE`). A refusal is logged: Pothi goes on, as
/// open as before.
#[cfg(target_os = "linux")]
fn set_readable(readable: bool) {
    use rustix::process::{DumpableBehavior, set_dumpable_behavior};
    let behavior = if readable {
        DumpableBehavior::Dumpable
    } else {
        DumpableBehavior::NotDumpable
    };
    if let Err(error) = set_dumpable_behavior(behavior) {
        tracing::warn!(target: "pothi::private_memory", %error, "the memory's protection could not be changed");
    }
}

/// Other platforms have no such switch; the memory stays as it is.
#[cfg(not(target_os = "linux"))]
fn set_readable(_readable: bool) {}

#[cfg(test)]
mod tests;
