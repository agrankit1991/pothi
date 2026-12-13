// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `layout.rs`. As its child module they reach its private
//! items.

use super::*;
use tempfile::TempDir;

/// The rename for file systems without `RENAME_NOREPLACE` refuses to
/// replace too, and fails rather than guesses when it can't look.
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
    let unchecked =
        rename_after_checking(&root.join("b.md"), &root.join("c.md/inside.md")).unwrap_err();
    assert_ne!(unchecked.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(root.join("b.md")).unwrap(), "b");
}

/// `renameat2` answers a folder moved into itself with `EINVAL`, as a file
/// system without `RENAME_NOREPLACE` answers the flag, so this takes the
/// fallback, which fails the same way.
#[test]
fn a_rename_refused_as_invalid_falls_back_and_still_fails() {
    let folder = TempDir::new().unwrap();
    let root = folder.path();
    fs::create_dir(root.join("projects")).unwrap();
    fs::write(root.join("projects/old.md"), "old").unwrap();
    let refused =
        rename_without_replacing(&root.join("projects"), &root.join("projects/inner")).unwrap_err();
    assert_eq!(refused.raw_os_error(), Some(Errno::INVAL.raw_os_error()));
    assert_eq!(
        fs::read_to_string(root.join("projects/old.md")).unwrap(),
        "old"
    );
}
