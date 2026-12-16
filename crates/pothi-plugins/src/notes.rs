// SPDX-License-Identifier: MIT OR Apache-2.0

//! The vault as a plugin reaches it.

use pothi_vault::VaultPath;

use crate::LineEdit;

/// A task that is not yet done, as a plugin is told of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    /// The note it is in.
    pub note: VaultPath,
    /// Its line in the note, from 0.
    pub line: u32,
    /// What its line holds after the checkbox.
    pub text: String,
}

/// The vault behind the calls a plugin makes (Dependency Inversion: the
/// app stands behind this, so the sandbox knows neither the vault nor the
/// editor). A method is reached only by a plugin whose permission for it
/// was granted, and only with a note's path that passed the vault's own
/// check. Calls arrive on the thread the plugin runs on, one at a time.
pub trait Notes: Send {
    /// Every task of the vault that is not yet done.
    fn open_tasks(&mut self) -> Vec<Task>;

    /// The text of `note`.
    ///
    /// # Errors
    ///
    /// A message for the plugin's author when the note cannot be read. It
    /// reaches the plugin, so it names nothing the plugin did not name.
    fn note_text(&mut self, note: &VaultPath) -> Result<String, String>;

    /// Takes a plugin's request to change one line. The one who stands
    /// behind this checks the edit against the note's text
    /// ([`LineEdit::applied_to`]) and makes the change as Pothi makes its
    /// own: in the editor for the open note, through the vault's checked
    /// write otherwise.
    ///
    /// # Errors
    ///
    /// A message for the plugin's author when the request is not taken,
    /// such as when the line holds other text by now.
    fn replace_on_line(&mut self, edit: LineEdit) -> Result<(), String>;
}
