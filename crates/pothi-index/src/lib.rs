// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pothi's index: what every note in a vault holds and how the notes link to
//! each other, for following links, backlinks and finding notes by name.
//!
//! An [`Index`] is a snapshot. It is read from the vault in one pass and read
//! again when files change, so it never drifts from the notes on disk.
//! [`Index::resolve`] decides which note a link points to, the same way for
//! every caller.

mod file_moves;
mod index;
mod resolution;

pub use file_moves::{FileMoves, Retargeted, TargetEdit, apply};
pub use index::{Backlink, Index, OpenTask, TagInUse};
