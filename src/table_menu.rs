// SPDX-License-Identifier: MIT OR Apache-2.0

//! The menu a right click in a table's cell opens (D71): rows and
//! columns added, moved and deleted, the column's alignment, and the
//! table shown as its markdown.

use crate::fl;
use crate::menu_entry::MenuEntry;
use pothi_editor::{CellAlignment, ColumnChange, Document, EditorCommand, RowChange, TableChange};

/// The entries of the menu for the cell the caret of `document` is in,
/// each change greyed out where it does not apply and the column's
/// alignment ticked; `None` when the caret is in no cell of a grid, where
/// there is no table to act on.
pub(crate) fn entries(document: &Document) -> Option<Vec<MenuEntry<EditorCommand>>> {
    if !document.is_in_cell() {
        return None;
    }
    let change = |label: String, change: TableChange| {
        let applies = document.can_change_table(change);
        MenuEntry::command(label, EditorCommand::Table(change), applies)
    };
    let row = |label: String, row: RowChange| change(label, TableChange::Row(row));
    let column = |label: String, column: ColumnChange| change(label, TableChange::Column(column));
    let aligned = |label: String, alignment: CellAlignment| {
        let align = TableChange::Column(ColumnChange::Align(alignment));
        // The alignment the column has is the one that would change nothing.
        let is_in_force = !document.can_change_table(align);
        MenuEntry::setting(label, EditorCommand::Table(align), is_in_force)
    };
    Some(vec![
        MenuEntry::group(
            fl!("table-row"),
            vec![
                row(fl!("table-insert-row-above"), RowChange::InsertAbove),
                row(fl!("table-insert-row-below"), RowChange::InsertBelow),
                MenuEntry::Divider,
                row(fl!("table-move-row-up"), RowChange::MoveUp),
                row(fl!("table-move-row-down"), RowChange::MoveDown),
                MenuEntry::Divider,
                row(fl!("table-delete-row"), RowChange::Delete),
            ],
        ),
        MenuEntry::group(
            fl!("table-column"),
            vec![
                column(fl!("table-insert-column-left"), ColumnChange::InsertLeft),
                column(fl!("table-insert-column-right"), ColumnChange::InsertRight),
                MenuEntry::Divider,
                column(fl!("table-move-column-left"), ColumnChange::MoveLeft),
                column(fl!("table-move-column-right"), ColumnChange::MoveRight),
                MenuEntry::Divider,
                column(fl!("table-delete-column"), ColumnChange::Delete),
            ],
        ),
        MenuEntry::group(
            fl!("table-align"),
            vec![
                aligned(fl!("table-align-left"), CellAlignment::Left),
                aligned(fl!("table-align-center"), CellAlignment::Center),
                aligned(fl!("table-align-right"), CellAlignment::Right),
                aligned(fl!("table-align-default"), CellAlignment::Default),
            ],
        ),
        MenuEntry::Divider,
        MenuEntry::command(
            fl!("table-show-markdown"),
            EditorCommand::ShowTableSource,
            true,
        ),
    ])
}

#[cfg(test)]
mod tests;
