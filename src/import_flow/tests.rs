// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `import_flow.rs`: an import followed from its start to
//! its report, with made-up reports, and the copying driven on a
//! temporary vault.

use super::*;
use pothi_vault::{Entry, Vault};
use std::path::PathBuf;
use tempfile::TempDir;

fn clash(name: &str) -> Clash {
    Clash {
        source: PathBuf::from("/outside").join(name),
        from_chosen: PathBuf::from(name),
        path: path(name),
    }
}

/// Begins an import into the vault's top level, confirmed, and gives its
/// first run; `None` while the flow takes no new import.
fn started(flow: &mut ImportFlow) -> Option<Run> {
    if !flow.propose(vec![PathBuf::from("/outside/Notes")], None) {
        return None;
    }
    flow.confirm(&Tree::default()).map(|(run, _, _)| run)
}

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

/// A vault's listing with the folders `ideas` and `work`.
fn two_folders() -> Tree {
    Tree::from_entries(
        ["ideas", "work"]
            .into_iter()
            .map(|folder| Entry {
                path: path(folder),
                kind: EntryKind::Folder,
            })
            .collect(),
    )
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

    let run = started(&mut flow).unwrap();
    assert!(flow.is_active());
    assert!(started(&mut flow).is_none());
    assert_eq!(
        flow.stage(),
        Some(Stage::Copying {
            brought_in: 0,
            is_stopping: false,
            into: None
        })
    );
    assert!(flow.progress(run.ticket, 40));
    assert_eq!(
        flow.stage(),
        Some(Stage::Copying {
            brought_in: 40,
            is_stopping: false,
            into: None
        })
    );

    assert!(flow.finish(run.ticket, report(64, &[])));
    let done = report(64, &[]);
    assert_eq!(
        flow.stage(),
        Some(Stage::Finished {
            report: &done,
            was_stopped: false,
            into: None
        })
    );
    // Nothing more is taken from the run, and the report stays until closed.
    assert!(!flow.progress(run.ticket, 70));
    assert!(!flow.finish(run.ticket, report(1, &[])));
    assert!(started(&mut flow).is_none());
    flow.close();
    assert!(!flow.is_active());
    assert!(started(&mut flow).is_some());
}

#[test]
fn clashes_are_asked_about_one_by_one_and_the_kept_ones_copied_in_a_second_run() {
    let mut flow = ImportFlow::default();
    let run = started(&mut flow).unwrap();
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
    assert!(started(&mut flow).is_none());

    assert!(flow.choose(ClashChoice::LeaveOut).is_none());
    assert!(flow.choose(ClashChoice::KeepBoth).is_none());
    let (second, kept) = flow.choose(ClashChoice::KeepBoth).unwrap();
    assert_eq!(kept, [clash("B.md"), clash("C.md")]);
    assert_ne!(second.ticket, run.ticket);
    assert_eq!(
        flow.stage(),
        Some(Stage::Copying {
            brought_in: 5,
            is_stopping: false,
            into: None
        })
    );
    // The first run is over: only the second is listened to.
    assert!(!flow.progress(run.ticket, 99));
    assert!(flow.progress(second.ticket, 1));
    assert_eq!(
        flow.stage(),
        Some(Stage::Copying {
            brought_in: 6,
            is_stopping: false,
            into: None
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
    let run = started(&mut flow).unwrap();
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
    let run = started(&mut flow);
    assert!(run.is_none());
}

#[test]
fn leaving_every_clash_out_ends_the_import_without_a_second_run() {
    let mut flow = ImportFlow::default();
    let run = started(&mut flow).unwrap();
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
    let run = started(&mut flow).unwrap();
    flow.stop();
    assert!(run.stop.load(Ordering::Relaxed));
    assert_eq!(
        flow.stage(),
        Some(Stage::Copying {
            brought_in: 0,
            is_stopping: true,
            into: None
        })
    );

    assert!(flow.finish(run.ticket, report(2, &["A.md"])));

    let done = report(2, &["A.md"]);
    assert_eq!(
        flow.stage(),
        Some(Stage::Finished {
            report: &done,
            was_stopped: true,
            into: None
        })
    );
}

#[test]
fn an_abandoned_import_stops_its_run_and_takes_nothing_more_from_it() {
    let mut flow = ImportFlow::default();
    let run = started(&mut flow).unwrap();

    flow.abandon();

    assert!(run.stop.load(Ordering::Relaxed));
    assert!(!flow.is_active());
    assert!(!flow.progress(run.ticket, 3));
    assert!(!flow.finish(run.ticket, report(3, &[])));
    assert_eq!(flow.stage(), None);
    // The next import's run is another one.
    let next = started(&mut flow).unwrap();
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

#[test]
fn what_was_chosen_is_copied_only_once_its_folder_is_confirmed() {
    let mut flow = ImportFlow::default();
    let tree = two_folders();
    let sources = vec![PathBuf::from("/outside/Notes")];
    // Nothing chosen asks nothing.
    assert!(!flow.propose(Vec::new(), None));
    assert!(!flow.is_active());

    assert!(flow.propose(sources.clone(), Some(path("ideas"))));

    assert!(flow.is_active());
    let ideas = path("ideas");
    assert_eq!(
        flow.stage(),
        Some(Stage::Confirming {
            sources: &sources,
            into: Some(&ideas)
        })
    );
    // One import at a time, the question included.
    assert!(!flow.propose(vec![PathBuf::from("/outside/Other")], None));

    // The user picks another folder; a pick past the list changes nothing.
    flow.choose_folder(&tree, 2);
    flow.choose_folder(&tree, 9);
    let (run, confirmed, into) = flow.confirm(&tree).expect("a run to start");
    assert_eq!(confirmed, sources);
    let work = path("work");
    assert_eq!(into.as_ref(), Some(&work));
    assert_eq!(
        flow.stage(),
        Some(Stage::Copying {
            brought_in: 0,
            is_stopping: false,
            into: Some(&work)
        })
    );
    // The question is answered: nothing more starts, and no pick moves it.
    assert!(flow.confirm(&tree).is_none());
    flow.choose_folder(&tree, 0);

    assert!(flow.finish(run.ticket, report(1, &[])));
    let done = report(1, &[]);
    assert_eq!(
        flow.stage(),
        Some(Stage::Finished {
            report: &done,
            was_stopped: false,
            into: Some(&work)
        })
    );
}

#[test]
fn an_import_that_is_not_confirmed_copies_nothing() {
    let mut flow = ImportFlow::default();
    let tree = two_folders();
    assert!(flow.confirm(&tree).is_none());
    assert!(flow.propose(vec![PathBuf::from("/outside/Notes")], None));

    flow.close();

    assert!(!flow.is_active());
    assert!(flow.confirm(&tree).is_none());
    // The top of the vault is the first choice.
    assert!(flow.propose(vec![PathBuf::from("/outside/Notes")], Some(path("work"))));
    flow.choose_folder(&tree, 0);
    let (_, _, into) = flow.confirm(&tree).expect("a run to start");
    assert_eq!(into, None);
}

#[test]
fn an_import_waits_while_its_folder_is_not_in_the_vault() {
    let mut flow = ImportFlow::default();
    let tree = two_folders();
    let sources = vec![PathBuf::from("/outside/Notes")];
    assert!(flow.propose(sources.clone(), Some(path("gone"))));

    assert!(flow.confirm(&tree).is_none());

    // The question still waits, for a folder the vault has.
    let gone = path("gone");
    assert_eq!(
        flow.stage(),
        Some(Stage::Confirming {
            sources: &sources,
            into: Some(&gone)
        })
    );
    flow.choose_folder(&tree, 1);
    let (_, _, into) = flow.confirm(&tree).expect("a run to start");
    assert_eq!(into, Some(path("ideas")));
}
