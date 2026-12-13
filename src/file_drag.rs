// SPDX-License-Identifier: MIT OR Apache-2.0

//! A note or image dragged from the file tree: onto the open note, where
//! it is linked or embedded (D46, D55), or onto a folder in the tree, where
//! it moves (D57). The drag is tracked inside Pothi from pointer moves,
//! because the desktop's drag and drop never finishes on some compositors
//! (D45).

use crate::file_change::FileChange;
use pothi_editor::{Action, Position};
use pothi_index::Index;
use pothi_vault::{Entry, EntryKind, Tree, VaultPath};

/// How far, in logical pixels, the pointer moves with the button held
/// before a press on a file becomes a drag: GTK's default, so a click with
/// a shaky hand stays a click.
pub(crate) const THRESHOLD: f32 = 8.0;

/// A press on a note or image in the file tree, which becomes a drag once the pointer
/// has moved [`THRESHOLD`] from where it was first seen.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FileDrag {
    file: VaultPath,
    /// Where the pointer was first seen after the press; the press itself
    /// arrives without a position.
    origin: Option<(f32, f32)>,
    /// Where the pointer was last seen, in the window.
    pointer: Option<(f32, f32)>,
    is_dragging: bool,
    /// The folder the pointer is over in the file tree, while it is over
    /// the tree.
    over: Option<DropFolder>,
}

/// A folder a dragged file can be dropped into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DropFolder {
    /// The vault's own folder.
    TopLevel,
    /// A folder in the vault.
    Within(VaultPath),
}

impl DropFolder {
    /// The folder a file let go over `row` of the file tree goes into: a
    /// folder's row takes it in, a file's row stands for the folder that
    /// file is in, and the space under the rows for the vault's top level.
    pub(crate) fn under(row: Option<&Entry>) -> Self {
        let folder = row.and_then(|entry| match entry.kind {
            EntryKind::Folder => Some(entry.path.clone()),
            EntryKind::Note | EntryKind::Image => entry.path.parent(),
        });
        folder.map_or(Self::TopLevel, Self::Within)
    }

    /// Where a file named `name` would be in this folder.
    fn place_for(&self, name: &str) -> Option<VaultPath> {
        match self {
            Self::TopLevel => VaultPath::new(name).ok(),
            Self::Within(folder) => folder.join(name).ok(),
        }
    }
}

/// What letting go of a dragged file over the file tree asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TreeDrop {
    /// The file moves, by this change.
    Move(FileChange),
    /// The folder already holds an entry of the file's name, at this path,
    /// so the file stays.
    Taken(VaultPath),
}

impl FileDrag {
    /// A press on `file`, not yet a drag.
    pub(crate) fn pressed(file: VaultPath) -> Self {
        Self {
            file,
            origin: None,
            pointer: None,
            is_dragging: false,
            over: None,
        }
    }

    /// Takes in a pointer move to `to`, in window coordinates: the first
    /// move sets where the drag is measured from, and a move [`THRESHOLD`]
    /// away from there starts the drag. A started drag stays started.
    pub(crate) fn moved(&mut self, to: (f32, f32)) {
        self.pointer = Some(to);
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

    /// The file being dragged and where the pointer holds it in the
    /// window, for showing the file beside the pointer.
    pub(crate) fn held(&self) -> Option<(&VaultPath, (f32, f32))> {
        self.dragged().zip(self.pointer)
    }

    /// Takes in that the pointer is over `folder` in the file tree.
    pub(crate) fn over(&mut self, folder: DropFolder) {
        self.over = Some(folder);
    }

    /// Takes in that the pointer left the file tree, so letting go moves
    /// nothing.
    pub(crate) fn left_tree(&mut self) {
        self.over = None;
    }

    /// The folder the dragged file would move into if let go now, for the
    /// tree to mark it: `None` before the press becomes a drag, away from
    /// the tree, and over the folder the file is already in.
    pub(crate) fn drop_folder(&self) -> Option<&DropFolder> {
        let folder = self.over.as_ref().filter(|_| self.is_dragging)?;
        let stays = folder.place_for(self.file.name()).as_ref() == Some(&self.file);
        (!stays).then_some(folder)
    }

    /// What letting go asks of the vault, listed as `tree`: the dragged
    /// file moves into the folder under the pointer under its own name,
    /// unless an entry of that name is there. `None` when letting go moves
    /// nothing ([`Self::drop_folder`]).
    pub(crate) fn released(&self, tree: &Tree) -> Option<TreeDrop> {
        let to = self.drop_folder()?.place_for(self.file.name())?;
        Some(if tree.kind_of(&to).is_some() {
            TreeDrop::Taken(to)
        } else {
            TreeDrop::Move(FileChange::Rename {
                from: self.file.clone(),
                to,
            })
        })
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
