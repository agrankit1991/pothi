// SPDX-License-Identifier: MIT OR Apache-2.0

//! The sandbox plugins are loaded into and its limits.

use std::collections::BTreeSet;

use wasmtime::component::Component;
use wasmtime::{Config, Engine};

use crate::plugin::Plugin;
use crate::{Permission, bounds};

/// How much one plugin may take of the machine. A plugin that goes over
/// either limit is stopped; Pothi goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The work one call into a plugin may do, in wasmtime's fuel: about
    /// one unit for each instruction the plugin runs. Fuel is counted, not
    /// timed, so a call is cut off at the same point on every machine.
    pub fuel_per_call: u64,
    /// The most memory a plugin may hold, in bytes.
    pub memory_bytes: usize,
}

impl Default for Limits {
    /// A billion instructions for a call, which a plugin that only lists
    /// and sorts never comes near, and 64 MiB of memory.
    fn default() -> Self {
        Self {
            fuel_per_call: 1_000_000_000,
            memory_bytes: 64 << 20,
        }
    }
}

/// Why the sandbox could not be set up on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxError(pub String);

/// Why some bytes were not loaded as a plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadError {
    /// They are no component of the plugin world: not WebAssembly, a
    /// plain module, or a component with other exports. Holds wasmtime's
    /// reason, cut to one line.
    NotAPlugin(String),
    /// The component imports something Pothi does not offer, named here.
    /// A plugin built against WASI, which reaches for files, clocks and
    /// the terminal, ends so.
    AsksForUnknown(String),
}

/// The place plugins run in: a WebAssembly engine that gives a component
/// nothing but the imports Pothi links, counts its work and bounds its
/// memory. One serves every plugin.
#[derive(Clone)]
pub struct Sandbox {
    /// The engine every plugin is compiled for.
    engine: Engine,
    /// What each plugin may take.
    limits: Limits,
}

impl Sandbox {
    /// A sandbox whose plugins run within `limits`.
    ///
    /// # Errors
    ///
    /// [`SandboxError`] when wasmtime cannot run on this machine.
    pub fn new(limits: Limits) -> Result<Self, SandboxError> {
        let mut config = Config::new();
        config.wasm_component_model(true).consume_fuel(true);
        let engine = Engine::new(&config).map_err(|error| SandboxError(error.to_string()))?;
        Ok(Self { engine, limits })
    }

    /// Loads a plugin from the bytes of its file: compiles it and reads
    /// what it asks for. None of its code runs.
    ///
    /// # Errors
    ///
    /// [`LoadError`] when the bytes are no plugin, or one that imports
    /// what Pothi does not offer.
    pub fn load(&self, bytes: &[u8]) -> Result<Plugin, LoadError> {
        let not_a_plugin =
            |error: wasmtime::Error| LoadError::NotAPlugin(bounds::shown(&error.to_string()));
        let component = Component::from_binary(&self.engine, bytes).map_err(not_a_plugin)?;
        let mut asks_for = BTreeSet::new();
        for (import, _) in component.component_type().imports(&self.engine) {
            if import == Plugin::TYPES {
                continue;
            }
            let permission = Permission::of_interface(import)
                .ok_or_else(|| LoadError::AsksForUnknown(bounds::shown(import)))?;
            asks_for.insert(permission);
        }
        let plugin = Plugin::new(self.engine.clone(), component, asks_for, self.limits);
        plugin.checked().map_err(not_a_plugin)
    }
}
