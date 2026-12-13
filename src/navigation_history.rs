// SPDX-License-Identifier: MIT OR Apache-2.0

//! Going back and forward between the notes shown (D42), as a browser goes
//! back and forward between pages.

use crate::file_change::FileChange;
use pothi_vault::VaultPath;

/// How many notes each way the history keeps; the oldest go first.
const LIMIT: usize = 100;

/// Which way to go through the notes shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    /// To the note shown before.
    Back,
    /// To the note left by going back.
    Forward,
}

/// The notes shown before and after the open one.
///
/// A note shown any other way than by going back or forward puts the note
/// it replaces on the back list and clears the forward list, as following a
/// link does in a browser. A step back or forward counts once its note
/// shows, so a step the user cancels at the unsaved-changes question, or one
/// whose note can't be read, changes nothing.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct NavigationHistory {
    /// The notes going back leads to, the nearest last.
    back: Vec<VaultPath>,
    /// The notes going forward leads to, the nearest last.
    forward: Vec<VaultPath>,
    /// The step under way, with the note it shows.
    step: Option<(Direction, VaultPath)>,
}

impl NavigationHistory {
    /// Whether going in `direction` leads anywhere.
    pub(crate) fn can_go(&self, direction: Direction) -> bool {
        !self.list(direction).is_empty()
    }

    /// Starts a step in `direction` away from `open`, the note open now,
    /// and returns the note to show; `None` when the step leads nowhere.
    /// Entries for `open` itself are passed over.
    pub(crate) fn step(
        &mut self,
        direction: Direction,
        open: Option<&VaultPath>,
    ) -> Option<VaultPath> {
        let list = self.list_mut(direction);
        while list.last().is_some_and(|last| Some(last) == open) {
            list.pop();
        }
        let to = list.last()?.clone();
        self.step = Some((direction, to.clone()));
        Some(to)
    }

    /// Records that `to` shows in place of `from`: the end of the step
    /// under way when it leads to `to`, or else a new visit.
    pub(crate) fn shown(&mut self, from: Option<&VaultPath>, to: &VaultPath) {
        let step = self.step.take();
        if from == Some(to) {
            return;
        }
        match step {
            Some((direction, target)) if &target == to => {
                self.list_mut(direction).pop();
                if let Some(from) = from {
                    push(self.list_mut(direction.reverse()), from);
                }
            }
            _ => {
                if let Some(from) = from {
                    push(&mut self.back, from);
                }
                self.forward.clear();
            }
        }
    }

    /// Keeps the history in line with `change`: renamed notes move with it
    /// and notes sent to the trash leave.
    pub(crate) fn follow(&mut self, change: &FileChange) {
        for list in [&mut self.back, &mut self.forward] {
            *list = list.iter().filter_map(|note| change.follow(note)).collect();
            list.dedup();
        }
        self.step = self
            .step
            .take()
            .and_then(|(direction, to)| change.follow(&to).map(|to| (direction, to)));
    }

    /// Drops the notes `exists` says are gone, such as notes another
    /// program deleted, so every step lands on a note.
    pub(crate) fn retain(&mut self, exists: impl Fn(&VaultPath) -> bool) {
        for list in [&mut self.back, &mut self.forward] {
            list.retain(&exists);
            list.dedup();
        }
    }

    fn list(&self, direction: Direction) -> &Vec<VaultPath> {
        match direction {
            Direction::Back => &self.back,
            Direction::Forward => &self.forward,
        }
    }

    fn list_mut(&mut self, direction: Direction) -> &mut Vec<VaultPath> {
        match direction {
            Direction::Back => &mut self.back,
            Direction::Forward => &mut self.forward,
        }
    }
}

impl Direction {
    fn reverse(self) -> Self {
        match self {
            Self::Back => Self::Forward,
            Self::Forward => Self::Back,
        }
    }
}

/// Puts `note` nearest on `list`, unless it is nearest already; the
/// farthest drops off once the list is full.
fn push(list: &mut Vec<VaultPath>, note: &VaultPath) {
    if list.last() != Some(note) {
        list.push(note.clone());
    }
    if list.len() > LIMIT {
        list.remove(0);
    }
}

#[cfg(test)]
mod tests;
