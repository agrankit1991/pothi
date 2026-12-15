// SPDX-License-Identifier: MIT OR Apache-2.0
//! The editor's menu: what a right click in the note opens, and the Edit
//! menu's part below undo and redo (D71, D72). It holds the clipboard and
//! the table's entries, with the Format menu between them (D78), the same
//! in number wherever the caret is: the toolkit's open menu fails when the
//! number of its entries changes under it, and a click in the note while a
//! menu shows moves the caret.

use crate::command_names;
use crate::fl;
use crate::menu_entry::MenuEntry;
use crate::table_menu;
use pothi_editor::{Document, EditorCommand, Formatting};

/// The entries for `document` as it is: cut and copy greyed out without a
/// selection, the table's entries greyed out with the caret outside a
/// table's cell.
pub(crate) fn entries(document: &Document) -> Vec<MenuEntry<EditorCommand>> {
    let has_selection = document.selection().is_some();
    let mut entries = vec![
        MenuEntry::command(fl!("cut"), EditorCommand::Cut, has_selection),
        MenuEntry::command(fl!("copy"), EditorCommand::Copy, has_selection),
        MenuEntry::command(fl!("paste"), EditorCommand::Paste, true),
        MenuEntry::Divider,
        MenuEntry::command(fl!("select-all"), EditorCommand::SelectAll, true),
        MenuEntry::Divider,
        format(),
        MenuEntry::Divider,
    ];
    entries.extend(table_menu::entries(document));
    entries
}

/// The Format menu (D78): the inline styles and the link, then, under a
/// line, the heading levels.
fn format() -> MenuEntry<EditorCommand> {
    let mut entries = Vec::new();
    for formatting in Formatting::ALL {
        let is_first_heading =
            matches!(formatting, Formatting::Heading(level) if level.number() == 1);
        if is_first_heading {
            entries.push(MenuEntry::Divider);
        }
        entries.push(MenuEntry::command(
            command_names::formatting(formatting),
            EditorCommand::Format(formatting),
            true,
        ));
    }
    MenuEntry::group(fl!("menu-format"), entries)
}

#[cfg(test)]
mod tests;
