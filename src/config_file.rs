// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pothi's config file (D44): `~/.config/pothi/config.toml`, the one place
//! the user's settings live, read at start and written when a setting is
//! changed in the settings screen (D73).

use crate::config_change::{ConfigChange, changed};
use crate::editor_settings::EditorSettings;
use crate::file_tree_settings::FileTreeSettings;
use crate::idle_lock::EncryptedVaultSettings;
use crate::plugin_settings::PluginSettings;
use crate::template_settings::{DailyNoteSettings, TemplateSettings};
use pothi_keymap::KeymapSettings;
use serde::Deserialize;
use std::io;
use std::path::{Path, PathBuf};

/// The settings in the config file. Every section is optional, and
/// sections Pothi doesn't know are passed over, so a file written for a
/// later Pothi still reads.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub(crate) struct Config {
    /// The `[keymap]` section: the preset and the user's shortcuts.
    pub(crate) keymap: KeymapSettings,
    /// The `[encrypted_vaults]` section: when a vault left alone locks.
    pub(crate) encrypted_vaults: EncryptedVaultSettings,
    /// The `[editor]` section: how the note is drawn.
    pub(crate) editor: EditorSettings,
    /// The `[daily_notes]` section: where a day's note lives and what it
    /// starts from (D94).
    pub(crate) daily_notes: DailyNoteSettings,
    /// The `[templates]` section: where templates are kept (D94).
    pub(crate) templates: TemplateSettings,
    /// The `[plugins]` section: the plugins turned on and what each may
    /// do (D101).
    pub(crate) plugins: PluginSettings,
    /// The `[file_tree]` section: the order the file tree shows files in
    /// (D107).
    pub(crate) file_tree: FileTreeSettings,
}

/// The config file's place: `pothi/config.toml` in the user's config folder
/// (`$XDG_CONFIG_HOME`, by default `~/.config`); `None` when the platform
/// has no config folder.
pub(crate) fn path() -> Option<PathBuf> {
    dirs::config_dir().map(|folder| folder.join("pothi").join("config.toml"))
}

/// Reads the config file at `path`. With no file the settings are the
/// defaults; a file that can't be read or doesn't parse leaves the defaults
/// too, with the reason to tell the user.
pub(crate) fn load(path: Option<&Path>) -> (Config, Option<String>) {
    let Some(path) = path else {
        return (Config::default(), None);
    };
    let read = std::fs::read_to_string(path).and_then(|text| {
        toml::from_str(&text).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
    });
    match read {
        Ok(config) => (config, None),
        Err(error) if error.kind() == io::ErrorKind::NotFound => (Config::default(), None),
        Err(error) => (
            Config::default(),
            Some(format!("{}: {error}", path.display())),
        ),
    }
}

/// Makes `change` in the config file at `path`, keeping all else in the
/// file as it is written, and gives the settings the file then holds. The
/// file is read as it is on disk at the call, so what the user wrote by
/// hand since Pothi started is kept; a missing file, and its folder, are
/// made. The new text takes the file's place whole, by a rename.
///
/// # Errors
///
/// When the file can't be read or written, or does not parse: nothing is
/// written then, and the reason is for the user, who mends the file.
pub(crate) fn change(path: &Path, change: &ConfigChange) -> Result<Config, String> {
    let told = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(told(&error)),
    };
    let text = changed(&text, change).map_err(|error| told(&error))?;
    // What is written must read back, or the next start would lose every
    // setting to one bad value.
    let config = toml::from_str(&text).map_err(|error| told(&error))?;
    write(path, &text).map_err(|error| told(&error))?;
    Ok(config)
}

/// Puts `text` in the file at `path` whole: written beside it first, then
/// renamed over it, so a crash leaves the old file or the new one.
fn write(path: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let beside = path.with_extension("toml.pothi-tmp");
    std::fs::write(&beside, text)?;
    std::fs::rename(&beside, path)
}

#[cfg(test)]
mod tests;
