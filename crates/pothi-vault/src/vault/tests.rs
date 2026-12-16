// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `vault.rs`. As its child module they reach its
//! private items.

use super::*;
#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt, symlink};
use tempfile::TempDir;

/// A vault in a fresh temporary folder, removed when the test ends.
fn vault() -> (TempDir, Vault) {
    let folder = TempDir::new().unwrap();
    let vault = Vault::open(folder.path()).unwrap();
    (folder, vault)
}

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

fn put(vault: &Vault, relative: &str, text: &str) {
    let file = vault.root().join(relative);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn on_disk(vault: &Vault, relative: &str) -> String {
    fs::read_to_string(vault.root().join(relative)).unwrap()
}

/// What a [`Faulty`] layout does wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Fault {
    /// Fails to place an entry whose name starts with this.
    Place(&'static str),
    /// Fails to turn contents into the bytes to store.
    Stored,
    /// Fails to open stored bytes.
    Contents,
    /// Fails to name a new folder.
    NameFolder,
    /// Fails to list a folder whose path on disk ends with this.
    Entries(&'static str),
    /// Lists one more entry in every folder, whose name is no vault path.
    OddName,
}

/// The plain layout with one fault, to reach the failures only a layout
/// that seals names and bytes can give.
#[derive(Debug)]
struct Faulty(Fault);

impl Layout for Faulty {
    fn entries(&self, folder: &Path) -> io::Result<Vec<crate::layout::Listed>> {
        if matches!(self.0, Fault::Entries(end) if folder.ends_with(end)) {
            return Err(io::Error::other("the layout can't list this folder"));
        }
        let mut entries = Plain.entries(folder)?;
        if self.0 == Fault::OddName {
            entries.push(crate::layout::Listed {
                name: "odd/name.md".to_owned(),
                path: folder.join("odd"),
                kind: fs::metadata(folder)?.file_type(),
                modified: None,
            });
        }
        Ok(entries)
    }

    fn place(&self, folder: &Path, name: &str) -> io::Result<PathBuf> {
        if matches!(self.0, Fault::Place(start) if name.starts_with(start)) {
            return Err(io::Error::other("the layout can't place this entry"));
        }
        Plain.place(folder, name)
    }

    fn key(&self) -> Option<&pothi_encryption::VaultKey> {
        Plain.key()
    }

    fn stored<'a>(
        &self,
        name: &str,
        contents: &'a [u8],
    ) -> Result<std::borrow::Cow<'a, [u8]>, EncryptionError> {
        if self.0 == Fault::Stored {
            return Err(EncryptionError::Sealing);
        }
        Plain.stored(name, contents)
    }

    fn contents(&self, stored: Vec<u8>) -> Result<Vec<u8>, EncryptionError> {
        if self.0 == Fault::Contents {
            return Err(EncryptionError::Damaged);
        }
        Plain.contents(stored)
    }

    fn name_folder(&self, folder: &Path, name: &str) -> io::Result<()> {
        if self.0 == Fault::NameFolder {
            return Err(io::Error::other("the layout can't name this folder"));
        }
        Plain.name_folder(folder, name)
    }

    fn rename(&self, source: &Path, folder: &Path, name: &str) -> io::Result<()> {
        Plain.rename(source, folder, name)
    }

    fn remove_empty_folder(&self, folder: &Path) -> io::Result<()> {
        Plain.remove_empty_folder(folder)
    }
}

/// `vault`'s folder through a layout with `fault`.
pub(super) fn faulty(vault: &Vault, fault: Fault) -> Vault {
    Vault {
        folder: vault.folder.clone(),
        root: vault.root.clone(),
        layout: Arc::new(Faulty(fault)),
    }
}

/// Whether `result` is an I/O failure.
fn failed<T>(result: &Result<T, VaultError>) -> bool {
    matches!(result, Err(VaultError::Io { .. }))
}

/// Whether `result` is a failure to seal or open a file.
fn unreadable_file<T>(result: &Result<T, VaultError>) -> bool {
    matches!(result, Err(VaultError::Encryption { .. }))
}

#[test]
fn vaults_on_the_same_folder_are_equal_and_hash_alike() {
    let (folder, vault) = vault();
    let (_other_folder, other) = self::vault();
    let again = Vault::open(folder.path()).unwrap();
    assert_eq!(vault, again);
    assert_ne!(vault, other);
    let hash = |vault: &Vault| {
        let mut hasher = DefaultHasher::new();
        vault.hash(&mut hasher);
        hasher.finish()
    };
    assert_eq!(hash(&vault), hash(&again));
    assert_ne!(hash(&vault), hash(&other));
}

#[test]
fn an_entry_the_layout_cannot_place_fails_and_changes_nothing() {
    let (_folder, vault) = vault();
    put(&vault, "Plan.md", "plan");
    put(&vault, "projects/Old.md", "old");
    let lost = faulty(&vault, Fault::Place("Plan"));
    let plan = path("Plan.md");
    assert!(failed(&lost.read(&plan)));
    assert!(failed(&lost.read_image(&plan)));
    assert!(failed(&lost.overwrite(&plan, "new")));
    assert!(failed(&lost.create_note(&plan)));
    assert!(failed(&lost.create_folder(&path("Planning"))));
    assert!(failed(&lost.rename(&plan, &path("Other.md"))));
    assert!(failed(&lost.move_to_trash(&plan)));
    // A folder that can't be placed fails everything under it.
    let lost = faulty(&vault, Fault::Place("projects"));
    assert!(failed(&lost.read(&path("projects/Old.md"))));
    assert!(failed(&lost.overwrite(&path("projects/Old.md"), "new")));
    assert_eq!(on_disk(&vault, "Plan.md"), "plan");
    assert_eq!(on_disk(&vault, "projects/Old.md"), "old");
    assert_eq!(vault.scan().unwrap().entries().len(), 3);
}

#[test]
fn a_file_the_layout_cannot_seal_or_open_is_reported_and_left_alone() {
    let (_folder, vault) = vault();
    put(&vault, "Plan.md", "plan");
    put(&vault, "shot.png", "pixels");
    let plan = path("Plan.md");
    let fingerprint = vault.read(&plan).unwrap().fingerprint;

    let sealing = faulty(&vault, Fault::Stored);
    assert!(unreadable_file(&sealing.write(&plan, "new", fingerprint)));
    assert!(unreadable_file(&sealing.create_note(&path("New.md"))));
    assert!(!vault.root().join("New.md").exists());

    let opening = faulty(&vault, Fault::Contents);
    assert!(unreadable_file(&opening.read(&plan)));
    assert!(unreadable_file(&opening.read_image(&path("shot.png"))));
    // The check before a save reads the note on disk, so it fails too.
    assert!(unreadable_file(&opening.write(&plan, "new", fingerprint)));
    let shown = opening.read(&plan).unwrap_err().to_string();
    assert!(shown.contains("Plan.md"), "{shown}");

    assert_eq!(on_disk(&vault, "Plan.md"), "plan");
    assert_eq!(leftovers(&vault), [""; 0]);
}

#[test]
fn a_folder_the_layout_cannot_name_is_not_left_behind() {
    let (_folder, vault) = vault();
    let nameless = faulty(&vault, Fault::NameFolder);
    assert!(failed(&nameless.create_folder(&path("projects"))));
    assert!(!vault.root().join("projects").exists());
}

#[test]
fn a_listed_name_that_is_no_vault_path_stays_out_of_the_tree() {
    let (_folder, vault) = vault();
    put(&vault, "projects/Plan.md", "plan");
    let odd = faulty(&vault, Fault::OddName);
    let listed: Vec<String> = odd
        .scan()
        .unwrap()
        .entries()
        .iter()
        .map(|entry| entry.path.to_string())
        .collect();
    assert_eq!(listed, ["projects", "projects/Plan.md"]);
}

/// Files whose names mark them as Pothi's temporary files.
fn leftovers(vault: &Vault) -> Vec<String> {
    fs::read_dir(vault.root())
        .unwrap()
        .flatten()
        .map(|item| item.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".pothi-tmp"))
        .collect()
}

#[test]
fn a_vault_opens_on_a_folder_only() {
    let (folder, vault) = vault();
    assert_eq!(vault.root(), fs::canonicalize(folder.path()).unwrap());

    let missing = Vault::open(&folder.path().join("missing")).unwrap_err();
    assert!(matches!(missing, VaultError::Io { .. }), "{missing}");

    put(&vault, "note.md", "x");
    let file = Vault::open(&folder.path().join("note.md")).unwrap_err();
    assert!(matches!(file, VaultError::NotAFolder(_)), "{file}");
}

#[cfg(unix)]
#[test]
fn scanning_lists_folders_and_notes_and_leaves_out_the_rest() {
    let (outside, other) = vault();
    put(&other, "secret.md", "x");
    let (_folder, vault) = vault();
    put(&vault, "plan.md", "");
    put(&vault, "projects/archive/old.md", "");
    put(&vault, "projects/image.png", "");
    put(&vault, ".obsidian/workspace.md", "");
    put(&vault, ".hidden.md", "");
    fs::create_dir(vault.root().join("empty")).unwrap();
    symlink(outside.path(), vault.root().join("linked-folder")).unwrap();
    symlink(
        outside.path().join("secret.md"),
        vault.root().join("linked.md"),
    )
    .unwrap();

    let tree = vault.scan().unwrap();
    let listed: Vec<(&str, EntryKind)> = tree
        .entries()
        .iter()
        .map(|entry| (entry.path.as_str(), entry.kind))
        .collect();
    assert_eq!(
        listed,
        [
            ("empty", EntryKind::Folder),
            ("projects", EntryKind::Folder),
            ("projects/archive", EntryKind::Folder),
            ("projects/archive/old.md", EntryKind::Note),
            ("projects/image.png", EntryKind::Image),
            ("plan.md", EntryKind::Note),
        ]
    );
}

#[test]
fn images_are_listed_with_notes_and_other_files_are_left_out() {
    let (_folder, vault) = vault();
    for name in [
        "b.PNG", "a.jpg", "c.jpeg", "d.webp", "e.bmp", "f.svg", "g.gif", "h.txt", "i.pdf",
    ] {
        put(&vault, name, "");
    }
    put(&vault, "note.md", "");
    let tree = vault.scan().unwrap();
    let listed: Vec<(&str, EntryKind)> = tree
        .entries()
        .iter()
        .map(|entry| (entry.path.as_str(), entry.kind))
        .collect();
    assert_eq!(
        listed,
        [
            ("a.jpg", EntryKind::Image),
            ("b.PNG", EntryKind::Image),
            ("c.jpeg", EntryKind::Image),
            ("d.webp", EntryKind::Image),
            ("e.bmp", EntryKind::Image),
            ("note.md", EntryKind::Note),
        ]
    );
}

#[cfg(unix)]
#[test]
fn an_image_is_read_whole_inside_the_vault_and_within_its_size() {
    let (outside, other) = vault();
    put(&other, "secret.png", "secret");
    let (_folder, vault) = vault();
    fs::create_dir(vault.root().join("pics")).unwrap();
    fs::write(
        vault.root().join("pics/a.png"),
        [0x89, b'P', b'N', b'G', 0xff],
    )
    .unwrap();
    assert_eq!(
        vault.read_image(&path("pics/a.png")).unwrap(),
        [0x89, b'P', b'N', b'G', 0xff]
    );
    assert!(matches!(
        vault.read_image(&path("missing.png")),
        Err(VaultError::Io { .. })
    ));
    assert!(matches!(
        vault.read_image(&path("pics")),
        Err(VaultError::NotAFile(_))
    ));
    symlink(
        outside.path().join("secret.png"),
        vault.root().join("escape.png"),
    )
    .unwrap();
    assert!(matches!(
        vault.read_image(&path("escape.png")),
        Err(VaultError::OutsideVault(_))
    ));

    // A sparse file: its length passes the limit without using the disk.
    let huge = File::create(vault.root().join("huge.png")).unwrap();
    huge.set_len(MAX_IMAGE_BYTES + 1).unwrap();
    let too_large = vault.read_image(&path("huge.png")).unwrap_err();
    assert!(matches!(too_large, VaultError::TooLarge(_)), "{too_large}");
    assert_eq!(too_large.to_string(), "huge.png is too large to show");
    // Past what any layout stores for an image, the read itself stops.
    huge.set_len(MAX_STORED_BYTES + 1).unwrap();
    let too_large = vault.read_image(&path("huge.png")).unwrap_err();
    assert!(matches!(too_large, VaultError::TooLarge(_)), "{too_large}");
}

#[cfg(unix)]
#[test]
fn an_unreadable_subfolder_is_left_out_with_its_contents() {
    let (_folder, vault) = vault();
    put(&vault, "locked/inside.md", "");
    put(&vault, "open.md", "");
    let locked = vault.root().join("locked");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let tree = vault.scan();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    let tree = tree.unwrap();
    assert_eq!(tree.kind_of(&path("locked")), Some(EntryKind::Folder));
    assert_eq!(tree.kind_of(&path("open.md")), Some(EntryKind::Note));
    // Root can read anything, so the contents only vanish for others.
    if tree.kind_of(&path("locked/inside.md")).is_some() {
        assert!(fs::read_dir(&locked).is_ok());
    }
}

#[test]
fn a_vault_that_vanished_fails_to_scan() {
    let (folder, vault) = vault();
    drop(folder);
    assert!(matches!(vault.scan(), Err(VaultError::Io { .. })));
}

#[cfg(unix)]
#[test]
fn reading_returns_the_text_and_refuses_what_is_not_a_note_inside() {
    let (outside, other) = vault();
    put(&other, "secret.md", "secret");
    let (_folder, vault) = vault();
    put(&vault, "notes/plan.md", "# Plan\n");
    let note = vault.read(&path("notes/plan.md")).unwrap();
    assert_eq!(note.text, "# Plan\n");
    assert_eq!(note.fingerprint, Fingerprint::of(b"# Plan\n"));

    fs::write(vault.root().join("binary.md"), [0xff, 0xfe]).unwrap();
    assert!(matches!(
        vault.read(&path("binary.md")),
        Err(VaultError::NotText(_))
    ));
    assert!(matches!(
        vault.read(&path("missing.md")),
        Err(VaultError::Io { .. })
    ));

    symlink(
        outside.path().join("secret.md"),
        vault.root().join("escape.md"),
    )
    .unwrap();
    let escape = vault.read(&path("escape.md")).unwrap_err();
    assert!(matches!(escape, VaultError::OutsideVault(_)), "{escape}");
    assert_eq!(escape.to_string(), "escape.md leads outside the vault");
}

#[cfg(unix)]
#[test]
fn writing_replaces_the_note_and_keeps_its_permissions() {
    let (_folder, vault) = vault();
    put(&vault, "plan.md", "old");
    let file = vault.root().join("plan.md");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();

    let read = vault.read(&path("plan.md")).unwrap();
    let fingerprint = vault
        .write(&path("plan.md"), "new text", read.fingerprint)
        .unwrap();

    assert_eq!(on_disk(&vault, "plan.md"), "new text");
    assert_eq!(
        vault.read(&path("plan.md")).unwrap().fingerprint,
        fingerprint
    );
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o640
    );
    assert_eq!(leftovers(&vault), Vec::<String>::new());

    // The returned fingerprint is what the next save expects.
    vault.write(&path("plan.md"), "newer", fingerprint).unwrap();
    assert_eq!(on_disk(&vault, "plan.md"), "newer");
}

#[cfg(unix)]
#[test]
fn a_note_changed_or_deleted_on_disk_is_not_overwritten_unasked() {
    let (_folder, vault) = vault();
    put(&vault, "plan.md", "mine");
    let read = vault.read(&path("plan.md")).unwrap();

    put(&vault, "plan.md", "theirs");
    let changed = vault
        .write(&path("plan.md"), "my edit", read.fingerprint)
        .unwrap_err();
    assert!(matches!(changed, VaultError::Changed(_)), "{changed}");
    assert_eq!(on_disk(&vault, "plan.md"), "theirs");

    fs::remove_file(vault.root().join("plan.md")).unwrap();
    let deleted = vault
        .write(&path("plan.md"), "my edit", read.fingerprint)
        .unwrap_err();
    assert!(matches!(deleted, VaultError::Deleted(_)), "{deleted}");
    assert!(!vault.root().join("plan.md").exists());

    // Overwriting is the user's explicit choice, and recreates the note
    // readable by its owner only.
    vault.overwrite(&path("plan.md"), "my edit").unwrap();
    assert_eq!(on_disk(&vault, "plan.md"), "my edit");
    let mode = fs::metadata(vault.root().join("plan.md"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[cfg(unix)]
#[test]
fn writing_never_goes_through_a_link_or_out_of_the_vault() {
    let (outside, other) = vault();
    put(&other, "secret.md", "secret");
    let (_folder, vault) = vault();

    symlink(
        outside.path().join("secret.md"),
        vault.root().join("linked.md"),
    )
    .unwrap();
    let linked = vault.overwrite(&path("linked.md"), "x").unwrap_err();
    assert!(matches!(linked, VaultError::Symlink(_)), "{linked}");

    symlink(outside.path(), vault.root().join("away")).unwrap();
    let away = vault.overwrite(&path("away/new.md"), "x").unwrap_err();
    assert!(matches!(away, VaultError::OutsideVault(_)), "{away}");

    assert_eq!(on_disk(&other, "secret.md"), "secret");
    assert!(!outside.path().join("new.md").exists());
}

#[test]
fn writing_into_a_missing_folder_or_over_a_folder_fails() {
    let (_folder, vault) = vault();
    let missing = vault.overwrite(&path("missing/plan.md"), "x").unwrap_err();
    assert!(matches!(missing, VaultError::Io { .. }), "{missing}");

    fs::create_dir(vault.root().join("folder.md")).unwrap();
    let folder = vault.overwrite(&path("folder.md"), "x").unwrap_err();
    assert!(matches!(folder, VaultError::NotAFile(_)), "{folder}");
    assert!(matches!(
        vault.read(&path("folder.md")),
        Err(VaultError::NotAFile(_))
    ));
    assert_eq!(leftovers(&vault), Vec::<String>::new());
}

#[cfg(unix)]
#[test]
fn an_unreadable_note_fails_the_change_check() {
    let (_folder, vault) = vault();
    put(&vault, "plan.md", "x");
    let read = vault.read(&path("plan.md")).unwrap();
    let file = vault.root().join("plan.md");
    // Writable but not readable: the change check can't read it.
    fs::set_permissions(&file, fs::Permissions::from_mode(0o200)).unwrap();
    let result = vault.write(&path("plan.md"), "y", read.fingerprint);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    // Root reads anything, so the check passes there and the write lands.
    match result {
        Err(error) => assert!(matches!(error, VaultError::Io { .. }), "{error}"),
        Ok(_) => assert_eq!(on_disk(&vault, "plan.md"), "y"),
    }
    assert_eq!(leftovers(&vault), Vec::<String>::new());
}

#[cfg(unix)]
#[test]
fn a_note_in_a_folder_that_cannot_be_searched_reports_an_io_error() {
    let (_folder, vault) = vault();
    put(&vault, "locked/plan.md", "x");
    let locked = vault.root().join("locked");
    // Readable and writable but not searchable: the note's metadata
    // can't be read, which must not pass for "deleted".
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o600)).unwrap();
    let result = vault.overwrite(&path("locked/plan.md"), "y");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    // Root searches any folder, so the write lands there.
    match result {
        Err(error) => assert!(matches!(error, VaultError::Io { .. }), "{error}"),
        Ok(_) => assert_eq!(on_disk(&vault, "locked/plan.md"), "y"),
    }
}

#[cfg(unix)]
#[test]
fn a_read_only_note_is_left_alone() {
    let (_folder, vault) = vault();
    put(&vault, "plan.md", "keep");
    let read = vault.read(&path("plan.md")).unwrap();
    let file = vault.root().join("plan.md");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o444)).unwrap();
    let refused = vault
        .write(&path("plan.md"), "new", read.fingerprint)
        .unwrap_err();
    assert!(matches!(refused, VaultError::ReadOnly(_)), "{refused}");
    assert_eq!(refused.to_string(), "plan.md is read-only");
    let refused = vault.overwrite(&path("plan.md"), "new").unwrap_err();
    assert!(matches!(refused, VaultError::ReadOnly(_)), "{refused}");
    assert_eq!(on_disk(&vault, "plan.md"), "keep");
    assert_eq!(leftovers(&vault), Vec::<String>::new());
}

#[cfg(unix)]
#[test]
fn a_pipe_named_like_a_note_is_refused_rather_than_read_forever() {
    let (_folder, vault) = vault();
    let made = std::process::Command::new("mkfifo")
        .arg(vault.root().join("pipe.md"))
        .status();
    if !made.is_ok_and(|status| status.success()) {
        return; // No mkfifo on this system; the folder case covers the check.
    }
    assert!(matches!(
        vault.read(&path("pipe.md")),
        Err(VaultError::NotAFile(_))
    ));
    assert!(matches!(
        vault.overwrite(&path("pipe.md"), "x"),
        Err(VaultError::NotAFile(_))
    ));
    let made = std::process::Command::new("mkfifo")
        .arg(vault.root().join("pipe.png"))
        .status();
    assert!(made.is_ok_and(|status| status.success()));
    assert!(matches!(
        vault.read_image(&path("pipe.png")),
        Err(VaultError::NotAFile(_))
    ));
}

#[cfg(unix)]
#[test]
fn a_vault_folder_replaced_by_a_link_is_not_written_through() {
    let (outside, _other) = vault();
    let (folder, vault) = vault();
    put(&vault, "sub/a.md", "");
    let moved = folder.path().with_extension("moved");
    fs::rename(vault.root(), &moved).unwrap();
    symlink(outside.path(), vault.root()).unwrap();

    let top = vault.overwrite(&path("top.md"), "x").unwrap_err();
    assert!(matches!(top, VaultError::OutsideVault(_)), "{top}");
    let nested = vault.overwrite(&path("sub/a.md"), "x").unwrap_err();
    assert!(!matches!(nested, VaultError::Changed(_)), "{nested}");
    assert!(!outside.path().join("top.md").exists());
    fs::remove_dir_all(moved).unwrap();
}

/// Desktops often limit a program to 1,024 open files. Scanning keeps
/// one folder open at a time, so a vault with more folders than that
/// still lists every note. (Run under `ulimit -n 256` to see the limit
/// bite on code that holds folders open.)
#[test]
fn a_vault_with_many_folders_lists_every_note() {
    let (_folder, vault) = vault();
    for index in 0..600 {
        put(&vault, &format!("f{index}/note.md"), "");
    }
    let notes = vault
        .scan()
        .unwrap()
        .entries()
        .iter()
        .filter(|entry| entry.kind == EntryKind::Note)
        .count();
    assert_eq!(notes, 600);
}

#[test]
fn locating_turns_a_file_inside_the_vault_into_its_vault_path() {
    let (outside, other) = vault();
    put(&other, "elsewhere.md", "");
    let (_folder, vault) = vault();
    put(&vault, "notes/plan.md", "");
    assert_eq!(
        vault.locate(&vault.root().join("notes/plan.md")),
        Some(path("notes/plan.md"))
    );
    assert_eq!(vault.locate(&outside.path().join("elsewhere.md")), None);
    assert_eq!(vault.locate(&vault.root().join("missing.md")), None);
    assert_eq!(vault.locate(vault.root()), None);
}

#[cfg(unix)]
#[test]
fn a_created_note_is_empty_private_and_never_replaces_anything() {
    let (outside, _other) = vault();
    let (_folder, vault) = vault();
    let fingerprint = vault.create_note(&path("new.md")).unwrap();
    assert_eq!(on_disk(&vault, "new.md"), "");
    assert_eq!(
        vault.read(&path("new.md")).unwrap().fingerprint,
        fingerprint
    );
    let mode = fs::metadata(vault.root().join("new.md"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);

    put(&vault, "plan.md", "keep");
    let taken = vault.create_note(&path("plan.md")).unwrap_err();
    assert!(matches!(taken, VaultError::Exists(_)), "{taken}");
    assert_eq!(taken.to_string(), "plan.md already exists");
    assert_eq!(on_disk(&vault, "plan.md"), "keep");

    // A dangling link is something too, and is never written through.
    symlink(outside.path().join("gone.md"), vault.root().join("link.md")).unwrap();
    assert!(matches!(
        vault.create_note(&path("link.md")),
        Err(VaultError::Exists(_))
    ));
    assert!(!outside.path().join("gone.md").exists());

    assert!(matches!(
        vault.create_note(&path("missing/new.md")),
        Err(VaultError::Io { .. })
    ));
    symlink(outside.path(), vault.root().join("away")).unwrap();
    assert!(matches!(
        vault.create_note(&path("away/new.md")),
        Err(VaultError::OutsideVault(_))
    ));
    assert!(!outside.path().join("new.md").exists());
}

#[test]
fn a_created_file_holds_its_contents_whole_and_leaves_nothing_else_behind() {
    let (_folder, vault) = vault();
    vault.create_folder(&path("pics")).unwrap();

    vault
        .create_file(&path("pics/dot.png"), b"\x89PNG\x00pixels")
        .unwrap();

    assert_eq!(
        vault.read_image(&path("pics/dot.png")).unwrap(),
        b"\x89PNG\x00pixels"
    );
    let names: Vec<_> = fs::read_dir(vault.root().join("pics"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["dot.png"]);

    // A second file of the name is refused, and the first stays as it was.
    let taken = vault.create_file(&path("pics/dot.png"), b"other");
    assert!(matches!(taken, Err(VaultError::Exists(_))));
    assert_eq!(
        vault.read_image(&path("pics/dot.png")).unwrap(),
        b"\x89PNG\x00pixels"
    );
}

#[test]
fn a_created_folder_never_replaces_anything() {
    let (_folder, vault) = vault();
    vault.create_folder(&path("projects")).unwrap();
    vault.create_folder(&path("projects/old")).unwrap();
    assert!(vault.root().join("projects/old").is_dir());

    put(&vault, "plan.md", "keep");
    for taken in ["projects", "plan.md"] {
        assert!(matches!(
            vault.create_folder(&path(taken)),
            Err(VaultError::Exists(_))
        ));
    }
    assert_eq!(on_disk(&vault, "plan.md"), "keep");
    assert!(matches!(
        vault.create_folder(&path("missing/new")),
        Err(VaultError::Io { .. })
    ));
}

#[test]
fn renaming_moves_a_note_or_folder_and_never_replaces_anything() {
    let (_folder, vault) = vault();
    put(&vault, "plan.md", "plan");
    put(&vault, "other.md", "other");
    put(&vault, "projects/old.md", "old");
    fs::create_dir(vault.root().join("archive")).unwrap();

    vault.rename(&path("plan.md"), &path("renamed.md")).unwrap();
    assert_eq!(on_disk(&vault, "renamed.md"), "plan");
    assert!(!vault.root().join("plan.md").exists());

    let taken = vault
        .rename(&path("renamed.md"), &path("other.md"))
        .unwrap_err();
    assert!(matches!(taken, VaultError::Exists(_)), "{taken}");
    assert_eq!(on_disk(&vault, "renamed.md"), "plan");
    assert_eq!(on_disk(&vault, "other.md"), "other");

    // Into another folder, then a folder with its notes.
    vault
        .rename(&path("renamed.md"), &path("projects/plan.md"))
        .unwrap();
    vault
        .rename(&path("projects"), &path("archive/projects"))
        .unwrap();
    assert_eq!(on_disk(&vault, "archive/projects/old.md"), "old");
    assert_eq!(on_disk(&vault, "archive/projects/plan.md"), "plan");
    assert!(!vault.root().join("projects").exists());
}

#[cfg(unix)]
#[test]
fn renaming_refuses_a_folder_into_itself_a_missing_entry_and_the_outside() {
    let (outside, _other) = vault();
    let (_folder, vault) = vault();
    put(&vault, "projects/sub/old.md", "old");
    let into = vault
        .rename(&path("projects"), &path("projects/sub/projects"))
        .unwrap_err();
    assert!(matches!(into, VaultError::IntoItself(_)), "{into}");
    assert_eq!(into.to_string(), "projects can't move into itself");
    assert!(matches!(
        vault.rename(&path("projects"), &path("projects/moved")),
        Err(VaultError::IntoItself(_))
    ));
    assert!(matches!(
        vault.rename(&path("missing.md"), &path("new.md")),
        Err(VaultError::Io { .. })
    ));
    assert!(matches!(
        vault.rename(&path("projects/sub/old.md"), &path("missing/old.md")),
        Err(VaultError::Io { .. })
    ));
    symlink(outside.path(), vault.root().join("away")).unwrap();
    assert!(matches!(
        vault.rename(&path("projects/sub/old.md"), &path("away/old.md")),
        Err(VaultError::OutsideVault(_))
    ));
    assert_eq!(on_disk(&vault, "projects/sub/old.md"), "old");
    assert!(!outside.path().join("old.md").exists());
}

#[cfg(unix)]
#[test]
fn trashing_a_missing_entry_or_through_a_link_fails_before_the_trash() {
    let (outside, other) = vault();
    put(&other, "secret.md", "secret");
    let (_folder, vault) = vault();
    assert!(matches!(
        vault.move_to_trash(&path("missing.md")),
        Err(VaultError::Io { .. })
    ));
    symlink(outside.path(), vault.root().join("away")).unwrap();
    assert!(matches!(
        vault.move_to_trash(&path("away/secret.md")),
        Err(VaultError::OutsideVault(_))
    ));
    assert_eq!(on_disk(&other, "secret.md"), "secret");
}

/// Marks the child process of the trash test and names its vault folder.
const TRASH_CHILD_VAULT: &str = "POTHI_TEST_TRASH_VAULT";
/// Tells that child its trash is unusable, so trashing must fail.
const TRASH_CHILD_FAILS: &str = "POTHI_TEST_TRASH_FAILS";

/// The real trash, kept off the user's own: the test runs itself again as a
/// child process whose `XDG_DATA_HOME` (where the trash crate puts the
/// home trash) is a temporary folder on the same file system as the vault.
// Only the freedesktop.org trash can be pointed at a temporary folder; on
// other systems this would reach the real one.
#[cfg(target_os = "linux")]
#[test]
fn trashing_moves_notes_and_folders_into_the_desktop_trash() {
    if let Some(folder) = std::env::var_os(TRASH_CHILD_VAULT) {
        let vault = Vault::open(Path::new(&folder)).unwrap();
        let result = vault.move_to_trash(&path("plan.md"));
        if std::env::var_os(TRASH_CHILD_FAILS).is_some() {
            let error = result.unwrap_err();
            assert!(matches!(error, VaultError::Trash { .. }), "{error}");
            assert!(
                error
                    .to_string()
                    .starts_with("plan.md could not be moved to the trash: ")
            );
        } else {
            result.unwrap();
            vault.move_to_trash(&path("projects")).unwrap();
        }
        return;
    }

    let root = TempDir::new().unwrap();
    let notes = root.path().join("vault");
    fs::create_dir_all(notes.join("projects")).unwrap();
    fs::write(notes.join("plan.md"), "plan").unwrap();
    fs::write(notes.join("projects/old.md"), "old").unwrap();
    let run_child = |data_home: &Path, fails: bool| {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        child
            .args([
                "--exact",
                "vault::tests::trashing_moves_notes_and_folders_into_the_desktop_trash",
                "--test-threads=1",
            ])
            .env(TRASH_CHILD_VAULT, &notes)
            .env("XDG_DATA_HOME", data_home);
        if fails {
            child.env(TRASH_CHILD_FAILS, "1");
        }
        let output = child.output().unwrap();
        let shown = String::from_utf8_lossy(&output.stdout).into_owned();
        assert!(output.status.success(), "{shown}");
        // A misspelt test name would run nothing and still succeed.
        assert!(shown.contains("test result: ok. 1 passed"), "{shown}");
    };

    // A trash that can't be made leaves the note where it was.
    let blocked = root.path().join("data-file");
    fs::write(&blocked, "").unwrap();
    run_child(&blocked, true);
    assert_eq!(fs::read_to_string(notes.join("plan.md")).unwrap(), "plan");

    let trash = root.path().join("data/Trash");
    run_child(&root.path().join("data"), false);
    assert!(!notes.join("plan.md").exists());
    assert!(!notes.join("projects").exists());
    assert_eq!(
        fs::read_to_string(trash.join("files/plan.md")).unwrap(),
        "plan"
    );
    assert_eq!(
        fs::read_to_string(trash.join("files/projects/old.md")).unwrap(),
        "old"
    );
    let info = fs::read_to_string(trash.join("info/plan.md.trashinfo")).unwrap();
    assert!(info.starts_with("[Trash Info]\nPath=/"), "{info}");
    assert!(info.contains("plan.md\nDeletionDate="), "{info}");
}

#[cfg(unix)]
#[test]
fn creating_or_renaming_into_a_read_only_folder_reports_an_io_error() {
    let (_folder, vault) = vault();
    put(&vault, "plan.md", "plan");
    fs::create_dir(vault.root().join("locked")).unwrap();
    let locked = vault.root().join("locked");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
    let created = vault.create_note(&path("locked/new.md"));
    let renamed = vault.rename(&path("plan.md"), &path("locked/plan.md"));
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    // Root writes into any folder, so both land there.
    if let Err(error) = created {
        assert!(matches!(error, VaultError::Io { .. }), "{error}");
    }
    match renamed {
        Err(error) => {
            assert!(matches!(error, VaultError::Io { .. }), "{error}");
            assert_eq!(on_disk(&vault, "plan.md"), "plan");
        }
        Ok(()) => assert_eq!(on_disk(&vault, "locked/plan.md"), "plan"),
    }
}

#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_listed_still_takes_a_new_note() {
    let (_folder, vault) = vault();
    fs::create_dir(vault.root().join("drop")).unwrap();
    let drop_box = vault.root().join("drop");
    // Writable and searchable but not readable: the note is created, and
    // the folder can't be opened to sync, which is no failure.
    fs::set_permissions(&drop_box, fs::Permissions::from_mode(0o300)).unwrap();
    let created = vault.create_note(&path("drop/new.md"));
    fs::set_permissions(&drop_box, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(created.unwrap(), Fingerprint::of(b""));
    assert_eq!(on_disk(&vault, "drop/new.md"), "");
}

#[test]
fn a_missing_note_is_told_apart_from_other_failures() {
    let folder = TempDir::new().unwrap();
    fs::write(folder.path().join("plan.md"), [0xff, 0xfe]).unwrap();
    let vault = Vault::open(folder.path()).unwrap();
    let missing = vault.read(&VaultPath::new("missing.md").unwrap());
    assert!(missing.is_err_and(|error| error.is_not_found()));
    let binary = vault.read(&VaultPath::new("plan.md").unwrap());
    assert!(binary.is_err_and(|error| !error.is_not_found()));
}

/// Sets when the file at `relative` in `vault` last changed, to `seconds`
/// after the epoch.
fn set_changed(vault: &Vault, relative: &str, seconds: u64) -> std::time::SystemTime {
    let moment = std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
    fs::File::options()
        .write(true)
        .open(vault.root().join(relative))
        .unwrap()
        .set_modified(moment)
        .unwrap();
    moment
}

#[test]
fn a_listing_tells_when_each_file_last_changed_and_no_folders_time() {
    let (_folder, vault) = vault();
    put(&vault, "plan.md", "");
    put(&vault, "projects/chart.png", "");
    let plan = set_changed(&vault, "plan.md", 1_000_000);
    let chart = set_changed(&vault, "projects/chart.png", 2_000_000);
    let tree = vault.scan().unwrap();
    let modified: Vec<(&str, Option<std::time::SystemTime>)> = tree
        .entries()
        .iter()
        .map(|entry| (entry.path.as_str(), entry.modified))
        .collect();
    assert_eq!(
        modified,
        [
            ("projects", None),
            ("projects/chart.png", Some(chart)),
            ("plan.md", Some(plan)),
        ]
    );
    // The latest first puts the image's folder first all the same.
    let newest = tree.in_order(crate::TreeOrder::NewestFirst);
    let newest: Vec<&str> = newest
        .entries()
        .iter()
        .map(|entry| entry.path.as_str())
        .collect();
    assert_eq!(newest, ["projects", "projects/chart.png", "plan.md"]);
}
