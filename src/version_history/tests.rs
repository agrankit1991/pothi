// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `version_history.rs`, on versions in temporary vaults.

use super::*;
use std::fs;
use tempfile::TempDir;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

/// A vault whose `plan.md` has two versions, "first" (older) and
/// "second".
fn vault() -> (TempDir, Vault) {
    let folder = TempDir::new().unwrap();
    fs::write(folder.path().join("plan.md"), "now").unwrap();
    let vault = Vault::open(folder.path()).unwrap();
    vault.keep_version(&path("plan.md"), "first").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(2));
    vault.keep_version(&path("plan.md"), "second").unwrap();
    (folder, vault)
}

/// Runs `work` on `vault` and takes the outcome in.
fn settle(history: &mut VersionHistory, vault: &Vault, work: Option<HistoryWork>) {
    history.finish(work.unwrap().run(vault));
}

#[test]
fn a_note_lists_its_versions_newest_first() {
    let (_folder, vault) = vault();
    let mut history = VersionHistory::default();
    let work = history.list(Some(&path("plan.md")));
    assert!(history.is_listing());
    settle(&mut history, &vault, work);
    assert!(!history.is_listing());
    assert_eq!(history.versions().len(), 2);
    assert!(history.versions()[0].saved_at() > history.versions()[1].saved_at());
    assert_eq!(history.failure(), None);
}

#[test]
fn no_note_lists_nothing() {
    let mut history = VersionHistory::default();
    assert_eq!(history.list(None), None);
    assert_eq!(history.versions(), []);
}

#[test]
fn an_opened_version_compares_and_can_be_restored() {
    let (_folder, vault) = vault();
    let mut history = VersionHistory::default();
    let work = history.list(Some(&path("plan.md")));
    settle(&mut history, &vault, work);
    let work = history.open(1, "now".to_owned());
    assert!(matches!(
        history.opened().unwrap().reading,
        Reading::Waiting(_)
    ));
    assert_eq!(history.restorable(), None);
    settle(&mut history, &vault, work);
    let Reading::Read { text, comparison } = &history.opened().unwrap().reading else {
        panic!("not read");
    };
    assert_eq!(text, "first");
    assert_eq!((comparison.added, comparison.removed), (1, 1));
    assert_eq!(history.restorable(), Some("first"));
    history.close();
    assert_eq!(history.opened(), None);
    assert_eq!(history.open(5, String::new()), None);
}

#[test]
fn a_version_equal_to_the_note_is_not_restorable() {
    let (_folder, vault) = vault();
    let mut history = VersionHistory::default();
    let work = history.list(Some(&path("plan.md")));
    settle(&mut history, &vault, work);
    let work = history.open(0, "second".to_owned());
    settle(&mut history, &vault, work);
    assert_eq!(history.restorable(), None);
}

#[test]
fn overtaken_outcomes_are_dropped() {
    let (_folder, vault) = vault();
    let mut history = VersionHistory::default();
    let slow = history.list(Some(&path("plan.md"))).unwrap().run(&vault);
    let work = history.list(Some(&path("other.md")));
    history.finish(slow);
    assert_eq!(history.versions(), []);
    assert!(history.is_listing());
    settle(&mut history, &vault, work);
    assert_eq!(history.versions(), []);

    let work = history.list(Some(&path("plan.md")));
    settle(&mut history, &vault, work);
    let slow = history.open(0, String::new()).unwrap().run(&vault);
    history.close();
    history.finish(slow.clone());
    assert_eq!(history.opened(), None);
    // Another note closes the opened version.
    history.open(0, String::new());
    history.list(Some(&path("other.md")));
    assert_eq!(history.opened(), None);
    history.finish(slow);
    assert_eq!(history.opened(), None);
}

#[test]
fn forgetting_drops_the_list_and_late_outcomes() {
    let (_folder, vault) = vault();
    let mut history = VersionHistory::default();
    let work = history.list(Some(&path("plan.md")));
    settle(&mut history, &vault, work);
    let late = history.list(Some(&path("plan.md"))).unwrap().run(&vault);
    history.forget();
    assert_eq!(history.versions(), []);
    // The same path in another vault starts empty, and the late outcome
    // from before never lands.
    history.list(Some(&path("plan.md")));
    history.finish(late);
    assert_eq!(history.versions(), []);
}

#[test]
fn listing_the_same_note_again_keeps_what_shows() {
    let (_folder, vault) = vault();
    let mut history = VersionHistory::default();
    let work = history.list(Some(&path("plan.md")));
    settle(&mut history, &vault, work);
    history.open(0, String::new());
    history.list(Some(&path("plan.md")));
    assert_eq!(history.versions().len(), 2);
    assert!(history.opened().is_some());
}

#[test]
fn failures_are_kept_to_show() {
    let (_folder, vault) = vault();
    let mut history = VersionHistory::default();
    let work = history.list(Some(&path("plan.md")));
    settle(&mut history, &vault, work);
    let work = history.open(0, String::new());
    fs::remove_dir_all(vault.root().join(".pothi")).unwrap();
    settle(&mut history, &vault, work);
    assert!(matches!(
        history.opened().unwrap().reading,
        Reading::Failed(_)
    ));
    fs::write(vault.root().join(".pothi"), "in the way").unwrap();
    let work = history.list(Some(&path("plan.md")));
    settle(&mut history, &vault, work);
    assert_eq!(history.versions(), []);
    assert!(history.failure().is_some());
}
