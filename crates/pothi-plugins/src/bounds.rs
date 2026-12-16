// SPDX-License-Identifier: MIT OR Apache-2.0

//! The check on everything a plugin answers. A plugin is untrusted: what
//! it returns is cut to a size the window can draw and the app can hold,
//! shown text is made one line, and a note it names is taken only as a
//! path the vault accepts.

use pothi_vault::VaultPath;

use crate::bindings::pothi::plugin::types as wire;
use crate::{Command, Heading, Item, Panel, Place, Row};

/// The most commands taken from one plugin.
pub const COMMANDS_SHOWN: usize = 64;

/// The most rows taken for one panel.
pub const ROWS_SHOWN: usize = 500;

/// The most bytes kept of a text that is shown: a name, a title, a row's
/// text or caption.
pub const TEXT_BYTES: usize = 400;

/// The most bytes an id may have. A command or item with a longer id, or
/// an empty one, is left out, since a cut id would not be the plugin's
/// own any more.
pub const ID_BYTES: usize = 1024;

/// A text a plugin gave for showing, as one line of at most
/// [`TEXT_BYTES`]: control characters, line breaks among them, become
/// spaces, and the cut falls between characters.
pub(crate) fn shown(text: &str) -> String {
    let mut end = text.len().min(TEXT_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end]
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect()
}

/// Whether Pothi keeps an id to hand back: not empty, and at most
/// [`ID_BYTES`].
fn is_kept(id: &str) -> bool {
    !id.is_empty() && id.len() <= ID_BYTES
}

/// The commands a plugin offers, within bounds.
pub(crate) fn commands(given: Vec<wire::Command>) -> Vec<Command> {
    given
        .into_iter()
        .filter(|command| is_kept(&command.id))
        .take(COMMANDS_SHOWN)
        .map(|command| Command {
            name: shown(&command.name),
            id: command.id,
        })
        .collect()
}

/// One row of a plugin's panel, within bounds; `None` for an item whose
/// id Pothi cannot hand back.
fn row(given: wire::Row) -> Option<Row> {
    Some(match given {
        wire::Row::Item(item) => Row::Item(Item {
            text: shown(&item.text),
            caption: item.caption.as_deref().map(shown),
            checked: item.checked,
            id: Some(item.id).filter(|id| is_kept(id))?,
        }),
        wire::Row::Heading(heading) => Row::Heading(Heading {
            text: shown(&heading.text),
            caption: heading.caption.as_deref().map(shown),
        }),
        wire::Row::Text(text) => Row::Text(shown(&text)),
    })
}

/// A plugin's panel, within bounds.
pub(crate) fn panel(given: wire::Panel) -> Panel {
    let given_rows = given.rows.len();
    let rows: Vec<Row> = given
        .rows
        .into_iter()
        .filter_map(row)
        .take(ROWS_SHOWN)
        .collect();
    Panel {
        title: shown(&given.title),
        rows_left_out: given_rows - rows.len(),
        rows,
    }
}

/// The place a plugin asks Pothi to go to; `None` unless it names a note
/// by a path the vault accepts.
pub(crate) fn place(given: &wire::Place) -> Option<Place> {
    Some(Place {
        note: note_named(&given.note)?,
        line: given.line,
    })
}

/// The note a plugin names; `None` unless the name is a path the vault
/// accepts and that of a note.
pub(crate) fn note_named(name: &str) -> Option<VaultPath> {
    VaultPath::new(name).ok().filter(VaultPath::is_note)
}

#[cfg(test)]
mod tests;
