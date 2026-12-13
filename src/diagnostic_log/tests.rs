// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `diagnostic_log.rs`. As its child module they reach its
//! private items.

use super::*;
use tracing_subscriber::util::SubscriberInitExt as _;

fn log_text(folder: &Path, name: &str) -> String {
    fs::read_to_string(folder.join(name)).unwrap_or_default()
}

/// Every record Pothi's code makes on this thread while `work` runs, down
/// to debug level, as the log file holds them: for tests that hold what
/// the log may never say.
pub(crate) fn recorded(work: impl FnOnce()) -> String {
    let temporary = tempfile::tempdir().unwrap();
    let folder = temporary.path().join("log");
    let (subscriber, _) = Setup::new(Some("pothi=debug"), Some(&folder)).into_subscriber(io::sink);
    {
        let _default = subscriber.set_default();
        work();
    }
    log_text(&folder, FILE_NAME)
}

#[test]
fn kept_records_reach_the_file_bridged_ones_too_and_the_filter_holds_back_the_rest() {
    let temporary = tempfile::tempdir().unwrap();
    let folder = temporary.path().join("state/pothi");
    let setup = Setup::new(Some(" warn,pothi=debug "), Some(&folder));
    let (subscriber, problems) = setup.into_subscriber(io::sink);
    assert_eq!(problems, Vec::<String>::new());
    {
        let _default = subscriber.set_default();
        tracing::debug!(target: "pothi::session", "kept for pothi");
        tracing::debug!(target: "elsewhere", "held back");
        tracing::warn!(target: "elsewhere", "a warning");
        log::warn!(target: "libcosmic::widget", "bridged from log");
    }
    let text = log_text(&folder, FILE_NAME);
    for kept in ["kept for pothi", "a warning", "bridged from log"] {
        assert!(text.contains(kept), "{kept} in {text}");
    }
    assert!(!text.contains("held back"), "{text}");
}

#[test]
fn an_unset_or_refused_filter_keeps_warnings_and_says_why() {
    let temporary = tempfile::tempdir().unwrap();
    for setting in [None, Some(""), Some("pothi=loudest")] {
        let setup = Setup::new(setting, Some(temporary.path()));
        let (subscriber, problems) = setup.into_subscriber(io::sink);
        assert_eq!(
            problems.len(),
            usize::from(setting.is_some_and(|text| !text.is_empty()))
        );
        let _default = subscriber.set_default();
        tracing::info!(target: "pothi", "information");
        tracing::warn!(target: "pothi", "warning");
    }
    let text = log_text(temporary.path(), FILE_NAME);
    assert!(!text.contains("information"), "{text}");
    assert_eq!(text.matches("warning").count(), 3, "{text}");
    let refused = Setup::new(Some("pothi=loudest"), Some(temporary.path())).problems;
    assert!(
        refused[0].contains("POTHI_LOG=\"pothi=loudest\" was refused"),
        "{refused:?}"
    );
}

#[test]
fn without_a_usable_folder_the_log_keeps_to_the_terminal_and_says_why() {
    let temporary = tempfile::tempdir().unwrap();
    let blocked = temporary.path().join("a file");
    fs::write(&blocked, "").unwrap();
    let setup = Setup::new(None, Some(&blocked.join("pothi")));
    assert!(setup.file.is_none());
    assert!(
        setup.problems[0].starts_with("the log file couldn't be opened"),
        "{:?}",
        setup.problems
    );
    let setup = Setup::new(None, None);
    assert!(setup.file.is_none());
    assert_eq!(
        setup.problems,
        ["this platform has no folder for the log file"]
    );
}

#[test]
fn a_full_file_is_kept_once_and_a_fresh_one_starts() {
    let temporary = tempfile::tempdir().unwrap();
    let file = LogFile::open(temporary.path(), 20).unwrap();
    for record in ["first record\n", "second record\n", "third record\n"] {
        (&file).write_all(record.as_bytes()).unwrap();
    }
    (&file).flush().unwrap();
    assert_eq!(log_text(temporary.path(), FILE_NAME), "third record\n");
    assert_eq!(
        log_text(temporary.path(), PREVIOUS_FILE_NAME),
        "second record\n"
    );
    // A record larger than the cap still goes into an empty file whole.
    let file = LogFile::open(&temporary.path().join("big"), 4).unwrap();
    (&file).write_all(b"longer than the cap\n").unwrap();
    assert_eq!(
        log_text(&temporary.path().join("big"), FILE_NAME),
        "longer than the cap\n"
    );
}

#[test]
fn reopening_appends_to_the_file_and_counts_what_it_holds() {
    let temporary = tempfile::tempdir().unwrap();
    (&LogFile::open(temporary.path(), 30).unwrap())
        .write_all(b"from before\n")
        .unwrap();
    let file = LogFile::open(temporary.path(), 30).unwrap();
    (&file).write_all(b"and now\n").unwrap();
    assert_eq!(
        log_text(temporary.path(), FILE_NAME),
        "from before\nand now\n"
    );
    (&file).write_all(b"one record too many\n").unwrap();
    assert_eq!(
        log_text(temporary.path(), PREVIOUS_FILE_NAME),
        "from before\nand now\n"
    );
}

#[cfg(unix)]
#[test]
fn the_folder_and_file_are_the_users_alone() {
    use std::os::unix::fs::PermissionsExt as _;
    let temporary = tempfile::tempdir().unwrap();
    let folder = temporary.path().join("pothi");
    LogFile::open(&folder, FILE_CAP).unwrap();
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&folder), 0o700);
    assert_eq!(mode(&folder.join(FILE_NAME)), 0o600);
}

#[test]
fn starting_installs_the_log_for_the_process_and_records_panics() {
    // The one test that starts the process-wide log: from here on, other
    // tests' records also reach this throwaway file.
    let temporary = tempfile::tempdir().unwrap();
    let folder = temporary.path().join("pothi");
    start(Some("pothi=loudest"), Some(&folder), io::sink).unwrap();
    let caught = std::panic::catch_unwind(|| panic!("a panic for the log"));
    assert!(caught.is_err());
    let text = log_text(&folder, FILE_NAME);
    assert!(
        text.contains("POTHI_LOG=\"pothi=loudest\" was refused"),
        "{text}"
    );
    assert!(text.contains("a panic for the log"), "{text}");
    assert!(
        start(None, None, io::sink).is_err(),
        "a second start is refused"
    );
}
