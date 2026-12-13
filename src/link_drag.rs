// SPDX-License-Identifier: MIT OR Apache-2.0

//! A note or image dragged from the file tree to be linked or embedded in
//! the open note (D40, D45, D55), so linking a file takes one gesture, as
//! in Obsidian. The drag is
//! tracked inside Pothi from pointer moves, because the desktop's drag and
//! drop never finishes on some compositors (D45).

use pothi_editor::{Action, Position};
use pothi_index::Index;
use pothi_vault::VaultPath;

/// How far, in logical pixels, the pointer moves with the button held
/// before a press on a file becomes a drag: GTK's default, so a click with
/// a shaky hand stays a click.
pub(crate) const THRESHOLD: f32 = 8.0;

/// A press on a note or image in the file tree, which becomes a drag once the pointer
/// has moved [`THRESHOLD`] from where it was first seen.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LinkDrag {
    file: VaultPath,
    /// Where the pointer was first seen after the press; the press itself
    /// arrives without a position.
    origin: Option<(f32, f32)>,
    is_dragging: bool,
}

impl LinkDrag {
    /// A press on `file`, not yet a drag.
    pub(crate) fn pressed(file: VaultPath) -> Self {
        Self {
            file,
            origin: None,
            is_dragging: false,
        }
    }

    /// Takes in a pointer move to `to`, in window coordinates: the first
    /// move sets where the drag is measured from, and a move [`THRESHOLD`]
    /// away from there starts the drag. A started drag stays started.
    pub(crate) fn moved(&mut self, to: (f32, f32)) {
        match self.origin {
            None => self.origin = Some(to),
            Some((x, y)) => {
                let distance = (to.0 - x).hypot(to.1 - y);
                self.is_dragging |= distance >= THRESHOLD;
            }
        }
    }

    /// The file being dragged, once the press has become a drag.
    pub(crate) fn dragged(&self) -> Option<&VaultPath> {
        self.is_dragging.then_some(&self.file)
    }
}

/// The actions that link `file` at `at` in the open note `from`, for
/// [`pothi_editor::Document::perform`] in order: the caret goes to `at`,
/// then the shortest link that names only `file` from `from`
/// ([`Index::link_target`], D38) goes in there, leaving the caret after it.
/// An image goes in as an embed (`![[shot.png]]`, D55), which shows it.
pub(crate) fn link_drop(
    file: &VaultPath,
    at: Position,
    from: &VaultPath,
    index: &Index,
) -> [Action; 2] {
    let target = index.link_target(file, from);
    let embed = if file.is_image() { "!" } else { "" };
    [
        Action::MoveTo {
            position: at,
            select: false,
        },
        Action::Insert(format!("{embed}[[{target}]]")),
    ]
}

#[cfg(test)]
mod tests;
