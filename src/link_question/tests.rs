// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `link_question.rs`. As its child module they reach its
//! private items.

use super::*;

fn question(address: &str) -> LinkQuestion {
    LinkQuestion::new(WebAddress::new(address).expect("an address Pothi opens"))
}

#[test]
fn a_short_address_shows_whole_with_its_site() {
    let asked = question("https://bank.example@other.example/login?next=1");
    assert_eq!(
        asked.shown(),
        "https://bank.example@other.example/login?next=1"
    );
    assert_eq!(asked.site().as_deref(), Some("other.example"));
    assert_eq!(
        asked.address().as_str(),
        "https://bank.example@other.example/login?next=1"
    );
}

#[test]
fn a_mail_address_has_no_site() {
    let asked = question("mailto:someone@example.org");
    assert_eq!(asked.shown(), "mailto:someone@example.org");
    assert_eq!(asked.site(), None);
}

#[test]
fn a_long_address_and_a_long_site_are_cut_after_the_shown_characters() {
    let start = "https://example.org/";
    let fits = format!("{start}{}", "é".repeat(SHOWN_CHARS - start.len()));
    assert_eq!(question(&fits).shown(), fits);

    let asked = question(&format!("{fits}é/more"));
    assert_eq!(asked.shown(), format!("{fits}..."));
    assert_eq!(asked.site().as_deref(), Some("example.org"));

    let site = "a".repeat(SHOWN_CHARS + 5);
    let asked = question(&format!("https://{site}/"));
    assert_eq!(
        asked.site(),
        Some(format!("{}...", "a".repeat(SHOWN_CHARS)))
    );
}
