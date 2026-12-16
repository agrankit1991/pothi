// SPDX-License-Identifier: MIT OR Apache-2.0

//! A plugin that is loaded but not running.

use std::collections::BTreeSet;

use wasmtime::component::{Component, HasSelf, Linker};
use wasmtime::{Engine, Store, StoreLimitsBuilder};

use crate::bindings::Plugin as Exports;
use crate::bindings::pothi::plugin::{note_edits, notes, types};
use crate::host_state::HostState;
use crate::running_plugin::RunningPlugin;
use crate::{Limits, Notes, Permission, bounds};

/// Why a plugin was not started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartError {
    /// The plugin asks for these permissions and they were not granted.
    NotGranted(BTreeSet<Permission>),
    /// The plugin could not be set up within its limits. Holds wasmtime's
    /// reason, cut to one line.
    Failed(String),
}

/// A plugin compiled and read, none of whose code has run. It tells what
/// it asks for, so the user can be shown that before granting it, and is
/// started any number of times.
#[derive(Clone)]
pub struct Plugin {
    /// The sandbox's engine.
    engine: Engine,
    /// The compiled component.
    component: Component,
    /// The permissions whose interfaces the component imports.
    asks_for: BTreeSet<Permission>,
    /// What a run of it may take.
    limits: Limits,
}

impl Plugin {
    /// The interface that only names the contract's data; importing it
    /// asks for nothing.
    pub(crate) const TYPES: &'static str = "pothi:plugin/types@0.1.0";

    /// A plugin of `component`, which imports the interfaces of
    /// `asks_for` and no other.
    pub(crate) fn new(
        engine: Engine,
        component: Component,
        asks_for: BTreeSet<Permission>,
        limits: Limits,
    ) -> Self {
        Self {
            engine,
            component,
            asks_for,
            limits,
        }
    }

    /// The permissions the plugin asks for. It cannot do what it did not
    /// ask for: a component reaches only what it imports.
    #[must_use]
    pub fn asks_for(&self) -> &BTreeSet<Permission> {
        &self.asks_for
    }

    /// This plugin, once its imports and exports are checked against the
    /// contract with every interface linked.
    ///
    /// # Errors
    ///
    /// wasmtime's error when the component is not of the plugin world.
    pub(crate) fn checked(self) -> wasmtime::Result<Self> {
        let everything = Permission::ALL.into_iter().collect();
        let linked = self.linker(&everything)?.instantiate_pre(&self.component)?;
        crate::bindings::PluginPre::new(linked)?;
        Ok(self)
    }

    /// A linker that holds the interfaces of `granted` and no other, so a
    /// component that imports more cannot be set up at all.
    fn linker(&self, granted: &BTreeSet<Permission>) -> wasmtime::Result<Linker<HostState>> {
        let mut linker = Linker::new(&self.engine);
        types::add_to_linker::<_, HasSelf<_>>(&mut linker, |state| state)?;
        for permission in granted {
            match permission {
                Permission::ReadNotes => {
                    notes::add_to_linker::<_, HasSelf<_>>(&mut linker, |state| state)?;
                }
                Permission::ChangeNotes => {
                    note_edits::add_to_linker::<_, HasSelf<_>>(&mut linker, |state| state)?;
                }
            }
        }
        Ok(linker)
    }

    /// Starts the plugin with the permissions the user `granted`; its
    /// imports reach `notes`. The run has its own memory, which nothing
    /// else shares.
    ///
    /// # Errors
    ///
    /// [`StartError::NotGranted`] when the plugin asks for more than was
    /// granted, before any of its code runs; [`StartError::Failed`] when
    /// it cannot be set up within its limits.
    pub fn start(
        &self,
        granted: &BTreeSet<Permission>,
        notes: Box<dyn Notes>,
    ) -> Result<RunningPlugin, StartError> {
        let missing: BTreeSet<Permission> = self.asks_for.difference(granted).copied().collect();
        if !missing.is_empty() {
            return Err(StartError::NotGranted(missing));
        }
        self.started(granted, notes)
            .map_err(|error| StartError::Failed(bounds::shown(&error.to_string())))
    }

    /// The plugin set up in a store of its own, with only the interfaces
    /// of `granted` linked.
    fn started(
        &self,
        granted: &BTreeSet<Permission>,
        notes: Box<dyn Notes>,
    ) -> wasmtime::Result<RunningPlugin> {
        let limits = StoreLimitsBuilder::new()
            .memory_size(self.limits.memory_bytes)
            .build();
        let mut store = Store::new(&self.engine, HostState { notes, limits });
        store.limiter(|state| &mut state.limits);
        store.set_fuel(self.limits.fuel_per_call)?;
        let exports = Exports::instantiate(&mut store, &self.component, &self.linker(granted)?)?;
        Ok(RunningPlugin::new(
            store,
            exports,
            self.limits.fuel_per_call,
        ))
    }
}
