// SPDX-License-Identifier: MIT OR Apache-2.0

//! Watching a vault for changes other programs make, so the tree and an open
//! note can follow a sync tool, a script or another editor.

use crate::{Vault, VaultError};
use notify::event::ModifyKind;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

/// A running watch on a vault. It reports changes for as long as it lives;
/// dropping it stops the watch and its thread.
#[derive(Debug)]
pub struct VaultWatch {
    /// Held only to keep watching: dropping the watcher ends its event loop,
    /// which closes the channel the batching thread waits on.
    _watcher: RecommendedWatcher,
}

impl Vault {
    /// Watches the vault for changes to its listed entries, so callers can
    /// refresh what they show when another program writes there.
    ///
    /// Each burst of changes calls `on_change` once, `window` after the
    /// burst's first change; changes later than that start the next burst.
    /// Reads, metadata changes, hidden entries (Pothi's own temporary files
    /// among them) and anything outside the vault are left out. Symbolic
    /// links are not followed, so a link never extends the watch past the
    /// vault. `on_change` runs on the watch's own thread.
    ///
    /// # Errors
    ///
    /// [`VaultError::Watch`] when the operating system refuses the watch,
    /// such as when its limit on watched folders is reached.
    pub fn watch(
        &self,
        window: Duration,
        mut on_change: impl FnMut() + Send + 'static,
    ) -> Result<VaultWatch, VaultError> {
        let (sender, events) = mpsc::channel();
        let config = notify::Config::default().with_follow_symlinks(false);
        let refused = |error: notify::Error| VaultError::Watch(error.to_string());
        let mut watcher = RecommendedWatcher::new(sender, config).map_err(refused)?;
        watcher
            .watch(self.root(), RecursiveMode::Recursive)
            .map_err(refused)?;
        let root = self.root().to_path_buf();
        thread::Builder::new()
            .name("pothi-vault-watch".into())
            .spawn(move || batch_changes(&events, &root, window, &mut on_change))
            .map_err(|error| VaultError::Watch(error.to_string()))?;
        Ok(VaultWatch { _watcher: watcher })
    }
}

/// Turns `events` into one `on_change` call per burst: the first event that
/// matters opens a burst, every event until `window` has passed joins it,
/// and then `on_change` runs. Returns once the events end, reporting a burst
/// cut short by that.
fn batch_changes(
    events: &Receiver<notify::Result<Event>>,
    root: &Path,
    window: Duration,
    on_change: &mut impl FnMut(),
) {
    while let Ok(event) = events.recv() {
        if !matters(&event, root) {
            continue;
        }
        let deadline = Instant::now() + window;
        let mut ended = false;
        // A deadline check before each wait keeps a steady stream of events
        // from holding a burst open forever.
        while let Some(left) = deadline
            .checked_duration_since(Instant::now())
            .filter(|left| !left.is_zero())
        {
            match events.recv_timeout(left) {
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => {
                    ended = true;
                    break;
                }
            }
        }
        on_change();
        if ended {
            return;
        }
    }
}

/// Whether `event` may change what the vault lists or an open note's text.
/// A failed or overflowing watch may have missed changes, so it counts.
fn matters(event: &notify::Result<Event>, root: &Path) -> bool {
    let Ok(event) = event else {
        return true;
    };
    if event.need_rescan() {
        return true;
    }
    match event.kind {
        // Pothi's own reads and scans arrive as accesses; counting them
        // would make every check trigger another.
        EventKind::Access(_) | EventKind::Modify(ModifyKind::Metadata(_)) => false,
        _ => event.paths.iter().any(|path| is_listed(path, root)),
    }
}

/// Whether `path` lies in the vault outside every hidden folder or file, the
/// part of the vault that is listed and read.
fn is_listed(path: &Path, root: &Path) -> bool {
    path.strip_prefix(root).is_ok_and(|inside| {
        inside
            .iter()
            .all(|part| !part.as_encoded_bytes().starts_with(b"."))
    })
}

#[cfg(test)]
mod tests;
