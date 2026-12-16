// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `watch.rs`. As its child module they reach its private
//! items.

use super::*;
use notify::event::{AccessKind, CreateKind, DataChange, MetadataKind, RenameMode};
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use tempfile::TempDir;

const ROOT: &str = "/vault";

fn event(kind: EventKind, paths: &[&str]) -> Event {
    let mut event = Event::new(kind);
    for path in paths {
        event = event.add_path(PathBuf::from(path));
    }
    event
}

fn created(path: &str) -> Event {
    event(EventKind::Create(CreateKind::File), &[path])
}

/// Whether a watch reporting `event` reports a change in `ROOT`.
fn counts(event: Event) -> bool {
    matters(&Ok(event), Path::new(ROOT))
}

/// How many times `batch_changes` reports a burst for `events`, sent before
/// it starts and followed by the end of the events.
fn bursts(events: Vec<Event>, window: Duration) -> usize {
    let (sender, receiver) = mpsc::channel();
    for event in events {
        sender.send(Ok(event)).unwrap();
    }
    drop(sender);
    let mut count = 0;
    batch_changes(&receiver, Path::new(ROOT), window, &mut || count += 1);
    count
}

#[test]
fn changes_to_listed_entries_matter() {
    for kind in [
        EventKind::Create(CreateKind::Folder),
        EventKind::Modify(ModifyKind::Data(DataChange::Content)),
        EventKind::Modify(ModifyKind::Name(RenameMode::To)),
        EventKind::Remove(notify::event::RemoveKind::File),
        EventKind::Any,
    ] {
        assert!(counts(event(kind, &["/vault/plan.md"])), "{kind:?}");
    }
    // A save renames a hidden temporary file onto the note.
    let save = event(
        EventKind::Modify(ModifyKind::Name(RenameMode::Both)),
        &["/vault/.x.pothi-tmp", "/vault/plan.md"],
    );
    assert!(counts(save));
    // The vault folder itself going away matters too.
    assert!(counts(created(ROOT)));
}

#[test]
fn reads_metadata_hidden_entries_and_outside_paths_do_not_matter() {
    let ignored = [
        event(EventKind::Access(AccessKind::Read), &["/vault/plan.md"]),
        event(
            EventKind::Modify(ModifyKind::Metadata(MetadataKind::Any)),
            &["/vault/plan.md"],
        ),
        created("/vault/.x.pothi-tmp"),
        created("/vault/.git/objects/ab"),
        created("/vault/projects/.obsidian/workspace.json"),
        created("/elsewhere/plan.md"),
        event(EventKind::Create(CreateKind::File), &[]),
    ];
    for event in ignored {
        assert!(!counts(event.clone()), "{event:?}");
    }
}

#[test]
fn a_failing_or_overflowing_watch_matters() {
    assert!(matters(
        &Err(notify::Error::generic("lost")),
        Path::new(ROOT)
    ));
    let overflow = Event::new(EventKind::Other).set_flag(notify::event::Flag::Rescan);
    assert!(counts(overflow));
}

#[test]
fn a_burst_is_reported_once_and_ignored_events_never() {
    let long = Duration::from_secs(60);
    assert_eq!(bursts(vec![], long), 0);
    let read = || event(EventKind::Access(AccessKind::Read), &["/vault/plan.md"]);
    assert_eq!(bursts(vec![read(), read()], long), 0);
    // The events end within the window: the burst is still reported.
    let burst = vec![
        created("/vault/a.md"),
        created("/vault/.hidden"),
        created("/vault/b.md"),
    ];
    assert_eq!(bursts(burst, long), 1);
}

#[test]
fn events_after_the_window_start_another_burst() {
    let events = vec![created("/vault/a.md"), created("/vault/b.md")];
    assert_eq!(bursts(events, Duration::ZERO), 2);
}

/// Waits for the next signal from a watch, or for the watch to end.
fn next(signals: &Receiver<()>, wait: Duration) -> Result<(), RecvTimeoutError> {
    signals.recv_timeout(wait)
}

fn watch_signals(vault: &Vault) -> (VaultWatch, Receiver<()>) {
    let (sender, signals): (Sender<()>, _) = mpsc::channel();
    let watch = vault
        .watch(Duration::from_millis(50), move || {
            let _ = sender.send(());
        })
        .unwrap();
    (watch, signals)
}

#[cfg(unix)]
#[test]
fn a_real_watch_sees_new_notes_but_not_hidden_files_reads_or_link_targets() {
    let folder = TempDir::new().unwrap();
    let outside = TempDir::new().unwrap();
    fs::write(folder.path().join("plan.md"), "plan").unwrap();
    symlink(outside.path(), folder.path().join("linked")).unwrap();
    let vault = Vault::open(folder.path()).unwrap();
    let (watch, signals) = watch_signals(&vault);
    let quiet = Duration::from_millis(300);

    fs::write(folder.path().join(".hidden"), "x").unwrap();
    fs::write(outside.path().join("there.md"), "x").unwrap();
    vault
        .read(&crate::VaultPath::new("plan.md").unwrap())
        .unwrap();
    vault.scan().unwrap();
    assert_eq!(next(&signals, quiet), Err(RecvTimeoutError::Timeout));

    fs::write(folder.path().join("new.md"), "new").unwrap();
    assert_eq!(next(&signals, Duration::from_secs(10)), Ok(()));

    // Dropping the watch ends its thread, which drops `on_change`.
    drop(watch);
    let ended = loop {
        match next(&signals, Duration::from_secs(10)) {
            Ok(()) => {}
            other => break other,
        }
    };
    assert_eq!(ended, Err(RecvTimeoutError::Disconnected));
}

#[test]
fn a_vault_folder_that_is_gone_cannot_be_watched() {
    let folder = TempDir::new().unwrap();
    let vault = Vault::open(folder.path()).unwrap();
    drop(folder);
    let refused = vault.watch(Duration::ZERO, || {});
    assert!(matches!(refused, Err(VaultError::Watch(_))));
}
