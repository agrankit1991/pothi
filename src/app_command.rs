// SPDX-License-Identifier: MIT OR Apache-2.0

//! The app's commands (D43): what Pothi does for a shortcut outside the
//! editor, each named by the id keymaps bind it by; and [`Command`], any
//! command of the app's or the editor's.

use pothi_editor::EditorCommand;
use pothi_vault::TreeOrder;

/// Something the app does for a shortcut or a menu's entry. Keymaps name each command by its
/// [`id`](Self::id), so ids stay once shipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AppCommand {
    /// Saves the open note.
    SaveNote,
    /// Asks for a new note's name.
    NewNote,
    /// Asks for a new folder's name.
    NewFolder,
    /// Asks for a folder to open as the vault.
    OpenVault,
    /// Asks for a folder to make a new encrypted vault in (D56).
    NewEncryptedVault,
    /// Locks the encrypted vault that is open (D56).
    LockVault,
    /// Asks for a folder of readable notes to encrypt into a new vault
    /// beside it (D74).
    EncryptFolder,
    /// Asks for notes and images to bring into the vault (D66).
    ImportFiles,
    /// Asks for a folder to bring into the vault (D66).
    ImportFolder,
    /// Asks for a folder to write the whole vault into as plain files
    /// (D75).
    ExportVault,
    /// Opens the quick switcher.
    OpenSwitcher,
    /// Shows or hides the Context panel.
    ToggleContextPanel,
    /// Goes back to the note shown before (D42).
    GoBack,
    /// Goes forward to the note left by going back (D42).
    GoForward,
    /// Shows or hides the file tree.
    ToggleFileTree,
    /// Shows what Pothi is: its version, its license and where it keeps
    /// its files.
    ShowAbout,
    /// Closes Pothi, saving the open note first.
    Quit,
    /// Shows or hides the settings screen (D73).
    OpenSettings,
    /// Shows the bar that looks for text in the open note (D77).
    FindInNote,
    /// Shows that bar with its row for the text to put in (D77).
    ReplaceInNote,
    /// Goes to the next place the open note holds the text looked for.
    FindNext,
    /// Goes to the place before.
    FindPrevious,
    /// Shows the dialog that looks for text in every note of the vault
    /// (D79).
    FindInVault,
    /// Shows that dialog with the part that replaces what it finds
    /// (D86).
    ReplaceInVault,
    /// Closes the tab showing, saving its note first (D91).
    CloseTab,
    /// Goes to the tab after the one showing, round to the first (D91).
    NextTab,
    /// Goes to the tab before the one showing, round to the last (D91).
    PreviousTab,
    /// Shows the command palette: every command, found by its name
    /// (D93).
    OpenCommands,
    /// Opens today's note, creating it from its template when the day
    /// has none yet (D94).
    OpenDailyNote,
    /// Offers the templates, to put one's text into the open note
    /// (D94).
    InsertTemplate,
    /// Splits the window to show another tab's note beside the open
    /// one, or ends the split (D96).
    ToggleSplit,
    /// Goes to the note shown beside the open one in a split (D96).
    FocusOtherPane,
    /// Shows the file tree in this order (D107).
    SortFileTree(TreeOrder),
}

impl AppCommand {
    /// Every app command.
    pub(crate) const ALL: [Self; 36] = [
        Self::SaveNote,
        Self::NewNote,
        Self::NewFolder,
        Self::OpenVault,
        Self::NewEncryptedVault,
        Self::LockVault,
        Self::EncryptFolder,
        Self::ImportFiles,
        Self::ImportFolder,
        Self::ExportVault,
        Self::OpenSwitcher,
        Self::ToggleContextPanel,
        Self::GoBack,
        Self::GoForward,
        Self::ToggleFileTree,
        Self::ShowAbout,
        Self::Quit,
        Self::OpenSettings,
        Self::FindInNote,
        Self::ReplaceInNote,
        Self::FindNext,
        Self::FindPrevious,
        Self::FindInVault,
        Self::ReplaceInVault,
        Self::CloseTab,
        Self::NextTab,
        Self::PreviousTab,
        Self::OpenCommands,
        Self::OpenDailyNote,
        Self::InsertTemplate,
        Self::ToggleSplit,
        Self::FocusOtherPane,
        Self::SortFileTree(TreeOrder::AToZ),
        Self::SortFileTree(TreeOrder::ZToA),
        Self::SortFileTree(TreeOrder::NewestFirst),
        Self::SortFileTree(TreeOrder::OldestFirst),
    ];

    /// The command's id in keymaps, such as `note.save`.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::SaveNote => "note.save",
            Self::NewNote => "note.new",
            Self::NewFolder => "folder.new",
            Self::OpenVault => "vault.open",
            Self::NewEncryptedVault => "vault.new-encrypted",
            Self::LockVault => "vault.lock",
            Self::EncryptFolder => "vault.encrypt-folder",
            Self::ImportFiles => "vault.import-files",
            Self::ImportFolder => "vault.import-folder",
            Self::ExportVault => "vault.export",
            Self::OpenSwitcher => "switcher.open",
            Self::ToggleContextPanel => "context-panel.toggle",
            Self::GoBack => "navigation.back",
            Self::GoForward => "navigation.forward",
            Self::ToggleFileTree => "file-tree.toggle",
            Self::ShowAbout => "app.about",
            Self::Quit => "app.quit",
            Self::OpenSettings => "settings.open",
            Self::FindInNote => "note.find",
            Self::ReplaceInNote => "note.replace",
            Self::FindNext => "note.find-next",
            Self::FindPrevious => "note.find-previous",
            Self::FindInVault => "vault.find",
            Self::ReplaceInVault => "vault.replace",
            Self::CloseTab => "tab.close",
            Self::NextTab => "tab.next",
            Self::PreviousTab => "tab.previous",
            Self::OpenCommands => "commands.open",
            Self::OpenDailyNote => "daily.open",
            Self::InsertTemplate => "template.insert",
            Self::ToggleSplit => "split.toggle",
            Self::FocusOtherPane => "split.focus-other",
            Self::SortFileTree(TreeOrder::AToZ) => "file-tree.sort-a-to-z",
            Self::SortFileTree(TreeOrder::ZToA) => "file-tree.sort-z-to-a",
            Self::SortFileTree(TreeOrder::NewestFirst) => "file-tree.sort-newest-first",
            Self::SortFileTree(TreeOrder::OldestFirst) => "file-tree.sort-oldest-first",
        }
    }

    /// Whether the command belongs to the search in the open note, whose
    /// shortcuts run even from the search bar's fields.
    pub(crate) fn searches_note(self) -> bool {
        matches!(
            self,
            Self::FindInNote | Self::ReplaceInNote | Self::FindNext | Self::FindPrevious
        )
    }

    /// The command a keymap names by `id`.
    pub(crate) fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|command| command.id() == id)
    }
}

/// Any command of Pothi's, the app's or the editor's: what a menu's entry
/// runs and what a keymap binds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Command {
    /// Something the app does.
    App(AppCommand),
    /// Something the editor does to the open note.
    Editor(EditorCommand),
}

impl Command {
    /// The command's id in keymaps, such as `note.save`.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::App(command) => command.id(),
            Self::Editor(command) => command.id(),
        }
    }

    /// The command a keymap names by `id`.
    pub(crate) fn from_id(id: &str) -> Option<Self> {
        AppCommand::from_id(id)
            .map(Self::App)
            .or_else(|| EditorCommand::from_id(id).map(Self::Editor))
    }
}

/// Whether some command of Pothi's, the app's or the editor's, has `id`:
/// the commands a keymap may bind.
pub(crate) fn is_known(id: &str) -> bool {
    Command::from_id(id).is_some()
}

#[cfg(test)]
mod tests;
