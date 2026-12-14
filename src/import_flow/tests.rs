// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `import_flow.rs`: an import followed from its start to
//! its report, with made-up reports, and the copying driven on a
//! temporary vault.

use super::*;
use pothi_vault::{Vault, VaultPath};
use std::path::PathBuf;
use tempfile::TempDir;

fn clash(name: &str) -> Clash {
    Clash {
        source: PathBuf::from("/outside").join(name),
        from_chosen: PathBuf::from(name),
        path: VaultPath::new(name).unwrap(),
    }
}

/// What a run did: `notes` notes brought in and a clash for each of
/// `clashes`.
fn report(notes: usize, clashes: &[&str]) -> ImportReport {
    ImportReport {
        notes,
        clashes: clashes.iter().map(|name| clash(name)).collect(),
        ..ImportReport::default()
    }
}

/// The names of the files a finished import left out as clashes.
fn left_out(flow: &ImportFlow) -> Vec<String> {
    match flow.stage() {
        Some(Stage::Finished { report, .. }) => report
            .clashes
            .iter()
            .map(|clash| clash.path.to_string())
            .collect(),
        other => panic!("the import is not over: {other:?}"),
    }
}

#[test]
fn an_import_with_no_clash_copies_reports_and_closes() {
    let mut flow = ImportFlow::default();
    assert!(!flow.is_active());
    assert_eq!(flow.stage(), None);

    let run = flow.start().unwrap();
    assert!(flow.is_active());
    assert!(flow.start().is_none());
    assert_eq!(
        flow.stage(),
        Some(Stage::Copying {
            brought_in: 0,
            is_stopping: false
        })
    );
    assert!(flow.progress(run.ticket, 40));
    assert_eq!(
        flow.stage(),
        Some(Stage::Copying {
            brought_in: 40,
            is_stopping: false
        })
    );

    assert!(flow.finish(run.ticket, report(64, &[])));
    let done = report(64, &[]);
    assert_eq!(
        flow.stage(),
        Some(Stage::Finished {
            report: &done,
            was_stopped: false
        })
    );
    // Nothing more is taken from the run, and the report stays until closed.
    assert!(!flow.progress(run.ticket, 70));
    assert!(!flow.finish(run.ticket, report(1, &[])));
    assert!(flow.start().is_none());
    flow.close();
    assert!(!flow.is_active());
    assert!(flow.start().is_some());
}

#[test]
fn clashes_are_asked_about_one_by_one_and_the_kept_ones_copied_in_a_second_run() {
    let mut flow = ImportFlow::default();
    let run = flow.start().unwrap();
    flow.finish(run.ticket, report(5, &["A.md", "B.md", "C.md"]));
    let first = clash("A.md");
    assert_eq!(
        flow.stage(),
        Some(Stage::Asking {
            clash: &first,
            others: 2,
            is_for_all: false
        })
    );
    // Closing is for a report, and a new import waits for this one.
    flow.close();
    assert!(flow.is_active());
    assert!(flow.start().is_none());

    assert!(flow.choose(ClashChoice::LeaveOut).is_none());
    assert!(flow.choose(ClashChoice::KeepBoth).is_none());
    let (second, kept) = flow.choose(ClashChoice::KeepBoth).unwrap();
    assert_eq!(kept, [clash("B.md"), clash("C.md")]);
    assert_ne!(second.ticket, run.ticket);
    assert_eq!(
        flow.stage(),
        Some(Stage::Copying {
            brought_in: 5,
            is_stopping: false
        })
    );
    // The first run is over: only the second is listened to.
    assert!(!flow.progress(run.ticket, 99));
    assert!(flow.progress(second.ticket, 1));
    assert_eq!(
        flow.stage(),
        Some(Stage::Copying {
            brought_in: 6,
            is_stopping: false
        })
    );

    assert!(flow.finish(second.ticket, report(2, &[])));
    assert_eq!(left_out(&flow), ["A.md"]);
    let Some(Stage::Finished { report, .. }) = flow.stage() else {
        panic!("the import is over");
    };
    assert_eq!(report.notes, 7);
}

#[test]
fn one_answer_goes_for_all_the_rest_when_asked_to() {
    let mut flow = ImportFlow::default();
    let run = flow.start().unwrap();
    flow.finish(run.ticket, report(0, &["A.md", "B.md", "C.md"]));
    assert!(flow.choose(ClashChoice::KeepBoth).is_none());
    flow.set_for_all(true);
    let second = clash("B.md");
    assert_eq!(
        flow.stage(),
        Some(Stage::Asking {
            clash: &second,
            others: 1,
            is_for_all: true
        })
    );

    let (_, kept) = flow.choose(ClashChoice::LeaveOut).unwrap();

    assert_eq!(kept, [clash("A.md")]);
    // The rest wait in the report for the second run to end.
    let run = flow.start();
    assert!(run.is_none());
}

#[test]
fn leaving_every_clash_out_ends_the_import_without_a_second_run() {
    let mut flow = ImportFlow::default();
    let run = flow.start().unwrap();
    flow.finish(run.ticket, report(3, &["A.md", "B.md"]));
    flow.set_for_all(true);

    assert!(flow.choose(ClashChoice::LeaveOut).is_none());

    assert_eq!(left_out(&flow), ["A.md", "B.md"]);
    // Nothing is asked once the import is over.
    flow.set_for_all(false);
    assert!(flow.choose(ClashChoice::KeepBoth).is_none());
    assert_eq!(left_out(&flow), ["A.md", "B.md"]);
}

#[test]
fn a_stopped_run_ends_the_import_and_asks_nothing() {
    let mut flow = ImportFlow::default();
    flow.stop();
    let run = flow.start().unwrap();
    flow.stop();
    assert!(run.stop.load(Ordering::Relaxed));
    assert_eq!(
        flow.stage(),
        Some(Stage::Copying {
            brought_in: 0,
            is_stopping: true
        })
    );

    assert!(flow.finish(run.ticket, report(2, &["A.md"])));

    let done = report(2, &["A.md"]);
    assert_eq!(
        flow.stage(),
        Some(Stage::Finished {
            report: &done,
            was_stopped: true
        })
    );
}

#[test]
fn an_abandoned_import_stops_its_run_and_takes_nothing_more_from_it() {
    let mut flow = ImportFlow::default();
    let run = flow.start().unwrap();

    flow.abandon();

    assert!(run.stop.load(Ordering::Relaxed));
    assert!(!flow.is_active());
    assert!(!flow.progress(run.ticket, 3));
    assert!(!flow.finish(run.ticket, report(3, &[])));
    assert_eq!(flow.stage(), None);
    // The next import's run is another one.
    let next = flow.start().unwrap();
    assert_ne!(next.ticket, run.ticket);
    assert!(!next.stop.load(Ordering::Relaxed));
    assert!(!flow.finish(run.ticket, report(3, &[])));
}

#[test]
fn copying_drives_an_import_to_its_end_telling_how_far_it_is_or_stops_when_asked() {
    let home = TempDir::new().unwrap();
    let (vault_folder, outside) = (home.path().join("vault"), home.path().join("outside"));
    std::fs::create_dir(&vault_folder).unwrap();
    std::fs::create_dir(&outside).unwrap();
    let files = PROGRESS_EVERY * 2 + 3;
    let sources: Vec<PathBuf> = (0..files)
        .map(|number| {
            let file = outside.join(format!("Note {number}.md"));
            std::fs::write(&file, "text").unwrap();
            file
        })
        .collect();
    let vault = Vault::open(&vault_folder).unwrap();

    let mut told = Vec::new();
    let import = Import::of(vault.clone(), sources.clone(), None);
    let done = copy(import, &AtomicBool::new(false), |so_far| told.push(so_far));

    assert_eq!(done.notes, files);
    assert_eq!(told, [PROGRESS_EVERY, PROGRESS_EVERY * 2]);

    // A run told to stop copies nothing more.
    std::fs::write(outside.join("Late.md"), "late").unwrap();
    let import = Import::of(vault.clone(), vec![outside.join("Late.md")], None);
    let stopped = copy(import, &AtomicBool::new(true), |_| panic!("no step ran"));
    assert_eq!(stopped.brought_in(), 0);
    assert_eq!(vault.scan().unwrap().entries().len(), files);
}
