// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `dialect.rs`. As its child module they reach its private
//! items.

use super::*;
use pulldown_cmark::{Event, LinkType, Tag};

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
fn tables_and_footnotes_are_not() {
    let tags = starts("| a |\n|---|\n| b |\n\nnote[^1]\n\n[^1]: x");
    assert!(
        tags.iter()
            .all(|tag| !matches!(tag, Tag::Table(_) | Tag::FootnoteDefinition(_))),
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
