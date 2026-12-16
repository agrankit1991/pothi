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
//! A vault is plain, a folder any program can read, or encrypted (D52,
//! D62): the same tree under random names, every name and file sealed with
//! a key that a [`Password`] unlocks. Both are a [`Vault`] and keep the same
//! rules.
//!
//! A [`VaultWatch`] reports changes other programs make to the vault, so
//! what Pothi shows can follow them. An [`Import`] copies notes, images and
//! folders in from outside.

mod copy_check;
mod encrypted_folder;
mod error;
mod export;
mod import;
mod layout;
mod operating_system;
mod tree;
mod vault;
mod vault_path;
mod version_name;
mod version_schedule;
mod watch;

pub use copy_check::{CheckedFolder, CopyCheck, CopyCheckReport};
pub use error::{PathError, VaultError};
pub use export::{Export, ExportReport, NotWritten};
pub use import::{Clash, Import, ImportReport, LeftOut, LeftOutReason};
pub use pothi_encryption::{EncryptionError, Password, RecoveryKey, Stretching};
pub use tree::{Entry, EntryKind, Tree, TreeOrder};
pub use vault::{Fingerprint, MAX_IMAGE_BYTES, Note, NoteVersion, Vault};
pub use vault_path::{IMAGE_EXTENSIONS, VaultPath};
pub use watch::VaultWatch;
