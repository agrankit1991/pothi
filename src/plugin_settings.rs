// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `[plugins]` section of the config file (D101): which plugins the
//! user turned on, and what each may do.

use crate::plugin_name::PluginName;
use pothi_plugins::Permission;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

/// How the config file spells each permission in a plugin's `allow`.
const SPELLED: [(&str, Permission); 2] = [
    ("read-notes", Permission::ReadNotes),
    ("change-notes", Permission::ChangeNotes),
];

/// How the config file spells `permission`.
pub(crate) fn spelled(permission: Permission) -> &'static str {
    let found = SPELLED.iter().find(|(_, spelled)| *spelled == permission);
    found.map_or("", |(word, _)| word)
}

/// One plugin's section, `[plugins.<name>]`. A plugin with a section is
/// turned on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub(crate) struct PluginGrant {
    /// What the plugin may do: `"read-notes"`, `"change-notes"`. Left
    /// out, it may do neither.
    pub(crate) allow: Vec<String>,
}

/// The `[plugins]` section of the config file: a section for each plugin
/// the user turned on, under the plugin's name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub(crate) struct PluginSettings(pub(crate) BTreeMap<String, PluginGrant>);

/// The plugins turned on, each with the permissions granted to it.
pub(crate) type Granted = BTreeMap<PluginName, BTreeSet<Permission>>;

impl PluginSettings {
    /// The plugins the settings turn on with what each is granted, and
    /// what to tell the user about what the settings hold that can't be
    /// used. A section whose name is no plugin's name turns nothing on,
    /// and a word that is no permission grants nothing.
    pub(crate) fn granted(&self) -> (Granted, Vec<String>) {
        let mut granted = Granted::new();
        let mut problems = Vec::new();
        for (section, grant) in &self.0 {
            let Some(name) = PluginName::new(section) else {
                problems.push(format!(
                    "plugins.\"{section}\": a plugin's name holds lowercase letters, digits and hyphens"
                ));
                continue;
            };
            let allowed = granted.entry(name).or_default();
            for word in &grant.allow {
                match SPELLED.iter().find(|(spelled, _)| spelled == word) {
                    Some((_, permission)) => {
                        allowed.insert(*permission);
                    }
                    None => problems.push(format!(
                        "plugins.{section}.allow holds \"{word}\": use \"read-notes\" or \"change-notes\""
                    )),
                }
            }
        }
        (granted, problems)
    }
}

#[cfg(test)]
mod tests;
