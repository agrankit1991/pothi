// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pothi's keymap (D43): which shortcut runs which command.
//!
//! A shortcut is a [`Chord`], a key pressed with Ctrl, Alt or Super, a
//! function key, or Tab; plain keys (typing, arrows, Enter) are not
//! shortcuts and stay fixed. Commands are named by stable ids such as `editor.undo`. A
//! [`Keymap`] is built from layers of [`Bindings`]: a preset first, then the
//! user's own from the `[keymap]` section of `config.toml` ([`KeymapSettings`],
//! D44), so a preset can be swapped and any shortcut changed or taken away.

mod chord;
mod keymap;
mod settings;

pub use chord::{Chord, ChordError};
pub use keymap::{Bindings, Conflict, Keymap};
pub use settings::{DEFAULT_PRESET, KeymapSettings, Problem, default_keymap, keymap};
