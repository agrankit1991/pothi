// SPDX-License-Identifier: MIT OR Apache-2.0

//! The menu bar's menus (D72): File, Edit, View, Vault and Help, each
//! entry a command of Pothi's, greyed out where it does not apply now.
//! The app turns them into the toolkit's menu bar; what the menus offer
//! is decided, and tested, here.

use crate::app_command::{AppCommand, Command};
use crate::editor_menu;
use crate::fl;
use crate::menu_entry::MenuEntry;
use pothi_editor::{Document, EditorCommand};
use pothi_vault::TreeOrder;

/// One menu of the menu bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Menu {
    /// The menu's name in the bar.
    pub(crate) label: String,
    /// What the menu offers, top to bottom.
    pub(crate) entries: Vec<MenuEntry<Command>>,
}

/// What the menus need to know of the app to tell which entries apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one independent fact about the app's state"
)]
pub(crate) struct MenuState {
    /// A vault is open.
    pub(crate) has_vault: bool,
    /// The open vault is an encrypted one.
    pub(crate) has_encrypted_vault: bool,
    /// An import may start: a vault is open and no import runs.
    pub(crate) can_import: bool,
    /// An export may start: a vault is open and no export runs.
    pub(crate) can_export: bool,
    /// The open note has changes to save.
    pub(crate) can_save: bool,
    /// There is a note to go back to.
    pub(crate) can_go_back: bool,
    /// There is a note to go forward to.
    pub(crate) can_go_forward: bool,
    /// How many notes are open in tabs (D91).
    pub(crate) open_tabs: usize,
    /// The window is split, a second note showing beside the open one
    /// (D96).
    pub(crate) is_split: bool,
    /// The file tree shows.
    pub(crate) shows_file_tree: bool,
    /// The Context panel shows.
    pub(crate) shows_context_panel: bool,
    /// The order the file tree shows files in (D107).
    pub(crate) tree_order: TreeOrder,
}

/// The menu bar's menus for the app in `state` with `document` in the
/// editor.
pub(crate) fn menus(state: MenuState, document: &Document) -> Vec<Menu> {
    vec![
        Menu {
            label: fl!("menu-file"),
            entries: file(state),
        },
        Menu {
            label: fl!("menu-edit"),
            entries: edit(state, document),
        },
        Menu {
            label: fl!("menu-view"),
            entries: view(state),
        },
        Menu {
            label: fl!("menu-vault"),
            entries: vault(state),
        },
        Menu {
            label: fl!("menu-help"),
            entries: vec![app(fl!("about"), AppCommand::ShowAbout, true)],
        },
    ]
}

/// An entry that runs an app command when `applies`.
fn app(label: String, command: AppCommand, applies: bool) -> MenuEntry<Command> {
    MenuEntry::command(label, Command::App(command), applies)
}

/// An entry that runs an editor command when `applies`.
fn editor(label: String, command: EditorCommand, applies: bool) -> MenuEntry<Command> {
    MenuEntry::command(label, Command::Editor(command), applies)
}

/// The orders the file tree can show files in (D107), the one `in_force`
/// ticked.
fn tree_orders(in_force: TreeOrder) -> Vec<MenuEntry<Command>> {
    TreeOrder::ALL
        .into_iter()
        .map(|order| {
            let label = match order {
                TreeOrder::AToZ => fl!("tree-order-a-to-z"),
                TreeOrder::ZToA => fl!("tree-order-z-to-a"),
                TreeOrder::NewestFirst => fl!("tree-order-newest-first"),
                TreeOrder::OldestFirst => fl!("tree-order-oldest-first"),
            };
            let command = Command::App(AppCommand::SortFileTree(order));
            MenuEntry::setting(label, command, order == in_force)
        })
        .collect()
}

/// The File menu: notes and folders made, a folder opened as the vault,
/// files brought in, the note saved, the settings, Pothi closed.
fn file(state: MenuState) -> Vec<MenuEntry<Command>> {
    vec![
        app(fl!("new-note"), AppCommand::NewNote, state.has_vault),
        app(fl!("new-folder"), AppCommand::NewFolder, state.has_vault),
        app(
            fl!("open-daily-note"),
            AppCommand::OpenDailyNote,
            state.has_vault,
        ),
        app(
            fl!("insert-template-menu"),
            AppCommand::InsertTemplate,
            state.has_vault,
        ),
        MenuEntry::Divider,
        app(fl!("open-folder-menu"), AppCommand::OpenVault, true),
        MenuEntry::Divider,
        app(
            fl!("import-files-menu"),
            AppCommand::ImportFiles,
            state.can_import,
        ),
        app(
            fl!("import-folder-menu"),
            AppCommand::ImportFolder,
            state.can_import,
        ),
        MenuEntry::Divider,
        app(fl!("save"), AppCommand::SaveNote, state.can_save),
        MenuEntry::Divider,
        app(fl!("settings"), AppCommand::OpenSettings, true),
        app(fl!("quit"), AppCommand::Quit, true),
    ]
}

/// The Edit menu: undo and redo, the search in the open note and across
/// the vault, then the editor's menu.
fn edit(state: MenuState, document: &Document) -> Vec<MenuEntry<Command>> {
    let mut entries = vec![
        editor(fl!("undo"), EditorCommand::Undo, document.can_undo()),
        editor(fl!("redo"), EditorCommand::Redo, document.can_redo()),
        MenuEntry::Divider,
        app(fl!("find-in-note-menu"), AppCommand::FindInNote, true),
        app(fl!("replace-in-note-menu"), AppCommand::ReplaceInNote, true),
        app(fl!("find-next"), AppCommand::FindNext, true),
        app(fl!("find-previous"), AppCommand::FindPrevious, true),
        app(
            fl!("find-in-vault-menu"),
            AppCommand::FindInVault,
            state.has_vault,
        ),
        app(
            fl!("replace-in-vault-menu"),
            AppCommand::ReplaceInVault,
            state.has_vault,
        ),
        MenuEntry::Divider,
    ];
    entries.extend(
        editor_menu::entries(document)
            .into_iter()
            .map(|entry| entry.map(Command::Editor)),
    );
    entries
}

/// The View menu: the panels beside the note, the way between notes, the
/// tabs, and the section under the caret folded away.
fn view(state: MenuState) -> Vec<MenuEntry<Command>> {
    vec![
        MenuEntry::setting(
            fl!("file-tree"),
            Command::App(AppCommand::ToggleFileTree),
            state.shows_file_tree,
        ),
        MenuEntry::setting(
            fl!("context-panel"),
            Command::App(AppCommand::ToggleContextPanel),
            state.shows_context_panel,
        ),
        MenuEntry::group(fl!("sort-files-by"), tree_orders(state.tree_order)),
        MenuEntry::Divider,
        app(fl!("go-back"), AppCommand::GoBack, state.can_go_back),
        app(
            fl!("go-forward"),
            AppCommand::GoForward,
            state.can_go_forward,
        ),
        app(
            fl!("find-note-menu"),
            AppCommand::OpenSwitcher,
            state.has_vault,
        ),
        app(fl!("command-palette-menu"), AppCommand::OpenCommands, true),
        MenuEntry::Divider,
        app(fl!("next-tab"), AppCommand::NextTab, state.open_tabs > 1),
        app(
            fl!("previous-tab"),
            AppCommand::PreviousTab,
            state.open_tabs > 1,
        ),
        app(fl!("close-tab"), AppCommand::CloseTab, state.open_tabs > 0),
        MenuEntry::setting(
            fl!("toggle-split"),
            Command::App(AppCommand::ToggleSplit),
            state.is_split,
        ),
        app(
            fl!("focus-other-pane"),
            AppCommand::FocusOtherPane,
            state.is_split,
        ),
        MenuEntry::Divider,
        editor(fl!("toggle-fold"), EditorCommand::ToggleFold, true),
    ]
}

/// The Vault menu: what is done to a vault as a whole.
fn vault(state: MenuState) -> Vec<MenuEntry<Command>> {
    vec![
        app(
            fl!("new-encrypted-vault-menu"),
            AppCommand::NewEncryptedVault,
            true,
        ),
        app(
            fl!("lock-vault"),
            AppCommand::LockVault,
            state.has_encrypted_vault,
        ),
        app(fl!("encrypt-folder-menu"), AppCommand::EncryptFolder, true),
        app(
            fl!("export-vault-menu"),
            AppCommand::ExportVault,
            state.can_export,
        ),
    ]
}

#[cfg(test)]
mod tests;
