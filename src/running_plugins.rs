// SPDX-License-Identifier: MIT OR Apache-2.0

//! The plugins running for the open vault (D101): starting those the
//! user turned on, the calls the app makes into them, and what each
//! shows.

use crate::fl;
use crate::plugin_folder::{self, Unread};
use crate::plugin_name::PluginName;
use crate::plugin_notes::{PluginNotes, VaultView};
use crate::plugin_settings::{Granted, spelled};
use pothi_plugins::{
    Command, Failure, Limits, LineEdit, LoadError, Panel, Permission, Place, RunningPlugin,
    Sandbox, StartError,
};
use pothi_vault::Vault;
use std::collections::BTreeSet;
use std::fmt;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

/// How many rows of a plugin's panel the Context panel draws; the rest
/// are counted under them.
pub(crate) const ROWS_DRAWN: usize = 200;

/// The title of the Context panel's section for `panel`, the panel of
/// the plugin `name`: the panel's own, or the plugin's name when it gave
/// none.
pub(crate) fn section_title<'a>(name: &'a PluginName, panel: &'a Panel) -> &'a str {
    let title = panel.title.trim();
    if title.is_empty() {
        name.as_str()
    } else {
        title
    }
}

/// How many rows the plugin of `panel` gave that its section does not
/// draw: those past [`ROWS_DRAWN`] and those Pothi left out.
pub(crate) fn rows_not_drawn(panel: &Panel) -> usize {
    panel.rows.len().saturating_sub(ROWS_DRAWN) + panel.rows_left_out
}

/// A running plugin as the app and its background work share it. A call
/// locks it, so calls into one plugin take turns.
#[derive(Clone)]
pub(crate) struct PluginHandle {
    /// The plugin, with its own memory.
    running: Arc<Mutex<RunningPlugin>>,
    /// The vault behind its imports.
    notes: PluginNotes,
}

impl fmt::Debug for PluginHandle {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("PluginHandle(..)")
    }
}

/// What the user did that a plugin is told of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Gesture {
    /// Picked the plugin's command with this id.
    Run(String),
    /// Pressed the row with this id in the plugin's panel.
    Pressed(String),
    /// Pressed the checkbox of the row with this id.
    Toggled(String),
    /// Nothing: the vault changed, and the panel is asked for again.
    Refresh,
}

/// What a plugin answered to a call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Answered {
    /// Where the plugin asks Pothi to go.
    pub(crate) place: Option<Place>,
    /// What its panel shows after the call.
    pub(crate) panel: Option<Panel>,
    /// The edits it asked for, for the app to make.
    pub(crate) edits: Vec<LineEdit>,
}

impl PluginHandle {
    /// Tells the plugin of `gesture` with the vault as `view` holds it,
    /// and asks for its panel again. Blocks until the plugin answers or
    /// is stopped: background work calls it.
    ///
    /// # Errors
    ///
    /// [`Failure`] when the plugin was stopped.
    pub(crate) fn answer(&self, gesture: &Gesture, view: VaultView) -> Result<Answered, Failure> {
        self.notes.show(view);
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        let place = match gesture {
            Gesture::Run(command) => running.run(command)?,
            Gesture::Pressed(row) => running.pressed(row)?,
            Gesture::Toggled(row) => {
                running.toggled(row)?;
                None
            }
            Gesture::Refresh => None,
        };
        let panel = running.panel()?;
        Ok(Answered {
            place,
            panel,
            edits: self.notes.take_asked(),
        })
    }
}

/// A plugin that was started.
#[derive(Debug, Clone)]
pub(crate) struct Started {
    /// The plugin, to call.
    pub(crate) handle: PluginHandle,
    /// The commands it offers.
    pub(crate) commands: Vec<Command>,
    /// What its panel shows.
    pub(crate) panel: Option<Panel>,
}

/// Why a plugin the user turned on was not started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NotStarted {
    /// Its file was not read.
    Unread(Unread),
    /// Its file holds no Pothi plugin.
    NotAPlugin,
    /// It asks for something Pothi does not offer, named here.
    AsksForUnknown(String),
    /// It asks for these permissions, which the settings do not grant.
    NotGranted(BTreeSet<Permission>),
    /// It could not be set up, or stopped before it answered once.
    Failed,
}

impl NotStarted {
    /// What the user is told about the plugin `name`.
    pub(crate) fn told(&self, name: &PluginName) -> String {
        let name = name.as_str();
        match self {
            Self::Unread(Unread::Missing) => {
                fl!("plugin-missing", name = name, file = format!("{name}.wasm"))
            }
            Self::Unread(_) => fl!("plugin-unread", name = name),
            Self::NotAPlugin => fl!("plugin-not-a-plugin", name = name),
            Self::AsksForUnknown(asked) => {
                fl!("plugin-asks-unknown", name = name, asked = asked.as_str())
            }
            Self::NotGranted(missing) => {
                let words: Vec<&str> = missing.iter().map(|&missing| spelled(missing)).collect();
                fl!(
                    "plugin-not-granted",
                    name = name,
                    permissions = words.join(", ")
                )
            }
            Self::Failed => fl!("plugin-failed-start", name = name),
        }
    }
}

/// Starts the plugin `name` from `folder` with the permissions `granted`
/// over the notes of `vault`, seen as `view` holds them, and asks it once
/// for its commands and its panel.
fn start_one(
    sandbox: &Sandbox,
    folder: &Path,
    name: &PluginName,
    granted: &BTreeSet<Permission>,
    vault: &Vault,
    view: VaultView,
) -> Result<Started, NotStarted> {
    let bytes = plugin_folder::read(folder, name).map_err(NotStarted::Unread)?;
    let plugin = sandbox.load(&bytes).map_err(|error| match error {
        LoadError::NotAPlugin(_) => NotStarted::NotAPlugin,
        LoadError::AsksForUnknown(asked) => NotStarted::AsksForUnknown(asked),
    })?;
    let notes = PluginNotes::new(vault.clone());
    notes.show(view);
    let mut running =
        plugin
            .start(granted, Box::new(notes.clone()))
            .map_err(|error| match error {
                StartError::NotGranted(missing) => NotStarted::NotGranted(missing),
                StartError::Failed(_) => NotStarted::Failed,
            })?;
    let commands = running.commands().map_err(|_| NotStarted::Failed)?;
    let panel = running.panel().map_err(|_| NotStarted::Failed)?;
    Ok(Started {
        handle: PluginHandle {
            running: Arc::new(Mutex::new(running)),
            notes,
        },
        commands,
        panel,
    })
}

/// How starting the plugins the user turned on went, plugin by plugin.
pub(crate) type Starts = Vec<(PluginName, Result<Started, NotStarted>)>;

/// Starts every plugin of `granted` from `folder` over the notes of
/// `vault`, seen as `view` holds them. Reads and compiles files: runs
/// off the UI thread. `limits` is what each plugin may take.
pub(crate) fn start(
    folder: &Path,
    granted: &Granted,
    vault: &Vault,
    view: &VaultView,
    limits: Limits,
) -> Starts {
    let sandbox = Sandbox::new(limits);
    granted
        .iter()
        .map(|(name, granted)| {
            let started = sandbox
                .as_ref()
                .map_err(|_| NotStarted::Failed)
                .and_then(|sandbox| start_one(sandbox, folder, name, granted, vault, view.clone()));
            (name.clone(), started)
        })
        .collect()
}

/// A plugin's command as the command palette offers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PluginCommand {
    /// The plugin that offers it.
    pub(crate) plugin: PluginName,
    /// What the plugin is called with to run it.
    pub(crate) id: String,
    /// The name the user reads.
    pub(crate) name: String,
}

/// A plugin's answer as it comes back from background work.
#[derive(Debug, Clone)]
pub(crate) struct Answer {
    /// The plugin that was called.
    pub(crate) plugin: PluginName,
    /// The run of plugins the call was made in ([`RunningPlugins::run`]).
    pub(crate) run: u64,
    /// What it answered, or why it did not.
    pub(crate) outcome: Result<Answered, Failure>,
}

/// What the app does about an [`Answer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// Nothing: the plugin is not running any more, or the answer is from
    /// a vault since closed.
    Stale,
    /// Go to the place, if any, and make the edits.
    Follow(Option<Place>, Vec<LineEdit>),
    /// Tell the user that the plugin stopped; it is not running any more.
    Stopped,
}

/// One plugin among those running: what the app draws of it.
#[derive(Debug, Clone)]
struct Shown {
    /// Its name.
    name: PluginName,
    /// The plugin, to call.
    handle: PluginHandle,
    /// The commands it offers.
    commands: Vec<Command>,
    /// What its panel shows.
    panel: Option<Panel>,
}

/// The plugins running for the open vault. They start when a vault opens
/// and end with it: [`RunningPlugins::forget`] drops them with all they
/// hold of its notes, and an answer that arrives afterwards is told apart
/// by its run and passed over.
#[derive(Debug, Default)]
pub(crate) struct RunningPlugins {
    /// Counts the times the plugins were dropped, to tell late answers.
    run: u64,
    /// The plugins, in the order of their names.
    shown: Vec<Shown>,
    /// The plugins whose section of the Context panel is folded away.
    folded: BTreeSet<PluginName>,
}

impl RunningPlugins {
    /// Drops every plugin: the vault closed or locked.
    pub(crate) fn forget(&mut self) {
        self.run += 1;
        self.shown.clear();
    }

    /// The run answers must carry to be taken in.
    pub(crate) fn run(&self) -> u64 {
        self.run
    }

    /// Takes in the plugins started in the run `run`, and gives those
    /// that were not started with the reason. Plugins started for a vault
    /// since closed are dropped.
    pub(crate) fn started(&mut self, run: u64, starts: Starts) -> Vec<(PluginName, NotStarted)> {
        if run != self.run {
            return Vec::new();
        }
        let mut failed = Vec::new();
        for (name, start) in starts {
            match start {
                Ok(started) => self.shown.push(Shown {
                    name,
                    handle: started.handle,
                    commands: started.commands,
                    panel: started.panel,
                }),
                Err(reason) => failed.push((name, reason)),
            }
        }
        failed
    }

    /// The names of the plugins running.
    pub(crate) fn names(&self) -> Vec<PluginName> {
        self.shown.iter().map(|shown| shown.name.clone()).collect()
    }

    /// The plugin `name`, to call from background work; `None` when it
    /// is not running.
    pub(crate) fn handle(&self, name: &PluginName) -> Option<PluginHandle> {
        let shown = self.shown.iter().find(|shown| shown.name == *name)?;
        Some(shown.handle.clone())
    }

    /// Every command the running plugins offer, each with the name the
    /// palette finds it by.
    pub(crate) fn commands(&self) -> Vec<(PluginCommand, String)> {
        let commands = self.shown.iter().flat_map(|shown| {
            shown.commands.iter().map(|command| PluginCommand {
                plugin: shown.name.clone(),
                id: command.id.clone(),
                name: command.name.clone(),
            })
        });
        commands
            .map(|command| {
                let name = command.name.clone();
                (command, name)
            })
            .collect()
    }

    /// The panels to draw, each with its plugin's name.
    pub(crate) fn panels(&self) -> impl Iterator<Item = (&PluginName, &Panel)> {
        self.shown
            .iter()
            .filter_map(|shown| Some((&shown.name, shown.panel.as_ref()?)))
    }

    /// Folds the section of the plugin `name` away, or opens it again.
    pub(crate) fn toggle_section(&mut self, name: PluginName) {
        if !self.folded.remove(&name) {
            self.folded.insert(name);
        }
    }

    /// Whether the section of the plugin `name` shows its rows.
    pub(crate) fn is_open(&self, name: &PluginName) -> bool {
        !self.folded.contains(name)
    }

    /// Takes in a plugin's answer and says what the app does about it. A
    /// plugin that was stopped is dropped.
    pub(crate) fn answered(&mut self, answer: Answer) -> Outcome {
        let place = self
            .shown
            .iter()
            .position(|shown| shown.name == answer.plugin);
        let Some(place) = place.filter(|_| answer.run == self.run) else {
            return Outcome::Stale;
        };
        if let Ok(answered) = answer.outcome {
            self.shown[place].panel = answered.panel;
            Outcome::Follow(answered.place, answered.edits)
        } else {
            self.shown.remove(place);
            Outcome::Stopped
        }
    }
}

#[cfg(test)]
mod tests;
