// SPDX-License-Identifier: MIT OR Apache-2.0
//! One setting changed in the config file's text (D73): the settings
//! screen saves into `config.toml` itself, so the file a user edits by
//! hand keeps its comments, its order and every key the change does not
//! name.

use crate::file_tree_settings::spelled;
use pothi_vault::TreeOrder;
use toml_edit::{Array, DocumentMut, Item, Table, TableLike, Value};

/// A change to one setting of the config file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ConfigChange {
    /// `editor.text_size`: the size of the note's text in pixels.
    TextSize(u16),
    /// `encrypted_vaults.lock_after_minutes`: how long an encrypted vault
    /// may be left alone.
    LockAfterMinutes(u32),
    /// The user's own shortcuts for a command, in `[keymap.commands]`: an
    /// empty list takes the command off every chord.
    Shortcuts {
        /// The command's id.
        command: String,
        /// The chords, as text.
        chords: Vec<String>,
    },
    /// The command's entry in `[keymap.commands]` removed, which leaves
    /// the preset's shortcuts for it.
    PresetShortcuts {
        /// The command's id.
        command: String,
    },
    /// The plugin's section, `[plugins.<plugin>]`, with `allow` holding
    /// these permissions: the plugin is turned on and may do what they
    /// name (D104).
    PluginOn {
        /// The plugin's name.
        plugin: String,
        /// The permissions, as the config file spells them.
        allow: Vec<String>,
    },
    /// The plugin's section removed: the plugin is turned off.
    PluginOff {
        /// The plugin's name.
        plugin: String,
    },
    /// `file_tree.order`: the order the file tree shows files in (D107).
    FileTreeOrder(TreeOrder),
}

/// Why a change could not be made in the config file's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ConfigChangeError {
    /// The text is not TOML; the reason names the place.
    Syntax(String),
    /// A section the change lives in holds something other than a table,
    /// such as `keymap = 3`.
    NotATable(String),
}

impl std::fmt::Display for ConfigChangeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Syntax(reason) => write!(formatter, "{reason}"),
            Self::NotATable(name) => write!(formatter, "`{name}` is not a table"),
        }
    }
}

impl std::error::Error for ConfigChangeError {}

/// `text`, the config file as it is, with `change` made and all else as
/// it was written. An empty `text` gives a file holding the one setting.
///
/// # Errors
///
/// When `text` is not TOML, or a section the change lives in is not a
/// table: the file is then left to the user to mend.
pub(crate) fn changed(text: &str, change: &ConfigChange) -> Result<String, ConfigChangeError> {
    let mut document: DocumentMut = text
        .parse()
        .map_err(|error: toml_edit::TomlError| ConfigChangeError::Syntax(error.to_string()))?;
    let root = document.as_table_mut();
    match change {
        ConfigChange::TextSize(size) => {
            set(
                section(root, "editor")?,
                "text_size",
                i64::from(*size).into(),
            );
        }
        ConfigChange::LockAfterMinutes(minutes) => {
            let section = section(root, "encrypted_vaults")?;
            set(section, "lock_after_minutes", i64::from(*minutes).into());
        }
        ConfigChange::Shortcuts { command, chords } => {
            let chords: Array = chords.iter().map(String::as_str).collect();
            let keymap = section(root, "keymap")?;
            set(section(keymap, "commands")?, command, chords.into());
        }
        ConfigChange::PresetShortcuts { command } => {
            // A missing section holds no entry to remove, and is not made.
            if let Some(keymap) = existing(root, "keymap")?
                && let Some(commands) = existing(keymap, "commands")?
            {
                commands.remove(command);
            }
        }
        ConfigChange::PluginOn { plugin, allow } => {
            let allow: Array = allow.iter().map(String::as_str).collect();
            let plugins = section(root, "plugins")?;
            set(section(plugins, plugin)?, "allow", allow.into());
        }
        ConfigChange::PluginOff { plugin } => {
            if let Some(plugins) = existing(root, "plugins")? {
                plugins.remove(plugin);
            }
        }
        ConfigChange::FileTreeOrder(order) => {
            set(section(root, "file_tree")?, "order", spelled(*order).into());
        }
    }
    Ok(document.to_string())
}

/// Gives `key` the value `new` in `table`. A key already there keeps its
/// place and the comments written above and beside it.
fn set(table: &mut dyn TableLike, key: &str, mut new: Value) {
    match table.get_mut(key) {
        Some(item) => {
            if let Some(old) = item.as_value() {
                *new.decor_mut() = old.decor().clone();
            }
            *item = Item::Value(new);
        }
        None => {
            table.insert(key, Item::Value(new));
        }
    }
}

/// The table `name` in `parent`, made when `parent` has none. A table made
/// here shows its header only once it holds a key of its own, so a new
/// `[keymap.commands]` comes without an empty `[keymap]` above it.
fn section<'a>(
    parent: &'a mut dyn TableLike,
    name: &str,
) -> Result<&'a mut dyn TableLike, ConfigChangeError> {
    if !parent.contains_key(name) {
        let mut table = Table::new();
        table.set_implicit(true);
        parent.insert(name, Item::Table(table));
    }
    existing(parent, name)?.ok_or_else(|| ConfigChangeError::NotATable(name.to_owned()))
}

/// The table `name` in `parent`, if `parent` has that key.
fn existing<'a>(
    parent: &'a mut dyn TableLike,
    name: &str,
) -> Result<Option<&'a mut dyn TableLike>, ConfigChangeError> {
    match parent.get_mut(name) {
        None => Ok(None),
        Some(item) => item
            .as_table_like_mut()
            .map(Some)
            .ok_or_else(|| ConfigChangeError::NotATable(name.to_owned())),
    }
}

#[cfg(test)]
mod tests;
