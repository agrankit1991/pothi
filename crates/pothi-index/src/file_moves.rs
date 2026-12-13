// SPDX-License-Identifier: MIT OR Apache-2.0

//! Keeping links on their files when files move (D54): notes, and the
//! images notes embed (D55). A rename must not change which file any link
//! points to: a link that named a moved file is pointed at its new path,
//! and a link that a moved file's new name would capture is pointed back at
//! the file it named.

use crate::Index;
use pothi_markdown::{Link, outline, spell};
use pothi_vault::VaultPath;
use std::collections::HashMap;
use std::ops::Range;

/// The vault's files (notes and images) before and after some of them
/// move, as links see them: which file a link points to before, and which
/// after.
#[derive(Debug)]
pub struct FileMoves {
    /// Every file at its path before the move. Holds paths only: where a
    /// link points depends on which files exist, never on what they say.
    before: Index,
    /// Every file at its path after the move.
    after: Index,
    /// Each file that moves, from its path before to its path after.
    moved: HashMap<VaultPath, VaultPath>,
}

/// One link target to write in place of another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetEdit {
    /// The bytes replaced: a link's target as written.
    pub range: Range<usize>,
    /// The target written there, spelled as the link spells targets.
    pub text: String,
}

/// What a note's links need so they keep pointing at the notes they did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Retargeted {
    /// The targets to rewrite, in the order they appear in the note.
    pub edits: Vec<TargetEdit>,
    /// Links that will point elsewhere and can't be rewritten in place: a
    /// reference link, a target written with escapes, or a path no link can
    /// spell. When a rewrite does not read back as meant, every link to be
    /// rewritten counts here and `edits` is empty, so a note is either
    /// rewritten correctly or left as it is.
    pub left: usize,
}

impl FileMoves {
    /// Where links point before and after a move: `files` are every note's
    /// and image's path before it, and `follow` says where a file is after
    /// it.
    pub fn new(
        files: impl IntoIterator<Item = VaultPath>,
        follow: impl Fn(&VaultPath) -> VaultPath,
    ) -> Self {
        let notes: Vec<VaultPath> = files.into_iter().collect();
        let moved: HashMap<VaultPath, VaultPath> = notes
            .iter()
            .filter_map(|note| {
                let after = follow(note);
                (after != *note).then(|| (note.clone(), after))
            })
            .collect();
        let after = Index::new(
            notes
                .iter()
                .map(|note| (moved.get(note).unwrap_or(note).clone(), "")),
        );
        let before = Index::new(notes.into_iter().map(|note| (note, "")));
        Self {
            before,
            after,
            moved,
        }
    }

    /// Where the file that was at `note` is after the move.
    #[must_use]
    pub fn path_after<'a>(&'a self, note: &'a VaultPath) -> &'a VaultPath {
        self.moved.get(note).unwrap_or(note)
    }

    /// The target edits that keep the links in `text`, the note that was at
    /// `note`, pointing at the notes they pointed at. A link that pointed
    /// nowhere is left alone, as is one that still points right.
    #[must_use]
    pub fn retarget(&self, text: &str, note: &VaultPath) -> Retargeted {
        let from = self.path_after(note);
        let links = outline(text).links;
        let mut edits = Vec::new();
        let mut left = 0;
        // Where each link must point after the edits; `None` for a link that
        // pointed nowhere or that is left as it is.
        let mut meant = Vec::with_capacity(links.len());
        for link in &links {
            let Some(target) = self.before.resolve(&link.target, note) else {
                meant.push(None);
                continue;
            };
            let target = self.path_after(target);
            if self.after.resolve(&link.target, from) == Some(target) {
                meant.push(Some(target));
            } else if let Some(edit) = self.edit(link, target, from) {
                edits.push(edit);
                meant.push(Some(target));
            } else {
                left += 1;
                meant.push(None);
            }
        }
        if edits.is_empty() || self.reads_as_meant(text, &edits, &meant, from) {
            Retargeted { edits, left }
        } else {
            Retargeted {
                left: left + edits.len(),
                edits: Vec::new(),
            }
        }
    }

    /// The edit that points `link`, in the note now at `from`, at `target`:
    /// the shortest target naming it (D38), with `.md` when the link wrote
    /// one, spelled as the link spells targets.
    fn edit(&self, link: &Link, target: &VaultPath, from: &VaultPath) -> Option<TargetEdit> {
        let written = link.written.as_ref()?;
        let mut name = self.after.link_target(target, from);
        if link.target.to_lowercase().ends_with(".md") {
            name.push_str(".md");
        }
        Some(TargetEdit {
            range: written.range.clone(),
            text: spell(&name, written.spelling)?,
        })
    }

    /// Whether `text` with `edits` made still holds the same links, each
    /// pointing where `meant` says.
    fn reads_as_meant(
        &self,
        text: &str,
        edits: &[TargetEdit],
        meant: &[Option<&VaultPath>],
        from: &VaultPath,
    ) -> bool {
        let links = outline(&apply(text, edits)).links;
        links.len() == meant.len()
            && links.iter().zip(meant).all(|(link, meant)| {
                meant.is_none_or(|meant| self.after.resolve(&link.target, from) == Some(meant))
            })
    }
}

/// `text` with `edits` made. The edits are in order and apart, as
/// [`FileMoves::retarget`] gives them.
#[must_use]
pub fn apply(text: &str, edits: &[TargetEdit]) -> String {
    let mut rewritten = String::with_capacity(text.len());
    let mut at = 0;
    for edit in edits {
        rewritten.push_str(text.get(at..edit.range.start).unwrap_or_default());
        rewritten.push_str(&edit.text);
        at = edit.range.end;
    }
    rewritten.push_str(text.get(at..).unwrap_or_default());
    rewritten
}

#[cfg(test)]
mod tests;
