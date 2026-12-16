// SPDX-License-Identifier: MIT OR Apache-2.0

//! The name a plugin goes by.

use std::fmt;

/// A plugin's name (D101): the name of its file in the plugins folder
/// without `.wasm`, and the name of its section in the config file. It
/// holds lowercase letters, digits and hyphens only and starts with a
/// letter or a digit, so a name read from the config file is a file's
/// name and never a path.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct PluginName(String);

impl PluginName {
    /// The most bytes a name may have.
    pub(crate) const MAX_BYTES: usize = 64;

    /// The plugin name `name` spells; `None` when it is no such name.
    pub(crate) fn new(name: &str) -> Option<Self> {
        let is_plain = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
        let starts_plain = name.bytes().next().is_some_and(is_plain);
        let is_spelled = name.bytes().all(|byte| is_plain(byte) || byte == b'-');
        (starts_plain && is_spelled && name.len() <= Self::MAX_BYTES).then(|| Self(name.to_owned()))
    }

    /// The name as written.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    /// The name of the plugin's file in the plugins folder.
    pub(crate) fn file_name(&self) -> String {
        format!("{}.wasm", self.0)
    }
}

impl fmt::Display for PluginName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests;
