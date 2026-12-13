// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `i18n.rs`. As its child module they reach its
//! private items.

use super::*;

#[test]
fn messages_fill_in_their_arguments_in_any_requested_language() {
    for language in ["en-US", "xx"] {
        init(&[language.parse().expect("a valid language tag")]);
        assert_eq!(
            crate::fl!("window-title", note = "plan.md"),
            "\u{2068}plan.md\u{2069} - Pothi"
        );
    }
}
