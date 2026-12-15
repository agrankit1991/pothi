// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `[daily_notes]` and `[templates]` sections of the config file
//! (D94): where a day's note lives, which note it starts from, and where
//! the notes offered as templates are kept.

use pothi_vault::VaultPath;
use serde::Deserialize;

/// The folder a day's note lives in when the config file names none.
pub(crate) const DEFAULT_DAILY_FOLDER: &str = "daily";

/// The folder templates are kept in when the config file names none.
pub(crate) const DEFAULT_TEMPLATES_FOLDER: &str = "templates";

/// The `[daily_notes]` section of the config file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub(crate) struct DailyNoteSettings {
    /// The folder a day's note lives in, as a path in the vault;
    /// [`DEFAULT_DAILY_FOLDER`] when left out.
    pub(crate) folder: Option<String>,
    /// The note a new day's note starts from, as a path in the vault
    /// such as `templates/daily.md`; left out, a day's note starts
    /// empty.
    pub(crate) template: Option<String>,
}

impl DailyNoteSettings {
    /// The note of the day `date`, given as `2026-12-16`, in the folder
    /// the settings name: `daily/2026-12-16.md`. `None` when `date` is
    /// no name a note can have.
    pub(crate) fn note_of(&self, date: &str) -> Option<VaultPath> {
        VaultPath::new(&format!("{}/{date}.md", self.folder().0)).ok()
    }

    /// The folder the settings describe, with what to tell the user
    /// when the setting is no path in a vault and the default stands in.
    pub(crate) fn folder(&self) -> (&str, Option<String>) {
        folder_of(
            self.folder.as_deref(),
            DEFAULT_DAILY_FOLDER,
            "daily_notes.folder",
        )
    }

    /// The note a new day's note starts from, if the settings name one,
    /// with what to tell the user when the setting is no path in a
    /// vault and no template is used.
    pub(crate) fn template(&self) -> (Option<VaultPath>, Option<String>) {
        let Some(asked) = self.template.as_deref() else {
            return (None, None);
        };
        match VaultPath::new(asked) {
            Ok(note) => (Some(note), None),
            Err(_) => (
                None,
                Some(format!(
                    "daily_notes.template is \"{asked}\": use a note's path in the vault"
                )),
            ),
        }
    }
}

/// The `[templates]` section of the config file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub(crate) struct TemplateSettings {
    /// The folder whose notes are offered as templates, as a path in
    /// the vault; [`DEFAULT_TEMPLATES_FOLDER`] when left out.
    pub(crate) folder: Option<String>,
}

impl TemplateSettings {
    /// The folder the settings describe, with what to tell the user
    /// when the setting is no path in a vault and the default stands in.
    pub(crate) fn folder(&self) -> (&str, Option<String>) {
        folder_of(
            self.folder.as_deref(),
            DEFAULT_TEMPLATES_FOLDER,
            "templates.folder",
        )
    }

    /// Whether `note` is one of the templates: a note in the folder the
    /// settings describe, or in a folder under it.
    pub(crate) fn holds(&self, note: &VaultPath) -> bool {
        VaultPath::new(self.folder().0).is_ok_and(|folder| note.is_within(&folder))
    }
}

/// The folder `asked` names, or `default` with a problem to tell the
/// user when `asked` is no path in a vault; `setting` names the setting
/// there.
fn folder_of<'a>(
    asked: Option<&'a str>,
    default: &'a str,
    setting: &str,
) -> (&'a str, Option<String>) {
    match asked {
        None => (default, None),
        Some(asked) if VaultPath::new(asked).is_ok() => (asked, None),
        Some(asked) => (
            default,
            Some(format!(
                "{setting} is \"{asked}\": use a folder's path in the vault"
            )),
        ),
    }
}

#[cfg(test)]
mod tests;
