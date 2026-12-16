// SPDX-License-Identifier: MIT OR Apache-2.0

//! What Pothi hands to the desktop to carry out: a web page or a mail
//! address opened in the program the desktop has for it (D81), and a note
//! or folder shown selected in the file manager.
//!
//! Each system has its own way, in a module with the same two functions,
//! and the build picks the one for its target (D109): the desktop portal
//! on Linux and the other free Unix systems, the system's own opener on
//! Windows and macOS. Neither function writes a log record: an address is
//! a note's text, and a path names a note.

#[cfg(all(unix, not(target_vendor = "apple")))]
mod portal;
#[cfg(all(unix, not(target_vendor = "apple")))]
pub(crate) use portal::{open_address, show_in_folder};

#[cfg(any(windows, target_vendor = "apple"))]
mod system_opener;
#[cfg(any(windows, target_vendor = "apple"))]
pub(crate) use system_opener::{open_address, show_in_folder};
