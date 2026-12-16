// SPDX-License-Identifier: MIT OR Apache-2.0

//! The desktop portal's `OpenURI`, which Linux desktops answer. Pothi's
//! memory is open to the portal for as long as a call runs
//! (`private_memory`).

use crate::private_memory;
use ashpd::desktop::open_uri::{OpenDirectoryRequest, OpenFileRequest};
use pothi_markdown::WebAddress;
use std::fs::File;
use std::path::Path;

/// Asks the portal to open `address` in the program the desktop has for
/// it.
///
/// # Errors
///
/// The reason, as text to show, when the portal can't read the address or
/// refuses the call.
pub(crate) async fn open_address(address: &WebAddress) -> Result<(), String> {
    let uri = ashpd::Uri::parse(address.as_str()).map_err(|error| error.to_string())?;
    let _portal = private_memory::open_for_portal();
    OpenFileRequest::default()
        .send_uri(&uri)
        .await
        .map(drop)
        .map_err(|error| error.to_string())
}

/// Asks the portal to show the file or folder at `path` selected in its
/// folder (`OpenDirectory`, which reveals and never runs it). The portal
/// takes an open handle, so `path` is opened read-only: the caller hands
/// over a plain file or folder only.
///
/// # Errors
///
/// The reason, as text to show, when `path` can't be opened or the portal
/// refuses the call.
pub(crate) async fn show_in_folder(path: &Path) -> Result<(), String> {
    let file = File::open(path).map_err(|error| error.to_string())?;
    let _portal = private_memory::open_for_portal();
    OpenDirectoryRequest::default()
        .send(&file)
        .await
        .map(drop)
        .map_err(|error| error.to_string())
}
