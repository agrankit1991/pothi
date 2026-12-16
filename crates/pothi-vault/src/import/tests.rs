// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `import.rs`: imports into plain and encrypted vaults on
//! temporary folders, to hold that an import copies what a vault lists,
//! replaces nothing, and says what it passed over.

use super::*;
use crate::{Password, Stretching};
#[cfg(unix)]
use std::os::unix::ffi::OsStrExt;
#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt, symlink};
#[cfg(unix)]
use std::os::unix::net::UnixListener;
use tempfile::TempDir;

/// A plain vault and a folder outside it to import from, both in one
/// temporary folder that is removed when the test ends.
fn plain() -> (TempDir, Vault, PathBuf) {
    let home = TempDir::new().unwrap();
    fs::create_dir(home.path().join("vault")).unwrap();
    let vault = Vault::open(&home.path().join("vault")).unwrap();
    let outside = outside(&home);
    (home, vault, outside)
}

/// An encrypted vault, locked with next to no stretching, and a folder
/// outside it to import from.
fn encrypted() -> (TempDir, Vault, PathBuf) {
    let home = TempDir::new().unwrap();
    let (vault, _) = Vault::create_encrypted(
        &home.path().join("vault"),
        &Password::new("correct horse".to_owned()),
        Stretching::Minimal,
    )
    .unwrap();
    let outside = outside(&home);
    (home, vault, outside)
}

fn outside(home: &TempDir) -> PathBuf {
    let outside = home.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::canonicalize(outside).unwrap()
}

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

/// Writes `contents` to `relative` under `folder`, folders included.
fn put(folder: &Path, relative: &str, contents: &[u8]) -> PathBuf {
    let file = folder.join(relative);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, contents).unwrap();
    file
}

/// Runs `import` to its end.
fn run(mut import: Import) -> ImportReport {
    while import.step() {}
    import.into_report()
}

/// Every entry of `vault`, in tree order.
fn listed(vault: &Vault) -> Vec<String> {
    vault
        .scan()
        .unwrap()
        .entries()
        .iter()
        .map(|entry| entry.path.to_string())
        .collect()
}

/// The file name and reason of each entry `report` lists as left out,
/// sorted by name.
fn left_out(report: &ImportReport) -> Vec<(String, LeftOutReason)> {
    let mut entries: Vec<_> = report
        .left_out
        .iter()
        .map(|entry| {
            let name = entry.from_chosen.to_string_lossy();
            (name.into_owned(), entry.reason.clone())
        })
        .collect();
    entries.sort_by(|one, other| one.0.cmp(&other.0));
    entries
}

/// Every file under `folder`, read as bytes.
fn files_under(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files = Vec::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(next) = pending.pop() {
        for entry in fs::read_dir(next).unwrap().flatten() {
            if entry.file_type().unwrap().is_dir() {
                pending.push(entry.path());
            } else {
                files.push((entry.path(), fs::read(entry.path()).unwrap()));
            }
        }
    }
    files
}

#[test]
fn a_folder_comes_in_under_its_name_with_its_structure_and_the_originals_stay() {
    let (_home, vault, outside) = plain();
    put(&outside, "research/Plan.md", b"# Plan");
    put(&outside, "research/health/Sleep.md", b"sleep well");
    put(&outside, "research/health/chart.PNG", b"\x89PNG chart");
    fs::create_dir(outside.join("research/empty")).unwrap();
    let before = files_under(&outside);

    let report = run(Import::of(
        vault.clone(),
        vec![outside.join("research")],
        None,
    ));

    assert_eq!(
        listed(&vault),
        [
            "research",
            "research/empty",
            "research/health",
            "research/health/chart.PNG",
            "research/health/Sleep.md",
            "research/Plan.md",
        ]
    );
    assert_eq!(
        vault.read(&path("research/Plan.md")).unwrap().text,
        "# Plan"
    );
    assert_eq!(
        vault
            .read_image(&path("research/health/chart.PNG"))
            .unwrap(),
        b"\x89PNG chart"
    );
    assert_eq!((report.notes, report.images, report.folders), (2, 1, 3));
    assert_eq!(report.brought_in(), 6);
    assert_eq!(report.clashes, []);
    assert_eq!(report.left_out_count, 0);
    assert_eq!(files_under(&outside), before);
}

#[cfg(unix)]
#[test]
fn chosen_files_go_into_the_folder_named_and_are_private_to_their_owner() {
    let (_home, vault, outside) = plain();
    vault.create_folder(&path("inbox")).unwrap();
    let note = put(&outside, "Idea.md", b"an idea");
    let image = put(&outside, "photo.jpg", b"jpeg bytes");

    let report = run(Import::of(
        vault.clone(),
        vec![note, image],
        Some(&path("inbox")),
    ));

    assert_eq!(
        listed(&vault),
        ["inbox", "inbox/Idea.md", "inbox/photo.jpg"]
    );
    assert_eq!((report.notes, report.images, report.folders), (1, 1, 0));
    let mode = fs::metadata(vault.root().join("inbox/Idea.md"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn an_encrypted_vault_takes_an_import_and_nothing_readable_reaches_its_folder() {
    let (_home, vault, outside) = encrypted();
    put(&outside, "diary/Monday.md", b"dear diary, a secret day");
    put(&outside, "diary/sketch.png", b"sketch pixels here");

    let report = run(Import::of(vault.clone(), vec![outside.join("diary")], None));

    assert_eq!(
        listed(&vault),
        ["diary", "diary/Monday.md", "diary/sketch.png"]
    );
    assert_eq!(
        vault.read(&path("diary/Monday.md")).unwrap().text,
        "dear diary, a secret day"
    );
    assert_eq!(
        vault.read_image(&path("diary/sketch.png")).unwrap(),
        b"sketch pixels here"
    );
    assert_eq!((report.notes, report.images, report.folders), (1, 1, 1));
    for (file, bytes) in files_under(vault.folder()) {
        let shown = file.strip_prefix(vault.folder()).unwrap().to_string_lossy();
        for secret in [
            "Monday.md",
            "a secret day",
            "sketch.png",
            "sketch pixels",
            "diary",
        ] {
            assert!(!shown.contains(secret), "{secret} names {shown}");
            assert!(
                !bytes
                    .windows(secret.len())
                    .any(|window| window == secret.as_bytes()),
                "{secret} is readable in {shown}"
            );
        }
    }
}

#[test]
fn a_taken_name_is_a_clash_and_what_is_in_the_vault_stays() {
    let (_home, vault, outside) = plain();
    put(&outside, "notes/Plan.md", b"incoming plan");
    put(&outside, "notes/New.md", b"new");
    vault.create_folder(&path("notes")).unwrap();
    vault
        .create_file(&path("notes/Plan.md"), b"the plan kept")
        .unwrap();

    let report = run(Import::of(vault.clone(), vec![outside.join("notes")], None));

    assert_eq!(listed(&vault), ["notes", "notes/New.md", "notes/Plan.md"]);
    assert_eq!(
        vault.read(&path("notes/Plan.md")).unwrap().text,
        "the plan kept"
    );
    // The folder was already there: merged into, and not counted.
    assert_eq!((report.notes, report.images, report.folders), (1, 0, 0));
    assert_eq!(
        report.clashes,
        [Clash {
            source: outside.join("notes/Plan.md"),
            from_chosen: PathBuf::from("notes/Plan.md"),
            path: path("notes/Plan.md"),
        }]
    );
    assert_eq!(report.left_out_count, 0);

    // The same import again brings nothing in and changes nothing.
    let again = run(Import::of(vault.clone(), vec![outside.join("notes")], None));
    assert_eq!(again.brought_in(), 0);
    assert_eq!(again.clashes.len(), 2);
    assert_eq!(listed(&vault), ["notes", "notes/New.md", "notes/Plan.md"]);
}

#[test]
fn clashing_files_kept_come_in_under_the_first_free_numbered_name() {
    let (_home, vault, outside) = encrypted();
    let note = put(&outside, "Plan.md", b"second plan");
    let image = put(&outside, "map.v2.png", b"second map");
    vault.create_file(&path("Plan.md"), b"first plan").unwrap();
    vault.create_file(&path("Plan 1.md"), b"another").unwrap();
    vault
        .create_file(&path("map.v2.png"), b"first map")
        .unwrap();
    let report = run(Import::of(vault.clone(), vec![note, image], None));
    assert_eq!(report.clashes.len(), 2);

    let kept = run(Import::beside(vault.clone(), report.clashes));

    assert_eq!((kept.notes, kept.images), (1, 1));
    assert_eq!(kept.clashes, []);
    assert_eq!(
        listed(&vault),
        [
            "map.v2 1.png",
            "map.v2.png",
            "Plan 1.md",
            "Plan 2.md",
            "Plan.md"
        ]
    );
    assert_eq!(vault.read(&path("Plan.md")).unwrap().text, "first plan");
    assert_eq!(vault.read(&path("Plan 2.md")).unwrap().text, "second plan");
    assert_eq!(
        vault.read_image(&path("map.v2 1.png")).unwrap(),
        b"second map"
    );
}

#[test]
fn a_kept_file_takes_its_own_name_when_that_became_free() {
    let (_home, vault, outside) = plain();
    let source = put(&outside, "Plan.md", b"plan");
    let clash = Clash {
        source,
        from_chosen: PathBuf::from("drafts/Plan.md"),
        path: path("Plan.md"),
    };

    let kept = run(Import::beside(vault.clone(), vec![clash]));

    assert_eq!(kept.notes, 1);
    assert_eq!(listed(&vault), ["Plan.md"]);
}

#[test]
fn a_kept_file_is_left_out_when_every_numbered_name_is_taken() {
    let (_home, vault, outside) = plain();
    let source = put(&outside, "Plan.md", b"one more");
    vault.create_file(&path("Plan.md"), b"").unwrap();
    for number in 1..=LAST_NUMBER {
        vault
            .create_file(&path(&format!("Plan {number}.md")), b"")
            .unwrap();
    }
    let clash = Clash {
        source,
        from_chosen: PathBuf::from("drafts/Plan.md"),
        path: path("Plan.md"),
    };

    let kept = run(Import::beside(vault.clone(), vec![clash]));

    assert_eq!(kept.brought_in(), 0);
    assert_eq!(
        left_out(&kept),
        [("drafts/Plan.md".to_owned(), LeftOutReason::NameTaken)]
    );
}

#[cfg(target_os = "linux")]
#[test]
fn what_a_vault_does_not_list_is_left_out_with_its_reason() {
    let (home, vault, outside) = plain();
    put(&outside, "mixed/Note.md", b"kept");
    put(&outside, "mixed/.hidden.md", b"hidden");
    put(&outside, "mixed/.git/config", b"git");
    put(&outside, "mixed/paper.pdf", b"pdf");
    put(&outside, "mixed/taken/Inside.md", b"never read");
    fs::write(
        outside
            .join("mixed")
            .join(OsStr::from_bytes(b"odd-\xff.md")),
        b"odd",
    )
    .unwrap();
    symlink(outside.join("mixed/Note.md"), outside.join("mixed/link.md")).unwrap();
    symlink(home.path(), outside.join("mixed/linked-folder")).unwrap();
    let _socket = UnixListener::bind(outside.join("mixed/socket.md")).unwrap();
    fs::File::create(outside.join("mixed/huge.png"))
        .unwrap()
        .set_len(MAX_IMAGE_BYTES + 1)
        .unwrap();
    // A file in the vault has the name of a folder to bring in.
    vault.create_folder(&path("mixed")).unwrap();
    vault.create_file(&path("mixed/taken"), b"").unwrap();

    let report = run(Import::of(
        vault.clone(),
        vec![outside.join("mixed"), outside.join("missing.md")],
        None,
    ));

    assert_eq!(listed(&vault), ["mixed", "mixed/Note.md"]);
    assert_eq!(report.notes, 1);
    assert_eq!(report.clashes, []);
    let reasons = left_out(&report);
    let failed: Vec<_> = reasons
        .iter()
        .filter(|(_, reason)| matches!(reason, LeftOutReason::Failed(_)))
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(failed, ["missing.md"]);
    let others: Vec<_> = reasons
        .into_iter()
        .filter(|(_, reason)| !matches!(reason, LeftOutReason::Failed(_)))
        .collect();
    assert_eq!(
        others,
        [
            ("mixed/.git".to_owned(), LeftOutReason::Hidden),
            ("mixed/.hidden.md".to_owned(), LeftOutReason::Hidden),
            ("mixed/huge.png".to_owned(), LeftOutReason::TooLarge),
            ("mixed/link.md".to_owned(), LeftOutReason::Link),
            ("mixed/linked-folder".to_owned(), LeftOutReason::Link),
            ("mixed/odd-\u{fffd}.md".to_owned(), LeftOutReason::BadName),
            ("mixed/paper.pdf".to_owned(), LeftOutReason::Unsupported),
            ("mixed/socket.md".to_owned(), LeftOutReason::Unsupported),
            ("mixed/taken".to_owned(), LeftOutReason::NameTaken),
        ]
    );
    assert_eq!(report.left_out_count, 10);
}

#[cfg(unix)]
#[test]
fn a_link_its_user_chose_is_followed_and_comes_in_under_the_links_name() {
    let (_home, vault, outside) = plain();
    put(&outside, "real/2024/Note.md", b"linked to");
    symlink(outside.join("real/2024"), outside.join("notes")).unwrap();
    symlink(outside.join("real/2024/Note.md"), outside.join("Chosen.md")).unwrap();

    let report = run(Import::of(
        vault.clone(),
        vec![outside.join("notes"), outside.join("Chosen.md")],
        None,
    ));

    assert_eq!(listed(&vault), ["notes", "notes/Note.md", "Chosen.md"]);
    assert_eq!(vault.read(&path("Chosen.md")).unwrap().text, "linked to");
    assert_eq!(report.left_out_count, 0);
}

#[test]
fn a_vault_is_never_copied_into_itself() {
    let home = TempDir::new().unwrap();
    let holder = fs::canonicalize(home.path()).unwrap().join("holder");
    fs::create_dir_all(holder.join("vault")).unwrap();
    let vault = Vault::open(&holder.join("vault")).unwrap();
    vault.create_folder(&path("notes")).unwrap();
    vault.create_file(&path("notes/Plan.md"), b"plan").unwrap();

    let report = run(Import::of(
        vault.clone(),
        vec![
            vault.folder().join("notes"),
            vault.folder().join("notes/Plan.md"),
            holder,
        ],
        Some(&path("notes")),
    ));

    assert_eq!(report.brought_in(), 0);
    assert_eq!(report.left_out_count, 3);
    assert!(
        report
            .left_out
            .iter()
            .all(|entry| entry.reason == LeftOutReason::InsideVault)
    );
    assert_eq!(listed(&vault), ["notes", "notes/Plan.md"]);
}

#[cfg(target_os = "linux")]
#[test]
fn a_source_with_no_usable_name_is_left_out_before_any_step() {
    let (_home, vault, outside) = plain();
    let odd = outside.join(OsStr::from_bytes(b"\xff.md"));
    fs::write(&odd, b"odd").unwrap();

    let mut import = Import::of(vault, vec![odd, PathBuf::from("/")], None);

    assert_eq!(import.report().left_out_count, 2);
    assert!(!import.step());
    // Each is known by its name, and the one with none by its whole path.
    let known_by: Vec<_> = import
        .report()
        .left_out
        .iter()
        .map(|entry| entry.from_chosen.clone())
        .collect();
    assert_eq!(
        known_by,
        [
            PathBuf::from("/"),
            PathBuf::from(OsStr::from_bytes(b"\xff.md"))
        ]
    );
    assert!(
        import
            .into_report()
            .left_out
            .iter()
            .all(|entry| entry.reason == LeftOutReason::BadName)
    );
}

#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_made_or_read_is_reported_and_the_rest_goes_on() {
    let (_home, vault, outside) = plain();
    put(&outside, "locked/Secret.md", b"unread");
    put(&outside, "open/Note.md", b"read");
    put(&outside, "Lone.md", b"lone");
    fs::set_permissions(outside.join("locked"), fs::Permissions::from_mode(0o000)).unwrap();

    let report = run(Import::of(
        vault.clone(),
        vec![outside.join("locked"), outside.join("open")],
        None,
    ));
    // The folder `nowhere` is not in the vault, so nothing can go into it.
    let nowhere = run(Import::of(
        vault.clone(),
        vec![outside.join("Lone.md"), outside.join("open")],
        Some(&path("nowhere")),
    ));

    fs::set_permissions(outside.join("locked"), fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(listed(&vault), ["locked", "open", "open/Note.md"]);
    assert_eq!(report.left_out_count, 1);
    assert!(matches!(
        &report.left_out[0],
        LeftOut { source, reason: LeftOutReason::Failed(_), .. } if source.ends_with("locked")
    ));
    assert_eq!(nowhere.brought_in(), 0);
    assert_eq!(nowhere.left_out_count, 2);
    assert!(
        nowhere
            .left_out
            .iter()
            .all(|entry| matches!(entry.reason, LeftOutReason::Failed(_)))
    );
}

#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_opened_is_reported() {
    let (_home, vault, outside) = plain();
    let unreadable = put(&outside, "Closed.md", b"closed");
    fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o000)).unwrap();

    let report = run(Import::of(vault.clone(), vec![unreadable], None));

    assert_eq!(listed(&vault), [] as [String; 0]);
    assert!(matches!(
        report.left_out[0].reason,
        LeftOutReason::Failed(_)
    ));
}

#[test]
fn a_report_lists_a_bounded_number_of_left_out_entries_and_counts_them_all() {
    let (_home, vault, outside) = plain();
    for number in 0..LISTED_LEFT_OUT + 5 {
        put(&outside, &format!("papers/{number:03}.pdf"), b"");
    }

    let mut report = run(Import::of(
        vault.clone(),
        vec![outside.join("papers")],
        None,
    ));

    assert_eq!(report.left_out.len(), LISTED_LEFT_OUT);
    assert_eq!(report.left_out_count, LISTED_LEFT_OUT + 5);
    assert_eq!(report.folders, 1);

    // A later import's work adds up, within the same bound.
    put(&outside, "More.md", b"more");
    put(&outside, "more.txt", b"");
    let later = run(Import::of(
        vault,
        vec![
            outside.join("More.md"),
            outside.join("more.txt"),
            outside.join("papers"),
        ],
        None,
    ));
    assert_eq!(
        (later.notes, later.left_out_count),
        (1, LISTED_LEFT_OUT + 6)
    );
    report.absorb(later);
    assert_eq!((report.notes, report.folders), (1, 1));
    assert_eq!(report.left_out.len(), LISTED_LEFT_OUT);
    assert_eq!(report.left_out_count, 2 * LISTED_LEFT_OUT + 11);
}

#[test]
fn a_folders_contents_come_in_at_the_top_level_under_the_same_paths() {
    let (_home, vault, outside) = encrypted();
    put(&outside, "plan.md", b"plan");
    put(&outside, "projects/idea.md", b"idea");
    put(&outside, "pics/dot.png", &[1, 2, 3]);
    put(&outside, ".hidden/config", b"x");
    put(&outside, "tickets.pdf", b"%PDF");

    let report = run(Import::contents(vault.clone(), &outside));
    assert_eq!((report.notes, report.images, report.folders), (2, 1, 2));
    assert_eq!(
        listed(&vault),
        [
            "pics",
            "pics/dot.png",
            "projects",
            "projects/idea.md",
            "plan.md"
        ]
    );
    assert_eq!(
        left_out(&report),
        [
            (".hidden".to_owned(), LeftOutReason::Hidden),
            ("tickets.pdf".to_owned(), LeftOutReason::Unsupported),
        ]
    );
    assert!(vault.file_holds(&path("projects/idea.md"), b"idea"));
    assert!(!vault.file_holds(&path("projects/idea.md"), b"other"));
    assert!(!vault.file_holds(&path("missing.md"), b""));
    // The originals stay.
    assert_eq!(fs::read(outside.join("plan.md")).unwrap(), b"plan");
}

#[test]
fn a_folder_that_cannot_be_read_is_the_one_entry_left_out_of_its_contents() {
    let (_home, vault, outside) = plain();
    let missing = outside.join("missing");
    let report = run(Import::contents(vault, &missing));
    assert_eq!(report.brought_in(), 0);
    assert_eq!(report.left_out_count, 1);
    assert_eq!(report.left_out[0].source, missing);
    assert!(matches!(
        report.left_out[0].reason,
        LeftOutReason::Failed(_)
    ));
}
