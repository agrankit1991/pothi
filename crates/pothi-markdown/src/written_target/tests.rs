// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `written_target.rs`. As its child module they reach its
//! private items.

use super::*;
use crate::outline;

/// Each link's target as written in `text`, with its spelling, or `None`
/// where it can't be rewritten in place.
fn written(text: &str) -> Vec<Option<(&str, Spelling)>> {
    outline(text)
        .links
        .into_iter()
        .map(|link| {
            link.written
                .map(|written| (&text[written.range], written.spelling))
        })
        .collect()
}

#[test]
fn wikilinks_and_embeds_write_their_target_before_any_heading_or_label() {
    let text = "[[projects/Plan#Steps|the plan]], [[ Plan ]] and ![[Plan]]";
    assert_eq!(
        written(text),
        [
            Some(("projects/Plan", Spelling::Wiki)),
            Some(("Plan", Spelling::Wiki)),
            Some(("Plan", Spelling::Wiki)),
        ]
    );
}

#[test]
fn markdown_links_and_images_write_their_target_as_a_url() {
    let text = "[a](projects/My%20Plan.md#Steps \"title\"), [b](<My Plan.md>), \
                ![c]( pic.png ) and [नोट](नोट.md)";
    assert_eq!(
        written(text),
        [
            Some(("projects/My%20Plan.md", Spelling::Url)),
            Some(("My Plan.md", Spelling::Url)),
            Some(("pic.png", Spelling::Url)),
            Some(("नोट.md", Spelling::Url)),
        ]
    );
}

#[test]
fn labels_with_brackets_and_destinations_with_parentheses_are_found() {
    let text = "[a [b] c](Plan.md), [a \\] b](Plan.md) and [d](Plan(1).md)";
    assert_eq!(
        written(text),
        [
            Some(("Plan.md", Spelling::Url)),
            Some(("Plan.md", Spelling::Url)),
            Some(("Plan(1).md", Spelling::Url)),
        ]
    );
}

#[test]
fn targets_that_cant_be_rewritten_in_place_have_no_place() {
    // A reference link's destination is defined elsewhere; escapes, entities
    // and an encoded `#` read differently from what the note says.
    let text = "[a][ref], [b](Pl\\(an.md), [c](R&amp;D.md) and [d](C%23.md)\n\n\
                [ref]: Plan.md\n";
    assert_eq!(written(text), [None, None, None, None]);
}

#[test]
fn shapes_other_than_a_link_have_no_destination() {
    assert_eq!(destination_start("no label"), None);
    assert_eq!(destination_start("[label] (Plan.md)"), None);
    assert_eq!(destination_start("[unclosed"), None);
    assert_eq!(destination_start("[a\\"), None);
    assert_eq!(bare_destination_len("Plan.md"), 7);
    assert_eq!(bare_destination_len("Plan\\"), 5);
    let source = "[[Plan]]";
    assert_eq!(
        written_target(
            source,
            &(0..99),
            LinkType::WikiLink { has_pothole: false },
            "Plan"
        ),
        None
    );
    assert_eq!(
        written_target(source, &(0..8), LinkType::Reference, "Plan"),
        None
    );
    assert_eq!(
        written_target(
            "[[Plan",
            &(0..6),
            LinkType::WikiLink { has_pothole: false },
            "Plan"
        ),
        None
    );
    assert_eq!(
        written_target("[a](<Plan", &(0..9), LinkType::Inline, "Plan"),
        None
    );
}

#[test]
fn spelled_targets_read_back_as_written() {
    for target in [
        "Plan",
        "projects/My Plan.md",
        "100% (draft) [old].md",
        "R&D <notes>\\x.md",
        "नोट/योजना",
        "café.md",
    ] {
        let url = spell(target, Spelling::Url).unwrap();
        let link = &outline(&format!("[x]({url})")).links[0];
        assert_eq!(link.target, target, "{url}");
        assert!(link.written.is_some(), "{url}");
    }
    assert_eq!(spell("My Plan.md", Spelling::Url).unwrap(), "My%20Plan.md");
    assert_eq!(spell("नोट", Spelling::Url).unwrap(), "नोट");
    assert_eq!(spell("C#.md", Spelling::Url), None);

    let link = &outline("[[projects/My Plan]]").links[0];
    assert_eq!(
        spell(&link.target, Spelling::Wiki).unwrap(),
        "projects/My Plan"
    );
    for unwritable in ["a|b", "a#b", "a[b", "a]b", "a\nb"] {
        assert_eq!(spell(unwritable, Spelling::Wiki), None, "{unwritable:?}");
    }
}
