// SPDX-License-Identifier: MIT OR Apache-2.0
//! The settings screen (D73): what it lists, which command is waiting for
//! its new shortcut, and the change to the config file each click or key
//! press asks for. The app draws it and writes the change.

use crate::app_command::{AppCommand, Command};
use crate::command_names;
use crate::config_change::ConfigChange;
use crate::config_file::Config;
use crate::editor_settings::TEXT_SIZES;
use crate::fl;
use pothi_editor::EditorCommand;
use pothi_keymap::{Chord, Keymap};

/// The minutes the screen offers for locking an encrypted vault left
/// alone; a value from the config file joins them while it is in use.
const LOCK_CHOICES: [u32; 7] = [1, 5, 10, 15, 30, 60, 120];

/// Something done in the settings screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettingsEvent {
    /// The note's text is to be this many pixels.
    TextSize(u16),
    /// The idle lock is to wait the minutes at this place in
    /// [`lock_choices`].
    LockAfter(usize),
    /// The next shortcut pressed is to run this command.
    Record(Command),
    /// No shortcut is waited for any more.
    StopRecording,
    /// This command is to run on no shortcut.
    Unbind(Command),
    /// This command is to run on the preset's shortcuts again.
    UsePreset(Command),
    /// The notice was read and may go.
    DismissNotice,
}

/// What the screen tells under its settings after something was not done
/// as asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SettingsNotice {
    /// The pressed key can't be a shortcut.
    NotAShortcut(Chord),
    /// The pressed shortcut runs another command.
    Taken {
        /// The shortcut.
        chord: Chord,
        /// The command it runs.
        by: Command,
    },
    /// The config file could not be changed; the reason names the file.
    NotSaved(String),
    /// The change is saved, and the settings then hold something that
    /// can't be used, such as a shortcut two commands claim.
    SetAside(String),
    /// There is no config folder to save into.
    NoFile,
}

impl SettingsNotice {
    /// The notice as the screen words it.
    pub(crate) fn text(&self) -> String {
        match self {
            Self::NotAShortcut(chord) => {
                fl!("settings-not-a-shortcut", chord = chord.to_string())
            }
            Self::Taken { chord, by } => fl!(
                "settings-taken",
                chord = chord.to_string(),
                command = command_names::name(*by)
            ),
            Self::NotSaved(reason) => fl!("settings-not-saved", reason = reason.as_str()),
            Self::SetAside(problem) => fl!("settings-set-aside", problem = problem.as_str()),
            Self::NoFile => fl!("settings-no-file"),
        }
    }
}

/// The settings screen while it shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SettingsScreen {
    /// The command the next shortcut pressed will run.
    recording: Option<Command>,
    /// What to tell about the last thing asked for.
    notice: Option<SettingsNotice>,
}

impl SettingsScreen {
    /// The command waiting for its new shortcut. While there is one, key
    /// presses belong to the screen: the app hands them to
    /// [`pressed`](Self::pressed) and runs no command for them.
    pub(crate) fn recording(&self) -> Option<Command> {
        self.recording
    }

    /// What to tell about the last thing asked for.
    pub(crate) fn notice(&self) -> Option<&SettingsNotice> {
        self.notice.as_ref()
    }

    /// Takes in `event`, with `lock_minutes` the idle lock's minutes in
    /// use, and gives the change to make in the config file, if the event
    /// asks for one.
    pub(crate) fn follow(
        &mut self,
        event: SettingsEvent,
        lock_minutes: u32,
    ) -> Option<ConfigChange> {
        self.notice = None;
        match event {
            SettingsEvent::TextSize(size) => {
                let size = size.clamp(*TEXT_SIZES.start(), *TEXT_SIZES.end());
                Some(ConfigChange::TextSize(size))
            }
            SettingsEvent::LockAfter(index) => lock_choices(lock_minutes)
                .get(index)
                .map(|minutes| ConfigChange::LockAfterMinutes(*minutes)),
            SettingsEvent::Record(command) => {
                self.recording = Some(command);
                None
            }
            SettingsEvent::StopRecording => {
                self.recording = None;
                None
            }
            SettingsEvent::DismissNotice => None,
            SettingsEvent::Unbind(command) => {
                self.recording = None;
                Some(ConfigChange::Shortcuts {
                    command: command.id().to_owned(),
                    chords: Vec::new(),
                })
            }
            SettingsEvent::UsePreset(command) => {
                self.recording = None;
                Some(ConfigChange::PresetShortcuts {
                    command: command.id().to_owned(),
                })
            }
        }
    }

    /// Takes in a key press made while a command waits for its shortcut:
    /// Escape stops the wait; a shortcut no other command runs becomes the
    /// waiting command's only one, as the change to make in the config
    /// file; any other press is told in the notice and the wait goes on.
    /// Without a waiting command nothing happens.
    pub(crate) fn pressed(&mut self, chord: Chord, keymap: &Keymap) -> Option<ConfigChange> {
        let command = self.recording?;
        self.notice = None;
        if is_escape(chord) {
            self.recording = None;
            return None;
        }
        if !chord.is_shortcut() {
            self.notice = Some(SettingsNotice::NotAShortcut(chord));
            return None;
        }
        match keymap.command(&chord).and_then(Command::from_id) {
            Some(by) if by == command => {
                self.recording = None;
                None
            }
            Some(by) => {
                self.notice = Some(SettingsNotice::Taken { chord, by });
                None
            }
            None => {
                self.recording = None;
                Some(ConfigChange::Shortcuts {
                    command: command.id().to_owned(),
                    chords: vec![chord.to_string()],
                })
            }
        }
    }

    /// Takes in how a change to the config file went: `Ok` with what the
    /// settings then hold that can't be used, or why nothing was saved.
    pub(crate) fn changed(&mut self, outcome: Result<Vec<String>, SettingsNotice>) {
        self.notice = match outcome {
            Ok(problems) => problems.into_iter().next().map(SettingsNotice::SetAside),
            Err(notice) => Some(notice),
        };
    }
}

/// Whether `chord` is Escape pressed alone.
fn is_escape(chord: Chord) -> bool {
    "Escape".parse() == Ok(chord)
}

/// The minutes offered for the idle lock when `in_use` is the setting in
/// use: the usual choices, and `in_use` among them, in rising order.
pub(crate) fn lock_choices(in_use: u32) -> Vec<u32> {
    let mut choices = LOCK_CHOICES.to_vec();
    if let Err(place) = choices.binary_search(&in_use) {
        choices.insert(place, in_use);
    }
    choices
}

/// A command with its shortcuts, as one row of the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShortcutRow {
    /// The command.
    pub(crate) command: Command,
    /// The command's name.
    pub(crate) name: String,
    /// The shortcuts that run it, as config files write them; empty when
    /// none does.
    pub(crate) chords: Vec<String>,
    /// The config file names this command, so its shortcuts are the
    /// user's and going back to the preset's would change something.
    pub(crate) is_users: bool,
}

/// Rows of commands under one heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShortcutGroup {
    /// The heading.
    pub(crate) title: String,
    /// The commands, in the order menus list them.
    pub(crate) rows: Vec<ShortcutRow>,
}

/// Every command of Pothi's with the shortcuts `keymap` gives it, in
/// three groups: the app's, the editor's, and the editor's for tables.
/// `config` tells which commands the user has given shortcuts of their
/// own.
pub(crate) fn shortcut_groups(keymap: &Keymap, config: &Config) -> Vec<ShortcutGroup> {
    let row = |command: Command| ShortcutRow {
        command,
        name: command_names::name(command),
        chords: keymap
            .chords(command.id())
            .iter()
            .map(ToString::to_string)
            .collect(),
        is_users: config.keymap.commands.contains_key(command.id()),
    };
    let is_for_tables = |command: &EditorCommand| {
        matches!(
            command,
            EditorCommand::Table(_) | EditorCommand::ShowTableSource
        )
    };
    let editor = |for_tables: bool| -> Vec<ShortcutRow> {
        EditorCommand::ALL
            .into_iter()
            .filter(|command| is_for_tables(command) == for_tables)
            .map(|command| row(Command::Editor(command)))
            .collect()
    };
    vec![
        ShortcutGroup {
            title: fl!("settings-shortcuts-app"),
            rows: AppCommand::ALL
                .into_iter()
                .map(|command| row(Command::App(command)))
                .collect(),
        },
        ShortcutGroup {
            title: fl!("settings-shortcuts-editing"),
            rows: editor(false),
        },
        ShortcutGroup {
            title: fl!("settings-shortcuts-tables"),
            rows: editor(true),
        },
    ]
}

#[cfg(test)]
mod tests;
