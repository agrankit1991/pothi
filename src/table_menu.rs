// SPDX-License-Identifier: MIT OR Apache-2.0

//! The table's part of the editor's menu (D71): rows and columns added,
//! moved and deleted, the column's alignment, and the table shown as its
//! markdown. The entries are the same in number wherever the caret is,
//! greyed out away from a table: the toolkit's open menu fails when the
//! number of its entries changes under it.

use crate::fl;
use crate::menu_entry::MenuEntry;
use pothi_editor::{CellAlignment, ColumnChange, Document, EditorCommand, RowChange, TableChange};

/// The entries for the cells the selection of `document` is on, the
/// caret's or those selected whole: each change greyed out where it does
/// not apply, and the alignment their columns share ticked. With the
/// selection in no grid, every entry greyed out.
pub(crate) fn entries(document: &Document) -> Vec<MenuEntry<EditorCommand>> {
    let is_in_grid = document.is_in_grid();
    let change = |label: String, change: TableChange| {
        let applies = document.can_change_table(change);
        MenuEntry::command(label, EditorCommand::Table(change), applies)
    };
    let row = |label: String, row: RowChange| change(label, TableChange::Row(row));
    let column = |label: String, column: ColumnChange| change(label, TableChange::Column(column));
    let aligned = |label: String, alignment: CellAlignment| {
        let align = TableChange::Column(ColumnChange::Align(alignment));
        if is_in_grid {
            // The alignment the columns have is the one that would change
            // nothing.
            let is_in_force = !document.can_change_table(align);
            MenuEntry::setting(label, EditorCommand::Table(align), is_in_force)
        } else {
            MenuEntry::command(label, EditorCommand::Table(align), false)
        }
    };
    vec![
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
            is_in_grid,
        ),
    ]
}

#[cfg(test)]
mod tests;
