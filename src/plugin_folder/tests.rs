// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `plugin_folder.rs`, on temporary folders.

use super::*;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

fn name(name: &str) -> PluginName {
    PluginName::new(name).unwrap()
}

#[test]
fn the_plugins_folder_is_pothis_own_in_the_data_folder() {
    assert!(path().is_some_and(|path| path.ends_with("pothi/plugins")));
}

#[test]
fn a_plugins_file_is_read_by_its_name() {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("tasks.wasm"), b"bytes").unwrap();
    assert_eq!(read(folder.path(), &name("tasks")), Ok(b"bytes".to_vec()));
    assert_eq!(read(folder.path(), &name("other")), Err(Unread::Missing));
    let nowhere = folder.path().join("no such folder");
    assert_eq!(read(&nowhere, &name("tasks")), Err(Unread::Missing));
}

#[cfg(unix)]
#[test]
fn only_a_plain_file_is_read() {
    let folder = tempfile::tempdir().unwrap();
    fs::create_dir(folder.path().join("folder.wasm")).unwrap();
    assert_eq!(read(folder.path(), &name("folder")), Err(Unread::NotAFile));
    // A link is not followed, wherever it leads.
    fs::write(folder.path().join("real.wasm"), b"bytes").unwrap();
    std::os::unix::fs::symlink(
        folder.path().join("real.wasm"),
        folder.path().join("link.wasm"),
    )
    .unwrap();
    assert_eq!(read(folder.path(), &name("link")), Err(Unread::NotAFile));
}

#[test]
fn a_file_too_large_is_not_read() {
    let folder = tempfile::tempdir().unwrap();
    let file = fs::File::create(folder.path().join("huge.wasm")).unwrap();
    // A hole of that length: nothing is written.
    file.set_len(MAX_BYTES + 1).unwrap();
    assert_eq!(read(folder.path(), &name("huge")), Err(Unread::TooLarge));
    file.set_len(MAX_BYTES).unwrap();
    assert!(read(folder.path(), &name("huge")).is_ok_and(|bytes| bytes.len() as u64 == MAX_BYTES));
}

#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_read_says_why() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("locked.wasm");
    fs::write(&file, b"bytes").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    assert_eq!(
        read(folder.path(), &name("locked")),
        Err(Unread::Failed(io::ErrorKind::PermissionDenied))
    );
}

#[cfg(unix)]
#[test]
fn the_folders_plugins_are_its_plain_wasm_files_with_a_plugins_name() {
    let folder = tempfile::tempdir().unwrap();
    for file in ["tasks.wasm", "clock.wasm", "Loud.wasm", "notes.txt", "wasm"] {
        fs::write(folder.path().join(file), b"bytes").unwrap();
    }
    fs::create_dir(folder.path().join("folder.wasm")).unwrap();
    std::os::unix::fs::symlink(
        folder.path().join("tasks.wasm"),
        folder.path().join("linked.wasm"),
    )
    .unwrap();
    assert_eq!(names(folder.path()), [name("clock"), name("tasks")]);
    assert_eq!(names(&folder.path().join("no such folder")), []);
}

#[test]
fn a_folder_full_of_plugins_is_listed_up_to_a_bound() {
    let folder = tempfile::tempdir().unwrap();
    for number in 0..MAX_LISTED + 5 {
        fs::write(folder.path().join(format!("p{number:03}.wasm")), b"").unwrap();
    }
    let listed = names(folder.path());
    assert_eq!(listed.len(), MAX_LISTED);
    assert_eq!(listed[0], name("p000"));
}
