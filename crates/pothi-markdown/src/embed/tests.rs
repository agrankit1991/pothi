// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `embed.rs`. As its child module they reach its private
//! items.

use super::*;
use crate::parse;
use pulldown_cmark::{Event, Tag, TagEnd};

/// Every embed in `text`, read from parsed events as the editor reads them.
fn embeds(text: &str) -> Vec<Option<Embed>> {
    let mut found = Vec::new();
    let mut open: Option<(LinkType, String, String)> = None;
    for (event, _) in parse(text) {
        match event {
            Event::Start(Tag::Image {
                link_type,
                dest_url,
                ..
            }) => open = Some((link_type, dest_url.to_string(), String::new())),
            Event::Text(words) => {
                if let Some((_, _, label)) = &mut open {
                    label.push_str(&words);
                }
            }
            Event::End(TagEnd::Image) => {
                if let Some((link_type, destination, label)) = open.take() {
                    found.push(embed(link_type, &destination, &label));
                }
            }
            _ => {}
        }
    }
    found
}

fn in_vault(target: &str, width: Option<u32>) -> Embed {
    Embed {
        source: EmbedSource::Vault(target.to_owned()),
        heading: None,
        width,
    }
}

#[test]
fn an_embed_keeps_the_heading_it_names() {
    assert_eq!(
        embeds("![[Plan#Next steps]] ![[Plan#Goals|300]] ![a](Plan.md#Later) ![[Plan#]]"),
        [
            Some(Embed {
                heading: Some("Next steps".to_owned()),
                ..in_vault("Plan", None)
            }),
            Some(Embed {
                heading: Some("Goals".to_owned()),
                ..in_vault("Plan", Some(300))
            }),
            Some(Embed {
                heading: Some("Later".to_owned()),
                ..in_vault("Plan.md", None)
            }),
            Some(in_vault("Plan", None)),
        ]
    );
}

#[test]
fn wikilink_embeds_name_a_file_and_may_ask_for_a_width() {
    assert_eq!(
        embeds(
            "![[Shot.png]] ![[pics/Shot.png|300]] ![[Shot.png|300x200]] ![[Shot.png|a caption]]"
        ),
        [
            Some(in_vault("Shot.png", None)),
            Some(in_vault("pics/Shot.png", Some(300))),
            Some(in_vault("Shot.png", Some(300))),
            Some(in_vault("Shot.png", None)),
        ]
    );
}

#[test]
fn markdown_images_are_decoded_and_take_a_width_after_their_alt_text() {
    assert_eq!(
        embeds("![a shot](pics/My%20Shot.png) ![shot|250](<pics/My Shot.png>) ![](Shot.png#part)"),
        [
            Some(in_vault("pics/My Shot.png", None)),
            Some(in_vault("pics/My Shot.png", Some(250))),
            // What follows a `#` is kept as the heading named (D95); an
            // image has none to show and passes it over.
            Some(Embed {
                heading: Some("part".to_owned()),
                ..in_vault("Shot.png", None)
            }),
        ]
    );
}

#[test]
fn an_address_outside_the_vault_is_named_and_never_a_file() {
    assert_eq!(
        embeds("![logo|80](https://example.com/logo.png) ![](file:///etc/hostname)"),
        [
            Some(Embed {
                source: EmbedSource::Outside("https://example.com/logo.png".to_owned()),
                heading: None,
                width: Some(80),
            }),
            Some(Embed {
                source: EmbedSource::Outside("file:///etc/hostname".to_owned()),
                heading: None,
                width: None,
            }),
        ]
    );
}

#[test]
fn embeds_that_name_no_file_make_nothing() {
    assert_eq!(
        embeds("![[#Heading]] ![](%FF.png) ![](<>)"),
        [None, None, None]
    );
    assert_eq!(embed(LinkType::Email, "me@example.com", ""), None);
    assert_eq!(
        embed(LinkType::Autolink, "https://example.com/a.png", ""),
        Some(Embed {
            source: EmbedSource::Outside("https://example.com/a.png".to_owned()),
            heading: None,
            width: None,
        })
    );
}

#[test]
fn only_a_number_or_a_size_is_a_width() {
    for (label, expected) in [
        ("300", Some(300)),
        ("alt|300", Some(300)),
        (" 300 ", Some(300)),
        ("300x200", Some(300)),
        ("300x", None),
        ("x200", None),
        ("300x2b", None),
        ("0", None),
        ("-5", None),
        ("3.5", None),
        ("99999999999", None),
        ("", None),
        ("caption", None),
    ] {
        assert_eq!(width(label), expected, "{label:?}");
    }
}
