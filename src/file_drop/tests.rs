// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `file_drop.rs`. As its child module they reach its
//! private items.

use super::*;
use pothi_vault::Entry;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

#[test]
fn a_uri_list_gives_its_file_paths_decoded_and_skips_the_rest() {
    let list = "# dragged\r\nfile:///home/me/notes/My%20plan.md\r\nhttps://example.com/x\r\n\r\nfile:///tmp/a.md\n";
    assert_eq!(
        DroppedFiles::from_uri_list(list),
        DroppedFiles(vec![
            PathBuf::from("/home/me/notes/My plan.md"),
            PathBuf::from("/tmp/a.md"),
        ])
    );
    let bytes = (b"file:///tmp/a.md".to_vec(), URI_LIST.to_owned());
    assert_eq!(
        DroppedFiles::try_from(bytes),
        Ok(DroppedFiles(vec![PathBuf::from("/tmp/a.md")]))
    );
    assert!(DroppedFiles::try_from((vec![0xff], URI_LIST.to_owned())).is_err());
    assert_eq!(DroppedFiles::allowed().as_ref(), [URI_LIST.to_owned()]);
}

#[test]
fn dropped_notes_in_the_vault_become_shortest_links_and_the_rest_is_left_out() {
    let entries = vec![
        Entry {
            path: path("plan.md"),
            kind: EntryKind::Note,
        },
        Entry {
            path: path("projects"),
            kind: EntryKind::Folder,
        },
        Entry {
            path: path("projects/Roadmap.md"),
            kind: EntryKind::Note,
        },
    ];
    let tree = Tree::from_entries(entries);
    let index = Index::new([(path("plan.md"), ""), (path("projects/Roadmap.md"), "")]);
    let root = Path::new("/vault");
    let files = DroppedFiles(vec![
        PathBuf::from("/vault/projects/Roadmap.md"),
        PathBuf::from("/elsewhere/x.md"),
        PathBuf::from("/vault/projects"),
        PathBuf::from("/vault/missing.md"),
        PathBuf::from("/vault/plan.md"),
    ]);
    assert_eq!(
        links_for(&files, root, &tree, &index, &path("plan.md")).as_deref(),
        Some("[[Roadmap]] [[plan]]")
    );
    let outside = DroppedFiles(vec![PathBuf::from("/elsewhere/x.md")]);
    assert_eq!(
        links_for(&outside, root, &tree, &index, &path("plan.md")),
        None
    );
}
