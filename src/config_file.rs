// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pothi's config file (D44): `~/.config/pothi/config.toml`, the one place
//! the user's settings live, read once at start.

use crate::idle_lock::EncryptedVaultSettings;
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

#[cfg(test)]
mod tests;
