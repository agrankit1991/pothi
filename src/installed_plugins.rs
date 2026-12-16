// SPDX-License-Identifier: MIT OR Apache-2.0

//! The plugins there are to turn on: those that ship inside Pothi (D103)
//! and those in the user's plugins folder (D99).

use crate::bundled_plugins;
use crate::fl;
use crate::plugin_folder::{self, Unread};
use crate::plugin_name::PluginName;
use pothi_plugins::{LoadError, Plugin, Sandbox};
use std::borrow::Cow;
use std::path::{Path, PathBuf};

/// Why a plugin cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Unusable {
    /// Its file was not read.
    Unread(Unread),
    /// Its file holds no Pothi plugin.
    NotAPlugin,
    /// It asks for something Pothi does not offer, named here.
    AsksForUnknown(String),
}

impl Unusable {
    /// The reason as the user reads it after a colon, for the plugin
    /// `name`.
    pub(crate) fn reason(&self, name: &PluginName) -> String {
        match self {
            Self::Unread(Unread::Missing) => {
                fl!("plugin-reason-missing", file = name.file_name())
            }
            Self::Unread(_) => fl!("plugin-reason-unread"),
            Self::NotAPlugin => fl!("plugin-reason-not-a-plugin"),
            Self::AsksForUnknown(asked) => {
                fl!("plugin-reason-asks-unknown", asked = asked.as_str())
            }
        }
    }
}

/// Where plugins come from: Pothi's binary, and the user's plugins
/// folder when the platform has one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct InstalledPlugins {
    /// The user's plugins folder.
    folder: Option<PathBuf>,
}

impl InstalledPlugins {
    /// The plugins inside Pothi and those of `folder`.
    pub(crate) fn new(folder: Option<PathBuf>) -> Self {
        Self { folder }
    }

    /// The user's plugins folder, if the platform has one.
    pub(crate) fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    /// The name of every plugin there is, each once: those inside Pothi,
    /// then those of the folder.
    pub(crate) fn names(&self) -> Vec<PluginName> {
        let mut names = bundled_plugins::names();
        let in_folder = self.folder().map(plugin_folder::names);
        for name in in_folder.unwrap_or_default() {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }

    /// The component of the plugin `name`. A plugin that ships inside
    /// Pothi is never read from the folder, so a file put there under
    /// its name does not take its place.
    ///
    /// # Errors
    ///
    /// [`Unread`] when no plugin inside Pothi has the name and the
    /// folder's file is missing or cannot be read.
    pub(crate) fn component(&self, name: &PluginName) -> Result<Cow<'static, [u8]>, Unread> {
        if let Some(bundled) = bundled_plugins::component(name) {
            return Ok(Cow::Borrowed(bundled));
        }
        let folder = self.folder.as_deref().ok_or(Unread::Missing)?;
        plugin_folder::read(folder, name).map(Cow::Owned)
    }

    /// The plugin `name`, compiled by `sandbox` and not yet running.
    /// Compiling takes a while: background work calls it.
    ///
    /// # Errors
    ///
    /// [`Unusable`] when the plugin's file is not read, holds no plugin
    /// or asks for something Pothi does not offer.
    pub(crate) fn load(&self, sandbox: &Sandbox, name: &PluginName) -> Result<Plugin, Unusable> {
        let component = self.component(name).map_err(Unusable::Unread)?;
        sandbox.load(&component).map_err(|error| match error {
            LoadError::NotAPlugin(_) => Unusable::NotAPlugin,
            LoadError::AsksForUnknown(asked) => Unusable::AsksForUnknown(asked),
        })
    }
}

#[cfg(test)]
mod tests;
