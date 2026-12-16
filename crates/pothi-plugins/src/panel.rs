// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a plugin contributes to Pothi's window, as data (D7): commands,
//! and a panel of rows. All of it passed the bounds of `bounds.rs`.

use pothi_vault::VaultPath;

/// A command a plugin offers, for the command palette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// What the plugin is called with to run it. Opaque to Pothi and never
    /// shown.
    pub id: String,
    /// The name the user reads: one line, of bounded length.
    pub name: String,
}

/// A line of a note a plugin asks Pothi to go to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// The note.
    pub note: VaultPath,
    /// The line, from 0.
    pub line: u32,
}

/// One row of a plugin's panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// What the plugin is called with when the row or its checkbox is
    /// pressed. Opaque to Pothi and never shown.
    pub id: String,
    /// The row's text: one line, of bounded length.
    pub text: String,
    /// A smaller line under the text, bounded alike.
    pub caption: Option<String>,
    /// Whether the row has a checkbox, and whether it is ticked.
    pub checked: Option<bool>,
}

/// What a plugin's section of the Context panel shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Panel {
    /// The section's title: one line, of bounded length.
    pub title: String,
    /// The rows, top to bottom, at most [`crate::ROWS_SHOWN`].
    pub rows: Vec<Row>,
    /// How many rows the plugin gave that are not among `rows`: those
    /// past the bound, and those whose id Pothi could not hand back.
    pub rows_left_out: usize,
}
