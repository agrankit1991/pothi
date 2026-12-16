// SPDX-License-Identifier: MIT OR Apache-2.0

//! A plugin that is running, and the calls Pothi makes into it.

use wasmtime::{Store, Trap};

use crate::bindings::Plugin as Exports;
use crate::host_state::HostState;
use crate::{Command, Panel, Place, bounds};

/// Why a call into a plugin gave no answer. The plugin is stopped by then:
/// the one who holds it drops it and tells the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The call used up its fuel ([`crate::Limits::fuel_per_call`]), as a
    /// plugin caught in a loop does.
    RanTooLong,
    /// The plugin stopped itself or was stopped: it panicked, ran out of
    /// memory, or broke a rule of WebAssembly. Holds wasmtime's reason, cut
    /// to one line.
    Stopped(String),
}

impl Failure {
    /// The failure wasmtime's `error` tells of.
    fn of(error: &wasmtime::Error) -> Self {
        if error.downcast_ref::<Trap>() == Some(&Trap::OutOfFuel) {
            Self::RanTooLong
        } else {
            Self::Stopped(bounds::shown(&error.to_string()))
        }
    }
}

/// A plugin set up with the permissions the user granted, holding its own
/// memory between calls. Every call is given the sandbox's fuel anew, and
/// its answer is checked and bounded (`bounds.rs`) before it is returned.
/// A call blocks its thread until the plugin answers or is stopped, so the
/// app calls from background work.
pub struct RunningPlugin {
    /// The plugin's store: its memory, its fuel and Pothi's side of it.
    store: Store<HostState>,
    /// The functions the plugin exports.
    exports: Exports,
    /// The fuel each call starts with.
    fuel_per_call: u64,
}

impl RunningPlugin {
    /// A run of the plugin set up in `store`, whose functions are
    /// `exports`.
    pub(crate) fn new(store: Store<HostState>, exports: Exports, fuel_per_call: u64) -> Self {
        Self {
            store,
            exports,
            fuel_per_call,
        }
    }

    /// Makes one call into the plugin with a call's worth of fuel.
    fn call<T>(
        &mut self,
        call: impl FnOnce(&Exports, &mut Store<HostState>) -> wasmtime::Result<T>,
    ) -> Result<T, Failure> {
        let fuelled = self.store.set_fuel(self.fuel_per_call);
        fuelled
            .and_then(|()| call(&self.exports, &mut self.store))
            .map_err(|error| Failure::of(&error))
    }

    /// The commands the plugin offers, at most [`crate::COMMANDS_SHOWN`].
    ///
    /// # Errors
    ///
    /// [`Failure`] when the plugin was stopped.
    pub fn commands(&mut self) -> Result<Vec<Command>, Failure> {
        let commands = self.call(|exports, store| exports.call_commands(store))?;
        Ok(bounds::commands(commands))
    }

    /// Runs the plugin's command with the id `command`, and gives the
    /// place the plugin asks Pothi to go to afterwards, if any.
    ///
    /// # Errors
    ///
    /// [`Failure`] when the plugin was stopped.
    pub fn run(&mut self, command: &str) -> Result<Option<Place>, Failure> {
        let place = self.call(|exports, store| exports.call_run(store, command))?;
        Ok(place.as_ref().and_then(bounds::place))
    }

    /// What the plugin's panel shows; `None` when it has no panel.
    ///
    /// # Errors
    ///
    /// [`Failure`] when the plugin was stopped.
    pub fn panel(&mut self) -> Result<Option<Panel>, Failure> {
        let panel = self.call(|exports, store| exports.call_panel(store))?;
        Ok(panel.map(bounds::panel))
    }

    /// Tells the plugin that the row with the id `row` was pressed, and
    /// gives the place it asks Pothi to go to, if any.
    ///
    /// # Errors
    ///
    /// [`Failure`] when the plugin was stopped.
    pub fn pressed(&mut self, row: &str) -> Result<Option<Place>, Failure> {
        let place = self.call(|exports, store| exports.call_pressed(store, row))?;
        Ok(place.as_ref().and_then(bounds::place))
    }

    /// Tells the plugin that the checkbox of the row with the id `row`
    /// was pressed.
    ///
    /// # Errors
    ///
    /// [`Failure`] when the plugin was stopped.
    pub fn toggled(&mut self, row: &str) -> Result<(), Failure> {
        self.call(|exports, store| exports.call_toggled(store, row))
    }
}
