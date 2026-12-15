// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `export_flow.rs`: an export followed from its question
//! to its report, and the writing driven on a temporary vault.

use super::*;
use pothi_vault::{Vault, VaultPath};
use std::fs;
use tempfile::TempDir;

/// A temporary folder holding a plain vault of `notes` notes and a folder
/// `outside`, with an export of the whole vault into it.
fn planned(notes: usize) -> (TempDir, Export) {
    let home = TempDir::new().unwrap();
    let root = fs::canonicalize(home.path()).unwrap();
    fs::create_dir(root.join("vault")).unwrap();
    fs::create_dir(root.join("outside")).unwrap();
    let vault = Vault::open(&root.join("vault")).unwrap();
    for number in 0..notes {
        let path = VaultPath::new(&format!("note-{number}.md")).unwrap();
        vault.create_file(&path, b"text").unwrap();
    }
    let export = Export::of(vault, None, &root.join("outside")).unwrap();
    (home, export)
}

#[test]
fn an_export_is_asked_about_written_and_reported() {
    let (_home, export) = planned(2);
    let target = export.target().to_path_buf();
    let mut flow = ExportFlow::default();
    assert_eq!(flow.stage(), None);
    assert!(flow.confirm().is_none());

    assert!(flow.propose(export.clone()));
    assert!(flow.is_active());
    assert_eq!(flow.stage(), Some(Stage::Confirming { target: &target }));
    // One export at a time.
    assert!(!flow.propose(export));
    assert!(!target.exists(), "nothing is written before the answer");

    let (run, export) = flow.confirm().unwrap();
    assert_eq!(
        flow.stage(),
        Some(Stage::Writing {
            written: 0,
            is_stopping: false,
            target: &target
        })
    );
    assert!(flow.progress(run.ticket, 2));
    assert!(matches!(
        flow.stage(),
        Some(Stage::Writing { written: 2, .. })
    ));
    // The question is answered: closing changes nothing while it writes.
    flow.close();
    assert!(flow.is_active());

    let report = write(export, &run.stop, |_| {});
    assert_eq!(report.written(), 3);
    assert!(flow.finish(run.ticket, report.clone()));
    assert!(!flow.finish(run.ticket, report.clone()));
    assert!(!flow.progress(run.ticket, 9));
    assert_eq!(
        flow.stage(),
        Some(Stage::Finished {
            report: &report,
            was_stopped: false,
            target: &target
        })
    );
    flow.close();
    assert!(!flow.is_active());
}

#[test]
fn a_question_closed_writes_nothing_and_a_run_given_up_reports_to_nobody() {
    let (_home, export) = planned(1);
    let target = export.target().to_path_buf();
    let mut flow = ExportFlow::default();
    assert!(flow.propose(export.clone()));
    flow.close();
    assert!(!flow.is_active());
    assert!(!target.exists());

    assert!(flow.propose(export.clone()));
    let (old, _) = flow.confirm().unwrap();
    flow.abandon();
    assert!(old.is_stopping());
    assert!(!flow.is_active());
    assert!(!flow.finish(old.ticket, ExportReport::default()));

    // A later run is not ended by the earlier one's report.
    assert!(flow.propose(export));
    let (run, _) = flow.confirm().unwrap();
    assert!(!flow.finish(old.ticket, ExportReport::default()));
    assert!(!flow.progress(old.ticket, 1));
    assert!(flow.finish(run.ticket, ExportReport::default()));
}

#[test]
fn a_run_asked_to_stop_writes_no_further_and_says_so() {
    let (_home, export) = planned(PROGRESS_EVERY * 2);
    let mut flow = ExportFlow::default();
    // Stopping with nothing under way changes nothing.
    flow.stop();
    assert!(flow.propose(export));
    flow.stop();
    let (run, export) = flow.confirm().unwrap();
    assert!(!run.is_stopping());

    // The run stops at the first count it reports.
    let mut heard = Vec::new();
    let stop = run.stop.clone();
    let report = write(export, &run.stop, |so_far| {
        heard.push(so_far);
        stop.store(true, Ordering::Relaxed);
    });
    assert_eq!(heard, [PROGRESS_EVERY]);
    assert_eq!(report.written(), PROGRESS_EVERY);
    flow.stop();
    assert!(matches!(
        flow.stage(),
        Some(Stage::Writing {
            is_stopping: true,
            ..
        })
    ));
    assert!(flow.finish(run.ticket, report));
    assert!(matches!(
        flow.stage(),
        Some(Stage::Finished {
            was_stopped: true,
            ..
        })
    ));
}
