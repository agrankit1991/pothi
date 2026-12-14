// SPDX-License-Identifier: MIT OR Apache-2.0
//! The `[editor]` section of the config file: how large the note's text
//! is drawn.

use serde::Deserialize;
use std::ops::RangeInclusive;

/// The size of the note's body text, in pixels, when the config file names
/// none.
pub(crate) const DEFAULT_TEXT_SIZE: u16 = 16;

/// The sizes the config file may ask for: below, text is too small to
/// read; above, a heading no longer fits a narrow window.
pub(crate) const TEXT_SIZES: RangeInclusive<u16> = 10..=32;

/// The `[editor]` section of the config file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub(crate) struct EditorSettings {
    /// The size of the note's body text in pixels, within [`TEXT_SIZES`];
    /// [`DEFAULT_TEXT_SIZE`] when left out. Headings scale from it.
    pub(crate) text_size: Option<i64>,
}

impl EditorSettings {
    /// The text size the settings describe, with what to tell the user
    /// when the setting can't be used and the default stands in.
    pub(crate) fn text_size(&self) -> (u16, Option<String>) {
        let Some(asked) = self.text_size else {
            return (DEFAULT_TEXT_SIZE, None);
        };
        match u16::try_from(asked) {
            Ok(size) if TEXT_SIZES.contains(&size) => (size, None),
            _ => (
                DEFAULT_TEXT_SIZE,
                Some(format!(
                    "editor.text_size is {asked}: use {} to {}",
                    TEXT_SIZES.start(),
                    TEXT_SIZES.end()
                )),
            ),
        }
    }
}

#[cfg(test)]
mod tests;
