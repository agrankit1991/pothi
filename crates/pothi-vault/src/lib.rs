// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pothi's vault: the folder of markdown notes a user works in.
//!
//! A [`Vault`] lists its folders and notes as a [`Tree`], reads notes, and
//! writes them so that a note on disk is always either its old text or its
//! new text, never a mix. It also creates, renames, moves and trashes notes
//! and folders. Notes are the user's own files, so the vault guards them:
//! - Every path is a [`VaultPath`], checked to stay inside the vault.
//! - Writes are atomic (a temporary file in the same folder, synced, then
//!   renamed into place) and keep the note's file permissions.
//! - A write fails with a conflict when the note changed or vanished on disk
//!   since it was read, so another program's edits are never silently lost.
//! - Creating, renaming and moving never replace an existing file, and
//!   deleting moves to the desktop's trash, from which the user can restore.
//! - Symbolic links are never followed when listing, watching or writing.
//!
//! A [`SealedFolder`] is an encrypted vault's folder on disk: its key, locked,
//! and its files sealed under random names (D56).
//!
//! A [`VaultWatch`] reports changes other programs make to the vault, so
//! what Pothi shows can follow them.

mod error;
mod layout;
mod sealed_folder;
mod tree;
mod vault;
mod vault_path;
mod version_name;
mod version_schedule;
mod watch;

pub use error::{PathError, VaultError};
pub use sealed_folder::{MAX_SEALED_BYTES, SealedFolder, SealedName};
pub use tree::{Entry, EntryKind, Tree};
pub use vault::{Fingerprint, MAX_IMAGE_BYTES, Note, NoteVersion, Vault};
pub use vault_path::{IMAGE_EXTENSIONS, VaultPath};
pub use watch::VaultWatch;
