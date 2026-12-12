// SPDX-License-Identifier: MIT OR Apache-2.0

//! The vault on disk: listing its notes, reading them, and writing them
//! without ever leaving a note half-written or overwriting another
//! program's changes unasked.

use crate::{Entry, EntryKind, Tree, VaultError, VaultPath};
use std::fs::{self, File};
use std::hash::{DefaultHasher, Hasher};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// A folder of markdown notes that Pothi works in.
///
/// Every path it takes is a [`VaultPath`], and every file it reads or writes
/// is checked to lie inside the folder after symbolic links are resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vault {
    /// The vault folder, canonical: absolute, with links resolved.
    root: PathBuf,
}

/// A fingerprint of a note's bytes as read or written, to tell later whether
/// the note on disk is still the same.
///
/// Fingerprints compare only within one run of the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Version {
    length: usize,
    hash: u64,
}

impl Version {
    fn of(bytes: &[u8]) -> Self {
        let mut hasher = DefaultHasher::new();
        hasher.write(bytes);
        Self {
            length: bytes.len(),
            hash: hasher.finish(),
        }
    }
}

/// A note's text, with the version to hand back when saving it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// The note's markdown.
    pub text: String,
    /// What the note on disk was when read.
    pub version: Version,
}

impl Vault {
    /// Opens `folder` as a vault.
    ///
    /// # Errors
    ///
    /// [`VaultError::Io`] when the folder can't be resolved (it is missing,
    /// say), and [`VaultError::NotAFolder`] when it is a file.
    pub fn open(folder: &Path) -> Result<Self, VaultError> {
        let shown = folder.display().to_string();
        let root = fs::canonicalize(folder).map_err(|source| VaultError::io(&shown, source))?;
        if root.is_dir() {
            Ok(Self { root })
        } else {
            Err(VaultError::NotAFolder(shown))
        }
    }

    /// The vault folder: absolute, with links resolved.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The vault path of `file`, a path on disk, when it lies inside the
    /// vault; for opening a note named on the command line.
    #[must_use]
    pub fn locate(&self, file: &Path) -> Option<VaultPath> {
        let real = fs::canonicalize(file).ok()?;
        let relative = real.strip_prefix(&self.root).ok()?;
        let parts: Option<Vec<&str>> = relative.iter().map(|part| part.to_str()).collect();
        VaultPath::new(&parts?.join("/")).ok()
    }

    /// Lists the vault's folders and markdown notes.
    ///
    /// Hidden entries (names starting with `.`, such as `.git` or
    /// `.obsidian`), symbolic links, names that are not UTF-8 and other kinds
    /// of file are left out. A subfolder that can't be read is left out with
    /// its contents.
    ///
    /// # Errors
    ///
    /// [`VaultError::Io`] when the vault folder itself can't be read.
    pub fn scan(&self) -> Result<Tree, VaultError> {
        let mut entries = Vec::new();
        // Folders wait as paths, not open handles: each is read to the end
        // before the next opens, so a vault with thousands of folders never
        // runs into the limit on open files.
        let mut pending = vec![(self.root.clone(), None::<VaultPath>)];
        while let Some((directory, folder)) = pending.pop() {
            let listing = match fs::read_dir(&directory) {
                Ok(listing) => listing,
                Err(source) if folder.is_none() => {
                    return Err(VaultError::io(self.root.display().to_string(), source));
                }
                Err(_) => continue,
            };
            for item in listing.flatten() {
                let Some(path) = entry_path(&item, folder.as_ref()) else {
                    continue;
                };
                let Ok(file_type) = item.file_type() else {
                    continue;
                };
                if file_type.is_dir() {
                    pending.push((item.path(), Some(path.clone())));
                    entries.push(Entry {
                        path,
                        kind: EntryKind::Folder,
                    });
                } else if file_type.is_file() && path.is_note() {
                    entries.push(Entry {
                        path,
                        kind: EntryKind::Note,
                    });
                }
            }
        }
        Ok(Tree::from_entries(entries))
    }

    /// Reads the note at `path`.
    ///
    /// # Errors
    ///
    /// [`VaultError::OutsideVault`] when a symbolic link leads out of the
    /// vault, [`VaultError::NotAFile`] for a folder, pipe or device (reading
    /// a pipe would wait forever), [`VaultError::NotText`] when the bytes are
    /// not UTF-8, and [`VaultError::Io`] when the file can't be read.
    pub fn read(&self, path: &VaultPath) -> Result<Note, VaultError> {
        let file = fs::canonicalize(path.under(&self.root)).map_err(io_at(path))?;
        if !file.starts_with(&self.root) {
            return Err(VaultError::OutsideVault(path.to_string()));
        }
        if !fs::metadata(&file).map_err(io_at(path))?.is_file() {
            return Err(VaultError::NotAFile(path.to_string()));
        }
        let bytes = fs::read(&file).map_err(io_at(path))?;
        let version = Version::of(&bytes);
        let text = String::from_utf8(bytes).map_err(|_| VaultError::NotText(path.to_string()))?;
        Ok(Note { text, version })
    }

    /// Saves `text` as the note at `path`, provided the note on disk is still
    /// the `expected` version that was read. Returns the new version.
    ///
    /// # Errors
    ///
    /// [`VaultError::Changed`] or [`VaultError::Deleted`] when the note on
    /// disk changed or vanished since it was read (nothing is written; save
    /// with [`overwrite`](Self::overwrite) when the user chooses to), plus the
    /// errors of [`overwrite`](Self::overwrite).
    pub fn write(
        &self,
        path: &VaultPath,
        text: &str,
        expected: Version,
    ) -> Result<Version, VaultError> {
        self.save(path, text, Some(expected))
    }

    /// Saves `text` as the note at `path` whatever is on disk now, creating
    /// the note when it is missing. Returns the new version.
    ///
    /// The write is atomic: the text goes to a temporary file in the note's
    /// folder, is synced to disk, and replaces the note in one rename, so a
    /// crash leaves either the old note or the new one. The checks on the
    /// note on disk run after the slow part, just before the rename, so
    /// another program's change can slip in only between a few system calls.
    /// A replaced note keeps its permission bits; a created one is readable
    /// and writable by its owner only. The rename gives the note a new file,
    /// so other hard links to it keep the old text, and its owner, extended
    /// attributes and ACLs are those of a new file.
    ///
    /// # Errors
    ///
    /// [`VaultError::OutsideVault`] when the note's folder, or the vault
    /// folder itself, now leads out of the vault; [`VaultError::Symlink`] when
    /// the note is a symbolic link; [`VaultError::NotAFile`] when it is a
    /// folder, pipe or device; [`VaultError::ReadOnly`] when it has no write
    /// permission; and [`VaultError::Io`] when the folder is missing or a
    /// write fails.
    pub fn overwrite(&self, path: &VaultPath, text: &str) -> Result<Version, VaultError> {
        self.save(path, text, None)
    }

    fn save(
        &self,
        path: &VaultPath,
        text: &str,
        expected: Option<Version>,
    ) -> Result<Version, VaultError> {
        let folder = self.folder_of(path)?;
        let target = folder.join(path.name());
        let existing = existing_note(path, &target)?;

        let mut temporary = tempfile::Builder::new()
            .prefix(".")
            .suffix(".pothi-tmp")
            .tempfile_in(&folder)
            .map_err(io_at(path))?;
        temporary.write_all(text.as_bytes()).map_err(io_at(path))?;
        if let Some(metadata) = &existing {
            let permissions = metadata.permissions();
            temporary
                .as_file()
                .set_permissions(permissions)
                .map_err(io_at(path))?;
        }
        temporary.as_file().sync_all().map_err(io_at(path))?;

        // The text is safely on disk; now check the note as close to the
        // rename as possible. Returning drops the temporary file.
        let existing = existing_note(path, &target)?;
        if let Some(expected) = expected {
            if existing.is_none() {
                return Err(VaultError::Deleted(path.to_string()));
            }
            if Version::of(&fs::read(&target).map_err(io_at(path))?) != expected {
                return Err(VaultError::Changed(path.to_string()));
            }
        }
        temporary
            .persist(&target)
            .map_err(|error| VaultError::io(path.as_str(), error.error))?;
        // The rename is durable once the folder is synced too. Some systems
        // can't sync a folder; the note is already complete either way.
        if let Ok(folder) = File::open(&folder) {
            folder.sync_all().ok();
        }
        Ok(Version::of(text.as_bytes()))
    }

    /// The folder that holds the note at `path`, resolved now, so a folder
    /// (or the vault itself) replaced by a link to elsewhere is caught.
    fn folder_of(&self, path: &VaultPath) -> Result<PathBuf, VaultError> {
        let folder = path
            .parent()
            .map_or_else(|| self.root.clone(), |parent| parent.under(&self.root));
        let folder = fs::canonicalize(folder).map_err(io_at(path))?;
        if folder.starts_with(&self.root) {
            Ok(folder)
        } else {
            Err(VaultError::OutsideVault(path.to_string()))
        }
    }
}

/// What is at `target` now, provided Pothi may replace it: nothing, or a
/// regular file with write permission.
fn existing_note(path: &VaultPath, target: &Path) -> Result<Option<fs::Metadata>, VaultError> {
    match fs::symlink_metadata(target) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            Err(VaultError::Symlink(path.to_string()))
        }
        Ok(metadata) if !metadata.is_file() => Err(VaultError::NotAFile(path.to_string())),
        Ok(metadata) if metadata.permissions().readonly() => {
            Err(VaultError::ReadOnly(path.to_string()))
        }
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(VaultError::io(path.as_str(), error)),
    }
}

/// The vault path of a listed item, when it belongs in the tree: not hidden,
/// not a link, and named in UTF-8.
fn entry_path(item: &fs::DirEntry, folder: Option<&VaultPath>) -> Option<VaultPath> {
    let name = item.file_name();
    let name = name.to_str()?;
    if name.starts_with('.') || item.file_type().ok()?.is_symlink() {
        return None;
    }
    match folder {
        Some(folder) => folder.join(name).ok(),
        None => VaultPath::new(name).ok(),
    }
}

/// Wraps an I/O failure on the note at `path`.
fn io_at(path: &VaultPath) -> impl FnOnce(io::Error) -> VaultError + '_ {
    move |source| VaultError::io(path.as_str(), source)
}

#[cfg(test)]
mod tests {
    use super::*;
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
                ("plan.md", EntryKind::Note),
            ]
        );
    }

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

    #[test]
    fn reading_returns_the_text_and_refuses_what_is_not_a_note_inside() {
        let (outside, other) = vault();
        put(&other, "secret.md", "secret");
        let (_folder, vault) = vault();
        put(&vault, "notes/plan.md", "# Plan\n");
        let note = vault.read(&path("notes/plan.md")).unwrap();
        assert_eq!(note.text, "# Plan\n");
        assert_eq!(note.version, Version::of(b"# Plan\n"));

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

    #[test]
    fn writing_replaces_the_note_and_keeps_its_permissions() {
        let (_folder, vault) = vault();
        put(&vault, "plan.md", "old");
        let file = vault.root().join("plan.md");
        fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();

        let read = vault.read(&path("plan.md")).unwrap();
        let version = vault
            .write(&path("plan.md"), "new text", read.version)
            .unwrap();

        assert_eq!(on_disk(&vault, "plan.md"), "new text");
        assert_eq!(vault.read(&path("plan.md")).unwrap().version, version);
        assert_eq!(
            fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o640
        );
        assert_eq!(leftovers(&vault), Vec::<String>::new());

        // The returned version is what the next save expects.
        vault.write(&path("plan.md"), "newer", version).unwrap();
        assert_eq!(on_disk(&vault, "plan.md"), "newer");
    }

    #[test]
    fn a_note_changed_or_deleted_on_disk_is_not_overwritten_unasked() {
        let (_folder, vault) = vault();
        put(&vault, "plan.md", "mine");
        let read = vault.read(&path("plan.md")).unwrap();

        put(&vault, "plan.md", "theirs");
        let changed = vault
            .write(&path("plan.md"), "my edit", read.version)
            .unwrap_err();
        assert!(matches!(changed, VaultError::Changed(_)), "{changed}");
        assert_eq!(on_disk(&vault, "plan.md"), "theirs");

        fs::remove_file(vault.root().join("plan.md")).unwrap();
        let deleted = vault
            .write(&path("plan.md"), "my edit", read.version)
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

    #[test]
    fn an_unreadable_note_fails_the_change_check() {
        let (_folder, vault) = vault();
        put(&vault, "plan.md", "x");
        let read = vault.read(&path("plan.md")).unwrap();
        let file = vault.root().join("plan.md");
        // Writable but not readable: the change check can't read it.
        fs::set_permissions(&file, fs::Permissions::from_mode(0o200)).unwrap();
        let result = vault.write(&path("plan.md"), "y", read.version);
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        // Root reads anything, so the check passes there and the write lands.
        match result {
            Err(error) => assert!(matches!(error, VaultError::Io { .. }), "{error}"),
            Ok(_) => assert_eq!(on_disk(&vault, "plan.md"), "y"),
        }
        assert_eq!(leftovers(&vault), Vec::<String>::new());
    }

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

    #[test]
    fn a_read_only_note_is_left_alone() {
        let (_folder, vault) = vault();
        put(&vault, "plan.md", "keep");
        let read = vault.read(&path("plan.md")).unwrap();
        let file = vault.root().join("plan.md");
        fs::set_permissions(&file, fs::Permissions::from_mode(0o444)).unwrap();
        let refused = vault
            .write(&path("plan.md"), "new", read.version)
            .unwrap_err();
        assert!(matches!(refused, VaultError::ReadOnly(_)), "{refused}");
        assert_eq!(refused.to_string(), "plan.md is read-only");
        let refused = vault.overwrite(&path("plan.md"), "new").unwrap_err();
        assert!(matches!(refused, VaultError::ReadOnly(_)), "{refused}");
        assert_eq!(on_disk(&vault, "plan.md"), "keep");
        assert_eq!(leftovers(&vault), Vec::<String>::new());
    }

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
    }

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
}
