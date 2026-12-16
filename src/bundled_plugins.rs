// SPDX-License-Identifier: MIT OR Apache-2.0

//! The plugins that ship inside Pothi (D103): Pothi's own features built
//! against the plugin contract (D7). Each is a component in Pothi's
//! binary, run in the sandbox as any plugin is and off until the user
//! turns it on.

use crate::plugin_name::PluginName;

/// The todo list (`plugins/todo`), as `just bundled-plugins` built it.
const TODO: &[u8] = include_bytes!("../plugins/built/todo.wasm");

/// Every plugin that ships inside Pothi: its name and its component.
const BUNDLED: [(&str, &[u8]); 1] = [("todo", TODO)];

/// The component of the plugin `name` that ships inside Pothi; `None`
/// when none of that name does.
pub(crate) fn component(name: &PluginName) -> Option<&'static [u8]> {
    let found = BUNDLED
        .iter()
        .find(|(bundled, _)| *bundled == name.as_str());
    found.map(|(_, component)| *component)
}

/// The names of the plugins that ship inside Pothi.
pub(crate) fn names() -> Vec<PluginName> {
    let names = BUNDLED.iter().filter_map(|(name, _)| PluginName::new(name));
    names.collect()
}

#[cfg(test)]
mod tests;
