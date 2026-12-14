// SPDX-License-Identifier: MIT OR Apache-2.0

//! The shortcuts menus show beside their entries (D72): the keymap as the
//! toolkit's key binds, each leading to the command it runs. The toolkit
//! only draws them; the key presses themselves go through the keymap.

use crate::app_command::Command;
use cosmic::iced::keyboard::Modifiers;
use cosmic::widget::menu::KeyBind;
use cosmic::widget::menu::key_bind::Modifier;
use pothi_keymap::{Chord, Keymap};
use std::collections::HashMap;

/// Every chord of `keymap` that runs a command of Pothi's, as the key bind
/// a menu draws beside that command's entry.
pub(crate) fn key_binds(keymap: &Keymap) -> HashMap<KeyBind, Command> {
    keymap
        .iter()
        .filter_map(|(chord, id)| Some((key_bind(chord), Command::from_id(id)?)))
        .collect()
}

/// `chord` as the toolkit writes shortcuts, its modifiers in the order
/// chords are written: Ctrl, Alt, Shift, Super.
fn key_bind(chord: &Chord) -> KeyBind {
    let held = chord.modifiers();
    let modifiers = [
        (Modifiers::CTRL, Modifier::Ctrl),
        (Modifiers::ALT, Modifier::Alt),
        (Modifiers::SHIFT, Modifier::Shift),
        (Modifiers::LOGO, Modifier::Super),
    ]
    .into_iter()
    .filter_map(|(flag, modifier)| held.contains(flag).then_some(modifier))
    .collect();
    KeyBind {
        modifiers,
        key: chord.key(),
    }
}

#[cfg(test)]
mod tests;
