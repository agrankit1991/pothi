// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `[keymap]` section of Pothi's config file (D44) and the presets it
//! chooses from: how a keymap is described, and how it is built, with
//! every problem in the description reported.

use crate::{Bindings, Chord, ChordError, Conflict, Keymap};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt;

/// The preset a keymap starts from unless the config names another.
pub const DEFAULT_PRESET: &str = "pothi";

/// The presets Pothi ships, by name, as the text of their files.
const PRESETS: [(&str, &str); 1] = [(DEFAULT_PRESET, include_str!("../presets/pothi.toml"))];

/// The `[keymap]` section of `config.toml`: the preset to start from, and
/// the user's own bindings over it, each command id with the chords that
/// run it (an empty list takes the command off every chord).
///
/// ```toml
/// [keymap]
/// preset = "pothi"
///
/// [keymap.commands]
/// "note.save" = ["Ctrl+S", "Ctrl+Shift+S"]
/// "editor.redo" = []
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct KeymapSettings {
    /// The preset's name.
    pub preset: String,
    /// The user's bindings, by command id; chords as text.
    pub commands: BTreeMap<String, Vec<String>>,
}

impl Default for KeymapSettings {
    fn default() -> Self {
        Self {
            preset: DEFAULT_PRESET.to_owned(),
            commands: BTreeMap::new(),
        }
    }
}

/// A preset file: its bindings, in the same form as the config's.
#[derive(Deserialize)]
struct PresetFile {
    commands: BTreeMap<String, Vec<String>>,
}

/// Something in a keymap's description that was set aside, so the user
/// can be told and the rest still applies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// No preset has this name; the default preset is used.
    UnknownPreset(String),
    /// A preset file doesn't read as one. A defect in Pothi, caught by its
    /// tests.
    UnreadablePreset {
        /// The preset's name.
        preset: String,
        /// Why it doesn't read.
        reason: String,
    },
    /// No command has this id; its bindings are left out.
    UnknownCommand(String),
    /// A chord's text doesn't read as a chord; that chord is left out.
    UnreadableChord {
        /// The command it was given to.
        command: String,
        /// The text.
        text: String,
        /// Why it doesn't read.
        error: ChordError,
    },
    /// A chord is a plain key, which stays fixed; it is left out.
    NotAShortcut {
        /// The command it was given to.
        command: String,
        /// The chord.
        chord: Chord,
    },
    /// Two commands claimed one chord.
    Conflict(Conflict),
}

impl fmt::Display for Problem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownPreset(preset) => {
                write!(
                    formatter,
                    "there is no keymap preset {preset:?}; using {DEFAULT_PRESET:?}"
                )
            }
            Self::UnreadablePreset { preset, reason } => {
                write!(
                    formatter,
                    "the keymap preset {preset:?} doesn't read: {reason}"
                )
            }
            Self::UnknownCommand(command) => {
                write!(formatter, "there is no command {command:?}")
            }
            Self::UnreadableChord {
                command,
                text,
                error,
            } => {
                write!(
                    formatter,
                    "{text:?} for {command:?} is not a shortcut: {error}"
                )
            }
            Self::NotAShortcut { command, chord } => write!(
                formatter,
                "{chord} for {command:?} is not a shortcut: hold Ctrl, Alt or Super, or use a function key or Tab"
            ),
            Self::Conflict(Conflict {
                chord,
                kept,
                dropped,
            }) => {
                write!(
                    formatter,
                    "{chord} runs {kept:?}, so {dropped:?} doesn't get it"
                )
            }
        }
    }
}

/// Builds the keymap `settings` describe: the preset's bindings, then the
/// user's over them. Only commands `is_known` accepts are bound. Anything
/// set aside comes back as a [`Problem`], and the rest still applies.
pub fn keymap(
    settings: &KeymapSettings,
    is_known: impl Fn(&str) -> bool,
) -> (Keymap, Vec<Problem>) {
    keymap_from(&PRESETS, settings, is_known)
}

/// [`keymap`] with `presets` to choose from, the first being the default.
fn keymap_from(
    presets: &[(&str, &str)],
    settings: &KeymapSettings,
    is_known: impl Fn(&str) -> bool,
) -> (Keymap, Vec<Problem>) {
    let mut problems = Vec::new();
    let preset = presets
        .iter()
        .find(|(name, _)| *name == settings.preset)
        .unwrap_or_else(|| {
            problems.push(Problem::UnknownPreset(settings.preset.clone()));
            &presets[0]
        });
    let preset_commands = match toml::from_str::<PresetFile>(preset.1) {
        Ok(file) => file.commands,
        Err(error) => {
            problems.push(Problem::UnreadablePreset {
                preset: preset.0.to_owned(),
                reason: error.to_string(),
            });
            BTreeMap::new()
        }
    };
    let preset = bindings(&preset_commands, &is_known, &mut problems);
    let user = bindings(&settings.commands, &is_known, &mut problems);
    let (keymap, conflicts) = Keymap::new(&[&preset, &user]);
    problems.extend(conflicts.into_iter().map(Problem::Conflict));
    (keymap, problems)
}

/// The keymap of the default preset alone, for code that has no config,
/// such as tests and examples.
#[must_use]
pub fn default_keymap() -> Keymap {
    keymap(&KeymapSettings::default(), |_| true).0
}

/// The layer `commands` describe, leaving out, as problems, unknown
/// commands and chords that don't read or are not shortcuts.
fn bindings(
    commands: &BTreeMap<String, Vec<String>>,
    is_known: &impl Fn(&str) -> bool,
    problems: &mut Vec<Problem>,
) -> Bindings {
    let mut bindings = Bindings::default();
    for (command, texts) in commands {
        if !is_known(command) {
            problems.push(Problem::UnknownCommand(command.clone()));
            continue;
        }
        let mut chords = Vec::new();
        for text in texts {
            match text.parse::<Chord>() {
                Ok(chord) if chord.is_shortcut() => chords.push(chord),
                Ok(chord) => problems.push(Problem::NotAShortcut {
                    command: command.clone(),
                    chord,
                }),
                Err(error) => problems.push(Problem::UnreadableChord {
                    command: command.clone(),
                    text: text.clone(),
                    error,
                }),
            }
        }
        bindings.bind(command.clone(), chords);
    }
    bindings
}

#[cfg(test)]
mod tests;
