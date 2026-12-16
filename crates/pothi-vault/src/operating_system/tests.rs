// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `operating_system.rs` and the module of the system the
//! tests run on. As its child module they reach its private items.

use super::*;
use std::io::{Read, Write};
use tempfile::TempDir;

/// The rename for systems without one that refuses to replace refuses
/// too, and fails rather than guesses when it can't look.
#[test]
fn renaming_after_checking_never_replaces_either() {
    let folder = TempDir::new().unwrap();
    let root = folder.path();
    fs::write(root.join("a.md"), "a").unwrap();
    fs::write(root.join("b.md"), "b").unwrap();
    let taken = rename_after_checking(&root.join("a.md"), &root.join("b.md")).unwrap_err();
    assert_eq!(taken.kind(), io::ErrorKind::AlreadyExists);
    rename_after_checking(&root.join("a.md"), &root.join("c.md")).unwrap();
    assert_eq!(fs::read_to_string(root.join("c.md")).unwrap(), "a");
    // Under a file, the target can't be looked up: no rename happens.
    let unchecked = rename_after_checking(&root.join("b.md"), &root.join("c.md").join("inside.md"))
        .unwrap_err();
    assert_ne!(unchecked.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(root.join("b.md")).unwrap(), "b");
}

#[test]
fn a_rename_moves_a_file_and_never_replaces_one() {
    let folder = TempDir::new().unwrap();
    let root = folder.path();
    fs::write(root.join("a.md"), "a").unwrap();
    fs::write(root.join("b.md"), "b").unwrap();
    let taken = rename_without_replacing(&root.join("a.md"), &root.join("b.md")).unwrap_err();
    assert_eq!(taken.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(root.join("b.md")).unwrap(), "b");
    rename_without_replacing(&root.join("a.md"), &root.join("c.md")).unwrap();
    assert_eq!(fs::read_to_string(root.join("c.md")).unwrap(), "a");
    assert!(!root.join("a.md").exists());
}

/// `renameat2` answers a folder moved into itself with `EINVAL`, as a file
/// system without `RENAME_NOREPLACE` answers the flag, so this takes the
/// fallback, which fails the same way.
#[cfg(target_os = "linux")]
#[test]
fn a_rename_refused_as_invalid_falls_back_and_still_fails() {
    let folder = TempDir::new().unwrap();
    let root = folder.path();
    fs::create_dir(root.join("projects")).unwrap();
    fs::write(root.join("projects/old.md"), "old").unwrap();
    let refused =
        rename_without_replacing(&root.join("projects"), &root.join("projects/inner")).unwrap_err();
    assert_eq!(
        refused.raw_os_error(),
        Some(rustix::io::Errno::INVAL.raw_os_error())
    );
    assert_eq!(
        fs::read_to_string(root.join("projects/old.md")).unwrap(),
        "old"
    );
}

#[test]
fn random_bytes_fill_what_they_are_given_anew_each_time() {
    let mut first = [0_u8; 32];
    let mut second = [0_u8; 32];
    random_bytes(&mut first).unwrap();
    random_bytes(&mut second).unwrap();
    assert_ne!(first, [0_u8; 32]);
    assert_ne!(first, second);
}

#[test]
fn a_private_file_is_made_once_and_never_in_anothers_place() {
    let folder = TempDir::new().unwrap();
    let place = folder.path().join("out.md");
    create_private_file(&place)
        .unwrap()
        .write_all(b"text")
        .unwrap();
    let taken = create_private_file(&place).unwrap_err();
    assert_eq!(taken.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(&place).unwrap(), "text");
}

#[test]
fn a_file_opens_as_itself_and_a_missing_one_fails() {
    let folder = TempDir::new().unwrap();
    let place = folder.path().join("note.md");
    fs::write(&place, "text").unwrap();
    let mut read = String::new();
    open_as_itself(&place)
        .unwrap()
        .read_to_string(&mut read)
        .unwrap();
    assert_eq!(read, "text");
    let missing = open_as_itself(&folder.path().join("none.md")).unwrap_err();
    assert_eq!(missing.kind(), io::ErrorKind::NotFound);
}

#[cfg(unix)]
mod on_unix {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn folders_and_files_are_their_owners_alone() {
        let folder = TempDir::new().unwrap();
        let made = folder.path().join("made");
        private_folders().create(&made).unwrap();
        let bits = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(bits(&made), 0o700);
        drop(create_private_file(&made.join("file")).unwrap());
        assert_eq!(bits(&made.join("file")), 0o600);
    }

    #[test]
    fn a_link_is_never_opened_or_written_through() {
        let folder = TempDir::new().unwrap();
        let root = folder.path();
        fs::write(root.join("real.md"), "real").unwrap();
        symlink(root.join("real.md"), root.join("link.md")).unwrap();
        assert!(open_as_itself(&root.join("link.md")).is_err());
        symlink(root.join("nowhere.md"), root.join("dangling.md")).unwrap();
        let taken = create_private_file(&root.join("dangling.md")).unwrap_err();
        assert_eq!(taken.kind(), io::ErrorKind::AlreadyExists);
        assert!(!root.join("nowhere.md").exists());
    }

    #[test]
    fn a_file_put_in_anothers_place_has_another_number() {
        let folder = TempDir::new().unwrap();
        let root = folder.path();
        fs::write(root.join("a.md"), "a").unwrap();
        fs::write(root.join("b.md"), "b").unwrap();
        let number = |name: &str| file_number(&fs::metadata(root.join(name)).unwrap());
        assert_ne!(number("a.md"), number("b.md"));
        assert_eq!(number("a.md"), number("a.md"));
    }
}
