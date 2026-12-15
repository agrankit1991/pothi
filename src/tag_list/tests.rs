// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `tag_list.rs`. As its child module they reach its
//! private items.

use super::*;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

/// An index of notes given as (path, text).
fn index(notes: &[(&str, &str)]) -> Index {
    Index::new(notes.iter().map(|&(note, text)| (path(note), text)))
}

/// Each row's name and count, with the notes shown under an opened one.
fn told<'a>(rows: &'a [TagRow<'a>]) -> Vec<(&'a str, usize, Option<Vec<&'a str>>)> {
    rows.iter()
        .map(|row| {
            let shown = row
                .opened
                .as_ref()
                .map(|opened| opened.shown.iter().map(|note| note.as_str()).collect());
            (row.name, row.notes, shown)
        })
        .collect()
}

#[test]
fn every_tag_is_listed_and_the_opened_one_shows_its_notes() {
    let index = index(&[
        ("a.md", "#Work"),
        ("b.md", "#work #idea"),
        ("c.md", "plain"),
    ]);
    let mut tags = TagList::default();
    assert_eq!(
        told(&tags.rows(&index)),
        [("idea", 1, None), ("Work", 2, None)]
    );

    tags.toggle("work");
    assert_eq!(
        told(&tags.rows(&index)),
        [("idea", 1, None), ("Work", 2, Some(vec!["a.md", "b.md"]))]
    );
    // Another tag opens in its place.
    tags.toggle("idea");
    assert_eq!(
        told(&tags.rows(&index)),
        [("idea", 1, Some(vec!["b.md"])), ("Work", 2, None)]
    );
    // The open tag closes, however its letters are cased.
    tags.toggle("IDEA");
    assert_eq!(
        told(&tags.rows(&index)),
        [("idea", 1, None), ("Work", 2, None)]
    );

    tags.toggle("work");
    tags.forget();
    assert_eq!(tags.rows(&index)[1].opened, None);
    assert_eq!(tags.rows(&Index::default()).len(), 0);
}

#[test]
fn a_tag_of_many_notes_shows_the_first_and_counts_the_rest() {
    let notes: Vec<(String, &str)> = (0..SHOWN_NOTES + 3)
        .map(|number| (format!("n{number:03}.md"), "#many"))
        .collect();
    let index = Index::new(notes.iter().map(|(note, text)| (path(note), *text)));
    let mut tags = TagList::default();
    tags.toggle("many");
    let rows = tags.rows(&index);
    let opened = rows[0].opened.as_ref().expect("the tag is open");
    assert_eq!(rows[0].notes, SHOWN_NOTES + 3);
    assert_eq!(opened.shown.len(), SHOWN_NOTES);
    assert_eq!(opened.shown[0].as_str(), "n000.md");
    assert_eq!(opened.more, 3);
}
