// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `web_link.rs`. As its child module they reach its
//! private items.

use super::*;

/// The addresses of the web links in `text`, each with the text of the
/// note its link covers.
fn found(text: &str) -> Vec<(String, &str)> {
    web_links(text)
        .into_iter()
        .map(|link| (link.address.as_str().to_owned(), &text[link.range]))
        .collect()
}

#[test]
fn web_and_mail_addresses_are_taken_and_every_other_kind_refused() {
    for address in [
        "https://example.org",
        "http://example.org/a?b=c#d",
        "HTTPS://Example.org",
        "https://[::1]:8080/x",
        "mailto:someone@example.org",
        "MailTo:someone@example.org?subject=hi",
    ] {
        assert_eq!(
            WebAddress::new(address).as_ref().map(WebAddress::as_str),
            Some(address)
        );
    }
    for refused in [
        "",
        "example.org",
        "Note.md",
        "file:///etc/passwd",
        "javascript:alert(1)",
        "obsidian://open?vault=x",
        "ftp://example.org",
        "https:",
        "https://",
        "https:example.org",
        "https:///etc",
        "https://?x",
        "https://#x",
        "https://user@",
        "https://user@/x",
        "mailto:",
        "https://example.org/a b",
        "https://example.org/\u{7}",
        "https://example.org/\u{a0}x",
        ":https://example.org",
    ] {
        assert_eq!(WebAddress::new(refused), None, "{refused:?}");
    }
}

#[test]
fn an_address_past_the_longest_is_refused() {
    let start = "https://example.org/";
    let longest = format!("{start}{}", "a".repeat(MAX_ADDRESS_BYTES - start.len()));
    assert!(WebAddress::new(&longest).is_some());
    assert_eq!(WebAddress::new(&format!("{longest}a")), None);
}

#[test]
fn a_notes_web_links_are_found_with_where_they_are() {
    let text = "See [the site](https://example.org/a) and <http://example.org>,\nor write to <someone@example.org> or [us](mailto:us@example.org).";
    assert_eq!(
        found(text),
        [
            (
                "https://example.org/a".to_owned(),
                "[the site](https://example.org/a)"
            ),
            ("http://example.org".to_owned(), "<http://example.org>"),
            (
                "mailto:someone@example.org".to_owned(),
                "<someone@example.org>"
            ),
            (
                "mailto:us@example.org".to_owned(),
                "[us](mailto:us@example.org)"
            ),
        ]
    );
}

#[test]
fn links_into_the_vault_images_code_and_refused_addresses_are_left_out() {
    let text = "[[Note]] [[https://example.org]] [note](Note.md) ![picture](https://example.org/p.png)\n\n`<https://example.org>`\n\n```\n[x](https://example.org)\n```\n\n[run](javascript:alert(1)) [file](file:///etc/passwd) https://example.org";
    assert_eq!(found(text).len(), 0);
}

#[test]
fn a_reference_link_leads_where_its_definition_says() {
    let text = "Read [the site][site].\n\n[site]: https://example.org\n";
    assert_eq!(
        found(text),
        [("https://example.org".to_owned(), "[the site][site]")]
    );
}

#[test]
fn the_site_is_the_host_a_browser_goes_to() {
    let site = |address: &str| {
        WebAddress::new(address)
            .expect("an address Pothi opens")
            .site()
            .map(str::to_owned)
    };
    assert_eq!(site("https://example.org").as_deref(), Some("example.org"));
    assert_eq!(
        site("HTTP://Example.org/a/b").as_deref(),
        Some("Example.org")
    );
    assert_eq!(
        site("https://example.org:8080?x#y").as_deref(),
        Some("example.org:8080")
    );
    assert_eq!(
        site("https://example.org#y").as_deref(),
        Some("example.org")
    );
    assert_eq!(site("https://[::1]:8080/x").as_deref(), Some("[::1]:8080"));
    // A name before `@` is not where the link leads.
    assert_eq!(
        site("https://bank.example@other.example/login").as_deref(),
        Some("other.example")
    );
    assert_eq!(
        site("https://bank.example:pw@a@other.example").as_deref(),
        Some("other.example")
    );
    // An `@` after the site ends is part of the page's path.
    assert_eq!(
        site("https://example.org/@name").as_deref(),
        Some("example.org")
    );
    assert_eq!(
        site("https://bank.example\\@other.example").as_deref(),
        Some("bank.example")
    );
    assert_eq!(site("mailto:someone@example.org"), None);
    assert_eq!(site("MAILTO://someone@example.org"), None);
}
