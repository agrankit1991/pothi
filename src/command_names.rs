// SPDX-License-Identifier: MIT OR Apache-2.0
//! What each command is called where commands are listed out of their
//! menus, such as the settings screen's shortcuts (D73): a menu's entry
//! can lean on the menu around it ("Left" under "Align column"), a list
//! of every command cannot.

use crate::app_command::{AppCommand, Command};
use crate::fl;
use pothi_editor::{
    CellAlignment, ColumnChange, EditorCommand, Formatting, Markup, RowChange, TableChange,
};
use pothi_vault::TreeOrder;

/// Every command with its name, the app's first: what the command
/// palette lists and looks through (D93).
pub(crate) fn named() -> Vec<(Command, String)> {
    AppCommand::ALL
        .into_iter()
        .map(Command::App)
        .chain(EditorCommand::ALL.into_iter().map(Command::Editor))
        .map(|command| (command, name(command)))
        .collect()
}

/// `command`'s name, understood without a menu around it.
pub(crate) fn name(command: Command) -> String {
    match command {
        Command::App(command) => app(command),
        Command::Editor(command) => editor(command),
    }
}

/// An app command's name.
fn app(command: AppCommand) -> String {
    match command {
        AppCommand::SaveNote => fl!("save"),
        AppCommand::NewNote => fl!("new-note"),
        AppCommand::NewFolder => fl!("new-folder"),
        AppCommand::OpenVault => fl!("open-folder"),
        AppCommand::NewEncryptedVault => fl!("new-encrypted-vault"),
        AppCommand::LockVault => fl!("lock-vault"),
        AppCommand::EncryptFolder => fl!("encrypt-folder"),
        AppCommand::ImportFiles => fl!("import-files"),
        AppCommand::ImportFolder => fl!("import-folder"),
        AppCommand::ExportVault => fl!("export-vault"),
        AppCommand::OpenSwitcher => fl!("find-note"),
        AppCommand::ToggleContextPanel => fl!("command-toggle-context"),
        AppCommand::GoBack => fl!("go-back"),
        AppCommand::GoForward => fl!("go-forward"),
        AppCommand::ToggleFileTree => fl!("command-toggle-file-tree"),
        AppCommand::ShowAbout => fl!("about"),
        AppCommand::Quit => fl!("quit"),
        AppCommand::OpenSettings => fl!("command-open-settings"),
        AppCommand::FindInNote => fl!("find-in-note"),
        AppCommand::ReplaceInNote => fl!("replace-in-note"),
        AppCommand::FindNext => fl!("find-next"),
        AppCommand::FindPrevious => fl!("find-previous"),
        AppCommand::FindInVault => fl!("find-in-vault"),
        AppCommand::ReplaceInVault => fl!("replace-in-vault"),
        AppCommand::CloseTab => fl!("close-tab"),
        AppCommand::NextTab => fl!("next-tab"),
        AppCommand::PreviousTab => fl!("previous-tab"),
        AppCommand::OpenCommands => fl!("command-palette"),
        AppCommand::OpenDailyNote => fl!("open-daily-note"),
        AppCommand::InsertTemplate => fl!("insert-template"),
        AppCommand::ToggleSplit => fl!("toggle-split"),
        AppCommand::FocusOtherPane => fl!("focus-other-pane"),
        AppCommand::SortFileTree(TreeOrder::AToZ) => fl!("sort-files-a-to-z"),
        AppCommand::SortFileTree(TreeOrder::ZToA) => fl!("sort-files-z-to-a"),
        AppCommand::SortFileTree(TreeOrder::NewestFirst) => fl!("sort-files-newest-first"),
        AppCommand::SortFileTree(TreeOrder::OldestFirst) => fl!("sort-files-oldest-first"),
    }
}

/// An editor command's name.
fn editor(command: EditorCommand) -> String {
    match command {
        EditorCommand::Undo => fl!("undo"),
        EditorCommand::Redo => fl!("redo"),
        EditorCommand::Cut => fl!("cut"),
        EditorCommand::Copy => fl!("copy"),
        EditorCommand::Paste => fl!("paste"),
        EditorCommand::SelectAll => fl!("select-all"),
        EditorCommand::WordLeft => fl!("command-word-left"),
        EditorCommand::WordRight => fl!("command-word-right"),
        EditorCommand::SelectWordLeft => fl!("command-select-word-left"),
        EditorCommand::SelectWordRight => fl!("command-select-word-right"),
        EditorCommand::LineStart => fl!("command-line-start"),
        EditorCommand::LineEnd => fl!("command-line-end"),
        EditorCommand::SelectToLineStart => fl!("command-select-to-line-start"),
        EditorCommand::SelectToLineEnd => fl!("command-select-to-line-end"),
        EditorCommand::DocumentStart => fl!("command-document-start"),
        EditorCommand::DocumentEnd => fl!("command-document-end"),
        EditorCommand::SelectToDocumentStart => fl!("command-select-to-document-start"),
        EditorCommand::SelectToDocumentEnd => fl!("command-select-to-document-end"),
        EditorCommand::DeleteWordBackward => fl!("command-delete-word-backward"),
        EditorCommand::DeleteWordForward => fl!("command-delete-word-forward"),
        EditorCommand::Indent => fl!("command-indent"),
        EditorCommand::Outdent => fl!("command-outdent"),
        EditorCommand::ToggleTask => fl!("command-toggle-task"),
        EditorCommand::ToggleFold => fl!("toggle-fold"),
        EditorCommand::Table(change) => table(change),
        EditorCommand::ShowTableSource => fl!("table-show-markdown"),
        EditorCommand::Format(formatting) => self::formatting(formatting),
    }
}

/// The name of a formatting, in menus and out of them.
pub(crate) fn formatting(formatting: Formatting) -> String {
    match formatting {
        Formatting::Markup(Markup::Strong) => fl!("format-bold"),
        Formatting::Markup(Markup::Emphasis) => fl!("format-italic"),
        Formatting::Markup(Markup::Strikethrough) => fl!("format-strikethrough"),
        Formatting::Markup(Markup::Code) => fl!("format-code"),
        Formatting::Link => fl!("format-link"),
        Formatting::Heading(level) => {
            let level = usize::from(level.number());
            fl!("format-heading", level = level)
        }
    }
}

/// The name of a change to a table's rows or columns.
fn table(change: TableChange) -> String {
    match change {
        TableChange::Row(RowChange::InsertAbove) => fl!("table-insert-row-above"),
        TableChange::Row(RowChange::InsertBelow) => fl!("table-insert-row-below"),
        TableChange::Row(RowChange::MoveUp) => fl!("table-move-row-up"),
        TableChange::Row(RowChange::MoveDown) => fl!("table-move-row-down"),
        TableChange::Row(RowChange::Delete) => fl!("table-delete-row"),
        TableChange::Column(ColumnChange::InsertLeft) => fl!("table-insert-column-left"),
        TableChange::Column(ColumnChange::InsertRight) => fl!("table-insert-column-right"),
        TableChange::Column(ColumnChange::MoveLeft) => fl!("table-move-column-left"),
        TableChange::Column(ColumnChange::MoveRight) => fl!("table-move-column-right"),
        TableChange::Column(ColumnChange::Delete) => fl!("table-delete-column"),
        TableChange::Column(ColumnChange::Align(CellAlignment::Left)) => fl!("command-align-left"),
        TableChange::Column(ColumnChange::Align(CellAlignment::Center)) => {
            fl!("command-align-center")
        }
        TableChange::Column(ColumnChange::Align(CellAlignment::Right)) => {
            fl!("command-align-right")
        }
        TableChange::Column(ColumnChange::Align(CellAlignment::Default)) => {
            fl!("command-align-default")
        }
    }
}

#[cfg(test)]
mod tests;
