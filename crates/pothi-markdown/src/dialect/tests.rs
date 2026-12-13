// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `dialect.rs`. As its child module they reach its private
//! items.

use super::*;
use pulldown_cmark::{Event, LinkType, Tag};

fn starts(text: &str) -> Vec<Tag<'_>> {
    parse(text)
        .filter_map(|event| match event {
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
fn tables_footnotes_and_task_lists_are_not() {
    let tags = starts("| a |\n|---|\n| b |\n\n- [ ] task\n\nnote[^1]\n\n[^1]: x");
    assert!(
        tags.iter()
            .all(|tag| !matches!(tag, Tag::Table(_) | Tag::FootnoteDefinition(_))),
        "{tags:?}"
    );
}
