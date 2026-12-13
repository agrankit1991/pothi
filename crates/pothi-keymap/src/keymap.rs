// SPDX-License-Identifier: MIT OR Apache-2.0

//! Keymaps: which command each chord runs, built from layers of bindings
//! (a preset, then the user's own), the later layers winning.

use crate::Chord;
use std::collections::{BTreeMap, HashMap};

/// One layer of a keymap: for each command it names, the chords that run
/// it. A command named with no chords is taken off every chord by the
/// layer, so a user can remove a preset's shortcut.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bindings {
    commands: BTreeMap<String, Vec<Chord>>,
}

impl Bindings {
    /// Gives `command` exactly `chords` in this layer, replacing any it
    /// had here.
    pub fn bind(&mut self, command: impl Into<String>, chords: Vec<Chord>) {
        self.commands.insert(command.into(), chords);
    }

    /// Each command the layer names, by id, with its chords.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &[Chord])> {
        self.commands
            .iter()
            .map(|(command, chords)| (command.as_str(), chords.as_slice()))
    }
}

/// A chord two commands claimed: it runs `kept`, and `dropped` loses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    /// The chord.
    pub chord: Chord,
    /// The command the chord runs.
    pub kept: String,
    /// The command that lost the chord.
    pub dropped: String,
}

/// The shortcuts in force: which command each chord runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Keymap {
    commands: HashMap<Chord, String>,
}

impl Keymap {
    /// Combines `layers`, first to last. A layer that names a command
    /// replaces the chords earlier layers gave it. A chord claimed by two
    /// commands runs the one whose chords come from the later layer, or
    /// within one layer the first by id; each chord lost that way comes
    /// back as a [`Conflict`].
    #[must_use]
    pub fn new(layers: &[&Bindings]) -> (Self, Vec<Conflict>) {
        // For each command, its chords and the layer they come from.
        let mut chosen: BTreeMap<&str, (usize, &[Chord])> = BTreeMap::new();
        for (depth, layer) in layers.iter().enumerate() {
            for (command, chords) in layer.iter() {
                chosen.insert(command, (depth, chords));
            }
        }
        let mut claims: Vec<(usize, &str, &[Chord])> = chosen
            .into_iter()
            .map(|(command, (depth, chords))| (depth, command, chords))
            .collect();
        // Later layers claim first; the sort is stable, so ids stay in order.
        claims.sort_by_key(|(depth, ..)| std::cmp::Reverse(*depth));
        let mut commands: HashMap<Chord, String> = HashMap::new();
        let mut conflicts = Vec::new();
        for (_, command, chords) in claims {
            for chord in chords {
                match commands.get(chord) {
                    Some(kept) if kept != command => conflicts.push(Conflict {
                        chord: *chord,
                        kept: kept.clone(),
                        dropped: command.to_owned(),
                    }),
                    Some(_) => {}
                    None => {
                        commands.insert(*chord, command.to_owned());
                    }
                }
            }
        }
        (Self { commands }, conflicts)
    }

    /// The command `chord` runs, by id.
    #[must_use]
    pub fn command(&self, chord: &Chord) -> Option<&str> {
        self.commands.get(chord).map(String::as_str)
    }

    /// The chords that run `command`, in a stable order, for showing a
    /// command's shortcut beside it.
    #[must_use]
    pub fn chords(&self, command: &str) -> Vec<Chord> {
        let mut chords: Vec<Chord> = self
            .commands
            .iter()
            .filter_map(|(chord, each)| (each == command).then_some(*chord))
            .collect();
        chords.sort();
        chords
    }

    /// Every chord with the command it runs, in no particular order.
    pub fn iter(&self) -> impl Iterator<Item = (&Chord, &str)> {
        self.commands
            .iter()
            .map(|(chord, command)| (chord, command.as_str()))
    }
}

#[cfg(test)]
mod tests;
