// SPDX-License-Identifier: MIT OR Apache-2.0

//! The system's own opener on Windows (`ShellExecuteW`, Explorer) and
//! macOS (`open`, the Finder), through the opener crate, with no shell in
//! between. Built in CI; not tried on either system (D109).

use pothi_markdown::WebAddress;
use std::path::Path;

/// Asks the system to open `address` in the program it has for it. A
/// [`WebAddress`] is a web page or a mail address and nothing else, so no
/// file is ever run this way.
///
/// # Errors
///
/// The reason, as text to show, when the system refuses.
#[expect(
    clippy::unused_async,
    reason = "the same signature as the portal's, which waits for the desktop"
)]
pub(crate) async fn open_address(address: &WebAddress) -> Result<(), String> {
    opener::open(address.as_str()).map_err(|error| error.to_string())
}

/// Asks the system to show the file or folder at `path` selected in its
/// folder, in Explorer or the Finder, which reveals and never runs it.
///
/// # Errors
///
/// The reason, as text to show, when the system refuses.
#[expect(
    clippy::unused_async,
    reason = "the same signature as the portal's, which waits for the desktop"
)]
pub(crate) async fn show_in_folder(path: &Path) -> Result<(), String> {
    opener::reveal(path).map_err(|error| error.to_string())
}
