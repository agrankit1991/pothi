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
                modified: None,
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
            into: None,
        })
    );
    assert!(flow.progress(run.ticket, 40));
    assert_eq!(
        flow.stage(),
        Some(Stage::Copying {
            brought_in: 40,
            is_stopping: false,
            into: None,
        })
    );

    assert!(flow.finish(run.ticket, report(64, &[])));
    let done = report(64, &[]);
    assert_eq!(
        flow.stage(),
        Some(Stage::Finished {
            report: &done,
            was_stopped: false,
            into: None,
            original: None,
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
            into: None,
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
            into: None,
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
            into: None,
        })
    );

    assert!(flow.finish(run.ticket, report(2, &["A.md"])));

    let done = report(2, &["A.md"]);
    assert_eq!(
        flow.stage(),
        Some(Stage::Finished {
            report: &done,
            was_stopped: true,
            into: None,
            original: None,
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
            into: Some(&work),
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
            into: Some(&work),
            original: None,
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

/// A flow copying the folder `/outside/Old` whole, with its first run.
fn whole(flow: &mut ImportFlow) -> Run {
    flow.copy_whole(PathBuf::from("/outside/Old")).unwrap()
}

/// What a check of `folder` against `vault` finds.
fn found(vault: &Vault, folder: &Path) -> CopyCheckReport {
    check(
        CopyCheck::of(vault.clone(), folder),
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap()
}

/// A temporary folder holding a plain vault and a folder `old` with one
/// note, brought into the vault or not.
fn vault_and_old(brought_in: bool) -> (TempDir, Vault, PathBuf) {
    let home = TempDir::new().unwrap();
    let (vault, old) = (home.path().join("vault"), home.path().join("old"));
    std::fs::create_dir(&vault).unwrap();
    std::fs::create_dir(&old).unwrap();
    std::fs::write(old.join("plan.md"), "plan").unwrap();
    let vault = Vault::open(&vault).unwrap();
    if brought_in {
        copy(
            Import::contents(vault.clone(), &old),
            &AtomicBool::new(false),
            |_| {},
        );
    }
    (home, vault, old)
}

/// The original a finished import shows.
fn original(flow: &ImportFlow) -> (Option<CopyCheckReport>, OriginalTrash, bool) {
    match flow.stage() {
        Some(Stage::Finished {
            original: Some(original),
            ..
        }) => (
            original.check.cloned(),
            original.trash.clone(),
            original.can_be_trashed(),
        ),
        stage => panic!("no original in {stage:?}"),
    }
}

#[test]
fn a_whole_folder_is_copied_then_checked_and_only_then_offered_the_trash() {
    let (_home, vault, old) = vault_and_old(true);
    let mut flow = ImportFlow::default();
    let run = whole(&mut flow);
    // No question where it goes, and one import at a time.
    assert!(matches!(
        flow.stage(),
        Some(Stage::Copying { into: None, .. })
    ));
    assert_eq!(
        flow.copy_whole(PathBuf::from("/other"))
            .map(|run| run.ticket),
        None
    );
    assert!(flow.checking().is_none());
    assert_eq!(flow.trash_original(), None);

    assert!(flow.finish(run.ticket, report(1, &[])));
    let (checking, folder) = flow.checking().unwrap();
    assert_eq!(folder, PathBuf::from("/outside/Old"));
    assert_ne!(checking.ticket, run.ticket);
    assert_eq!(
        flow.stage(),
        Some(Stage::Checking {
            compared: 0,
            is_stopping: false
        })
    );
    // Progress of another run is not this check's.
    assert!(!flow.check_progress(run.ticket, 9));
    assert!(flow.check_progress(checking.ticket, 1));
    assert_eq!(
        flow.stage(),
        Some(Stage::Checking {
            compared: 1,
            is_stopping: false
        })
    );
    assert_eq!(flow.trash_original(), None);

    let passed = found(&vault, &old);
    assert!(!flow.checked(run.ticket, Some(passed.clone())));
    assert!(flow.checked(checking.ticket, Some(passed.clone())));
    assert!(!flow.checked(checking.ticket, None));
    assert!(flow.checking().is_none());
    assert_eq!(
        original(&flow),
        (Some(passed.clone()), OriginalTrash::NotAsked, true)
    );

    // The trash is asked once; a failure offers it again.
    let folder = flow.trash_original().unwrap();
    assert_eq!(folder.folder(), old);
    assert_eq!(original(&flow).1, OriginalTrash::Moving);
    assert!(!original(&flow).2);
    assert_eq!(flow.trash_original(), None);
    flow.original_trashed(Err("no trash".to_owned()));
    assert_eq!(
        original(&flow),
        (
            Some(passed),
            OriginalTrash::Failed("no trash".to_owned()),
            true
        )
    );
    assert!(flow.trash_original().is_some());
    flow.original_trashed(Ok(()));
    assert_eq!(original(&flow).1, OriginalTrash::Moved);
    assert_eq!(flow.trash_original(), None);
    // An outcome nobody waits for changes nothing.
    flow.original_trashed(Err("late".to_owned()));
    assert_eq!(original(&flow).1, OriginalTrash::Moved);

    flow.close();
    assert!(!flow.is_active());
    flow.original_trashed(Ok(()));
    assert_eq!(flow.stage(), None);
}

#[test]
fn a_check_that_finds_a_difference_or_is_stopped_never_offers_the_trash() {
    let (_home, vault, old) = vault_and_old(false);
    let mut flow = ImportFlow::default();
    let run = whole(&mut flow);
    assert!(flow.finish(run.ticket, report(0, &[])));
    let (checking, _) = flow.checking().unwrap();
    let failed = found(&vault, &old);
    assert_eq!(failed.differing_count, 1);
    assert!(flow.checked(checking.ticket, Some(failed.clone())));
    assert_eq!(
        original(&flow),
        (Some(failed), OriginalTrash::NotAsked, false)
    );
    assert_eq!(flow.trash_original(), None);
    flow.close();

    // A check stopped before its end found nothing to rely on.
    let run = whole(&mut flow);
    assert!(flow.finish(run.ticket, report(1, &[])));
    let (checking, _) = flow.checking().unwrap();
    flow.stop();
    assert_eq!(
        flow.stage(),
        Some(Stage::Checking {
            compared: 0,
            is_stopping: true
        })
    );
    assert_eq!(
        check(CopyCheck::of(vault, &old), &checking.stop, |_| {}),
        None
    );
    assert!(flow.checked(checking.ticket, None));
    assert!(matches!(
        flow.stage(),
        Some(Stage::Finished {
            was_stopped: true,
            ..
        })
    ));
    assert_eq!(original(&flow), (None, OriginalTrash::NotAsked, false));
    assert_eq!(flow.trash_original(), None);
}

#[test]
fn a_whole_folder_whose_copying_stopped_or_met_taken_names_is_not_checked() {
    let mut flow = ImportFlow::default();
    let run = whole(&mut flow);
    flow.stop();
    assert!(flow.finish(run.ticket, report(1, &[])));
    assert!(flow.checking().is_none());
    assert_eq!(original(&flow), (None, OriginalTrash::NotAsked, false));
    flow.close();

    let run = whole(&mut flow);
    assert!(flow.finish(run.ticket, report(1, &["A.md"])));
    assert!(flow.checking().is_none());
    assert_eq!(
        flow.choose(ClashChoice::LeaveOut)
            .map(|(run, _)| run.ticket),
        None
    );
    assert_eq!(original(&flow), (None, OriginalTrash::NotAsked, false));
    flow.close();

    // An import the user chose files for has no original.
    let run = started(&mut flow).unwrap();
    assert!(flow.finish(run.ticket, report(1, &[])));
    assert!(matches!(
        flow.stage(),
        Some(Stage::Finished { original: None, .. })
    ));
    assert_eq!(flow.trash_original(), None);
    flow.original_trashed(Ok(()));
}

#[test]
fn a_check_reports_how_far_it_is_every_few_files() {
    let home = TempDir::new().unwrap();
    let (vault, old) = (home.path().join("vault"), home.path().join("old"));
    std::fs::create_dir(&vault).unwrap();
    std::fs::create_dir(&old).unwrap();
    for number in 0..=(PROGRESS_EVERY * 2) {
        std::fs::write(old.join(format!("note-{number}.md")), "text").unwrap();
    }
    let vault = Vault::open(&vault).unwrap();
    copy(
        Import::contents(vault.clone(), &old),
        &AtomicBool::new(false),
        |_| {},
    );
    let mut heard = Vec::new();
    let report = check(
        CopyCheck::of(vault, &old),
        &AtomicBool::new(false),
        |so_far| {
            heard.push(so_far);
        },
    )
    .unwrap();
    assert_eq!(heard, [PROGRESS_EVERY, PROGRESS_EVERY * 2]);
    assert_eq!(
        (report.same, report.differing_count),
        (PROGRESS_EVERY * 2 + 1, 0)
    );
}
