// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `dialect.rs`. As its child module they reach its private
//! items.

use super::*;
use pulldown_cmark::{Alignment, Event, LinkType, Tag};

fn starts(text: &str) -> Vec<Tag<'_>> {
    parse(text)
        .filter_map(|(event, _)| match event {
            Event::Start(tag) => Some(tag),
            _ => None,
        })
        .collect()
}

#[test]
fn wikilinks_embeds_and_strikethrough_are_part_of_the_dialect() {
    let tags = starts("[[Note#Part|shown]] ![[Picture]] ~~gone~~");
    assert!(matches!(
        &tags[1],
        Tag::Link { link_type: LinkType::WikiLink { has_pothole: true }, dest_url, .. }
            if dest_url.as_ref() == "Note#Part"
    ));
    assert!(matches!(
        &tags[2],
        Tag::Image { link_type: LinkType::WikiLink { .. }, dest_url, .. }
            if dest_url.as_ref() == "Picture"
    ));
    assert!(matches!(tags[3], Tag::Strikethrough));
}

#[test]
fn task_lists_are_part_of_the_dialect() {
    let markers: Vec<(bool, std::ops::Range<usize>)> =
        parse("- [ ] open\n- [x] done\n- [X] too\n- [] not")
            .filter_map(|(event, range)| match event {
                Event::TaskListMarker(done) => Some((done, range)),
                _ => None,
            })
            .collect();
    assert_eq!(markers, [(false, 2..5), (true, 13..16), (true, 24..27)]);
}

#[test]
fn tables_are_part_of_the_dialect() {
    let text = "| Name | Age |\n|:--|--:|\n| **Asha** | 31 |\nlast | row | more\n\nafter";
    let cells: Vec<&str> = parse(text)
        .filter_map(|(event, range)| match event {
            Event::Start(Tag::TableCell) => Some(&text[range]),
            _ => None,
        })
        .collect();
    // A row holds as many cells as the header; the rest of it is dropped.
    assert_eq!(
        cells,
        [" Name ", " Age ", " **Asha** ", " 31 ", "last ", " row "]
    );
    let tags = starts(text);
    assert!(matches!(
        &tags[0],
        Tag::Table(columns) if columns[..] == [Alignment::Left, Alignment::Right]
    ));
    assert!(tags.iter().any(|tag| matches!(tag, Tag::Strong)));
}

#[test]
fn a_pipe_in_a_cell_ends_it_unless_escaped() {
    let link = |text: &str| {
        starts(text)
            .iter()
            .any(|tag| matches!(tag, Tag::Link { .. }))
    };
    assert!(!link("| a |\n|---|\n| [[Note|shown]] |"));
    assert!(link("| a |\n|---|\n| [[Note\\|shown]] |"));
    assert!(link("| a |\n|---|\n| [[Note]] |"));
}

#[test]
fn a_wikilink_in_a_cell_names_its_note_without_the_escape() {
    let named = |text: &str| -> Vec<String> {
        starts(text)
            .into_iter()
            .filter_map(|tag| match tag {
                Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. } => {
                    Some(dest_url.to_string())
                }
                _ => None,
            })
            .collect()
    };
    let table =
        "| a | b |\n|---|---|\n| [[Note\\|shown]] | ![[Pic.png\\|200]] |\n| [[Plain]] | [x](y) |";
    assert_eq!(named(table), ["Note", "Pic.png", "Plain", "y"]);
    // After the table a backslash is the link's own again.
    assert_eq!(named("| a |\n|---|\n\n[[Note\\|shown]]"), ["Note\\"]);
}

#[test]
fn footnotes_are_not_part_of_the_dialect() {
    let tags = starts("note[^1]\n\n[^1]: x");
    assert!(
        tags.iter()
            .all(|tag| !matches!(tag, Tag::FootnoteDefinition(_))),
        "{tags:?}"
    );
}

fn headings(text: &str) -> usize {
    starts(text)
        .iter()
        .filter(|tag| matches!(tag, Tag::Heading { .. }))
        .count()
}

#[test]
fn a_lone_dash_under_an_items_text_starts_no_heading() {
    for note in [
        "- a\n    - ",
        "- a\n    -\n",
        "- a\n  -",
        "1. a\n   b\n     -  \r\n",
        "- > a\n  > -",
    ] {
        assert_eq!(headings(note), 0, "{note:?}");
        assert!(starts(note).contains(&Tag::Paragraph), "{note:?}");
    }
}

#[test]
fn other_headings_stay_headings() {
    for note in [
        "a\n-",
        "- a\n  --",
        "- a\n  ===",
        "- ## -",
        "- a\n  - b\n\n  ## c",
    ] {
        assert_eq!(headings(note), 1, "{note:?}");
    }
    // Every event keeps its range in the note.
    let note = "- a\n    - \n\nb\n-";
    let ends: Vec<_> = parse(note)
        .filter_map(|(event, range)| match event {
            Event::End(end) => Some((end, range)),
            _ => None,
        })
        .collect();
    assert!(
        ends.contains(&(pulldown_cmark::TagEnd::Paragraph, 2..11)),
        "{ends:?}"
    );
    assert!(
        ends.contains(&(
            pulldown_cmark::TagEnd::Heading(pulldown_cmark::HeadingLevel::H2),
            12..15
        )),
        "{ends:?}"
    );
}
