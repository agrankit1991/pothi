// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `language.rs`. As its child module they reach its
//! private items.

use super::*;

fn name_of(info: &str) -> Option<&'static str> {
    Language::find(info).map(Language::name)
}

#[test]
fn a_fence_names_its_language_by_name_or_extension_in_any_case() {
    assert_eq!(name_of("rust"), Some("Rust"));
    assert_eq!(name_of("py"), Some("Python"));
    assert_eq!(name_of("Python"), Some("Python"));
    assert_eq!(name_of("ts"), Some("TypeScript"));
    assert_eq!(name_of("toml"), Some("TOML"));
    assert_eq!(name_of("Dockerfile"), Some("Dockerfile"));
    assert_eq!(name_of("sh"), Some("Bourne Again Shell (bash)"));
}

#[test]
fn only_the_first_word_counts() {
    assert_eq!(name_of("rust,ignore"), Some("Rust"));
    assert_eq!(name_of("python {title=\"x\"}"), Some("Python"));
    assert_eq!(name_of("  js  extra"), Some("JavaScript"));
    assert_eq!(name_of("{.python}"), Some("Python"));
}

#[test]
fn an_empty_or_unknown_info_names_nothing() {
    assert_eq!(name_of(""), None);
    assert_eq!(name_of("   "), None);
    assert_eq!(name_of("{}"), None);
    assert_eq!(name_of("mermaid"), None);
}

#[test]
fn a_language_equals_itself_found_any_way() {
    assert_eq!(Language::find("py"), Language::find("python"));
    assert_ne!(Language::find("py"), Language::find("rust"));
    let rust = Language::find("rust").unwrap();
    assert_eq!(rust.syntax().name, "Rust");
}
