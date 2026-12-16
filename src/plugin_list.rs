// SPDX-License-Identifier: MIT OR Apache-2.0

//! The plugins as the settings screen lists them (D104): every plugin
//! there is to turn on, what each asks for, whether it is on, and the
//! change to the config file a switch asks for. Turning a plugin on
//! grants what the list showed it asks for and nothing else (D99).

use crate::bundled_plugins;
use crate::config_change::ConfigChange;
use crate::fl;
use crate::installed_plugins::{InstalledPlugins, Unusable};
use crate::plugin_name::PluginName;
use crate::plugin_settings::{Granted, spelled};
use pothi_plugins::{Permission, Sandbox};
use std::collections::BTreeSet;

/// A plugin there is to turn on, as it was read for the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ListedPlugin {
    /// Its name.
    pub(crate) name: PluginName,
    /// Whether it ships inside Pothi.
    pub(crate) is_bundled: bool,
    /// The permissions it asks for, or why it cannot be used.
    pub(crate) asks: Result<BTreeSet<Permission>, Unusable>,
}

/// Every plugin of `installed`, and every plugin `turned_on` names even
/// when no such plugin is there, so that it can be turned off: those
/// inside Pothi first, then by name. Reads and compiles each plugin with
/// `sandbox` to learn what it asks for, running none of its code:
/// background work calls it.
pub(crate) fn listed(
    sandbox: &Sandbox,
    installed: &InstalledPlugins,
    turned_on: &Granted,
) -> Vec<ListedPlugin> {
    let mut names: BTreeSet<PluginName> = installed.names().into_iter().collect();
    names.extend(turned_on.keys().cloned());
    let mut listed: Vec<ListedPlugin> = names
        .into_iter()
        .map(|name| ListedPlugin {
            is_bundled: bundled_plugins::component(&name).is_some(),
            asks: installed
                .load(sandbox, &name)
                .map(|plugin| plugin.asks_for().clone()),
            name,
        })
        .collect();
    listed.sort_by_key(|plugin| !plugin.is_bundled);
    listed
}

/// One plugin's row in the settings screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PluginRow {
    /// The plugin's name.
    pub(crate) name: PluginName,
    /// Where it comes from and what it asks for, or why it cannot be
    /// used.
    pub(crate) description: String,
    /// Whether the settings turn it on.
    pub(crate) is_on: bool,
    /// Whether its switch can be pressed: a plugin that cannot be used
    /// can only be turned off.
    pub(crate) can_turn: bool,
}

/// What the user is told `permission` lets a plugin do.
fn told(permission: Permission) -> String {
    match permission {
        Permission::ReadNotes => fl!("plugin-reads-notes"),
        Permission::ChangeNotes => fl!("plugin-changes-notes"),
    }
}

/// The row of `plugin`, with `granted` what the settings allow it, if
/// they turn it on.
fn row(plugin: &ListedPlugin, granted: Option<&BTreeSet<Permission>>) -> PluginRow {
    let mut told_of = vec![if plugin.is_bundled {
        fl!("plugin-from-pothi")
    } else {
        fl!("plugin-from-folder")
    }];
    match &plugin.asks {
        Ok(asks) if asks.is_empty() => told_of.push(fl!("plugin-asks-nothing")),
        Ok(asks) => told_of.extend(asks.iter().map(|&permission| told(permission))),
        Err(unusable) => {
            let reason = unusable.reason(&plugin.name);
            told_of.push(fl!("plugin-unusable", reason = reason));
        }
    }
    // A plugin that came to ask for more than it was allowed does not
    // run until the user allows it anew.
    let asks_more = match (&plugin.asks, granted) {
        (Ok(asks), Some(granted)) => !asks.is_subset(granted),
        _ => false,
    };
    if asks_more {
        told_of.push(fl!("plugin-asks-more"));
    }
    PluginRow {
        name: plugin.name.clone(),
        description: told_of.join(" "),
        is_on: granted.is_some(),
        can_turn: granted.is_some() || plugin.asks.is_ok(),
    }
}

/// The list of plugins in the settings screen. It is read anew each time
/// the screen opens.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PluginList {
    /// The plugins read; `None` while they are being read.
    listed: Option<Vec<ListedPlugin>>,
}

impl PluginList {
    /// Takes in the plugins read.
    pub(crate) fn read(&mut self, listed: Vec<ListedPlugin>) {
        self.listed = Some(listed);
    }

    /// The rows to draw, with `granted` what the settings turn on;
    /// `None` while the plugins are being read.
    pub(crate) fn rows(&self, granted: &Granted) -> Option<Vec<PluginRow>> {
        let listed = self.listed.as_ref()?;
        let rows = listed
            .iter()
            .map(|plugin| row(plugin, granted.get(&plugin.name)));
        Some(rows.collect())
    }

    /// The change to the config file that turns the plugin `name` on or
    /// off. Turning it on allows what the list shows it asks for; `None`
    /// for a plugin the list does not hold or that cannot be used.
    pub(crate) fn turned(&self, name: &PluginName, on: bool) -> Option<ConfigChange> {
        let plugin = name.to_string();
        if !on {
            return Some(ConfigChange::PluginOff { plugin });
        }
        let listed = self.listed.as_ref()?;
        let asks = listed.iter().find(|listed| listed.name == *name)?;
        let asks = asks.asks.as_ref().ok()?;
        let allow = asks.iter().map(|&asked| spelled(asked).to_owned());
        Some(ConfigChange::PluginOn {
            plugin,
            allow: allow.collect(),
        })
    }
}

#[cfg(test)]
mod tests;
