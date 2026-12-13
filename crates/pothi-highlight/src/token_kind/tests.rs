// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `token_kind.rs`. As its child module they reach its
//! private items.

use super::*;
use syntect::highlighting::{HighlightState, RangedHighlightIterator};
use syntect::parsing::{ParseState, ScopeStack};

/// The kind of each piece of `line` (one line, with its line break) read
/// as `language`, plain pieces left out.
fn kinds(language: &str, line: &str) -> Vec<(String, TokenKind)> {
    let syntaxes = &*crate::language::SYNTAXES;
    let syntax = syntaxes.find_syntax_by_token(language).unwrap();
    let mut parse = ParseState::new(syntax);
    let mut highlight = HighlightState::new(&KINDS_HIGHLIGHTER, ScopeStack::new());
    let ops = parse.parse_line(line, syntaxes).unwrap();
    RangedHighlightIterator::new(&mut highlight, &ops, line, &KINDS_HIGHLIGHTER)
        .map(|(style, text, _)| (text.trim().to_owned(), TokenKind::of(style)))
        .filter(|(text, kind)| *kind != TokenKind::Plain && !text.is_empty())
        .collect()
}

fn kind_of(language: &str, line: &str, piece: &str) -> Option<TokenKind> {
    kinds(language, line)
        .into_iter()
        .find(|(text, _)| text == piece)
        .map(|(_, kind)| kind)
}

#[test]
fn every_kind_has_its_own_marker_and_reads_back() {
    for (number, kind) in KINDS.iter().enumerate() {
        let style = Style {
            foreground: marker(*kind),
            ..Style::default()
        };
        assert_eq!(TokenKind::of(style), *kind);
        assert_eq!(usize::from(marker(*kind).r), number);
    }
    // A marker the table never gives reads as plain.
    let stray = Style {
        foreground: Color {
            r: 200,
            g: 0,
            b: 0,
            a: 0xff,
        },
        ..Style::default()
    };
    assert_eq!(TokenKind::of(stray), TokenKind::Plain);
    // Every kind but Plain has selectors.
    assert_eq!(SELECTORS.len() + 1, KINDS.len());
    assert!(SELECTORS.iter().all(|(kind, _)| *kind != TokenKind::Plain));
}

#[test]
fn rust_reads_into_the_expected_kinds() {
    let line = "pub fn main() -> Result<u32, String> { let x = 0x1F; println!(\"a\\n {}\", x); } // done\n";
    assert_eq!(kind_of("rust", line, "pub"), Some(TokenKind::Keyword));
    assert_eq!(kind_of("rust", line, "fn"), Some(TokenKind::Keyword));
    assert_eq!(kind_of("rust", line, "main"), Some(TokenKind::Function));
    assert_eq!(kind_of("rust", line, "Result"), Some(TokenKind::Type));
    assert_eq!(kind_of("rust", line, "0x1F"), Some(TokenKind::Number));
    assert_eq!(kind_of("rust", line, "="), Some(TokenKind::Operator));
    assert_eq!(kind_of("rust", line, "println!"), Some(TokenKind::Macro));
    assert_eq!(kind_of("rust", line, "\\n"), Some(TokenKind::Escape));
    assert_eq!(kind_of("rust", line, "{}"), Some(TokenKind::Escape));
    assert_eq!(kind_of("rust", line, "a"), Some(TokenKind::String));
    assert_eq!(kind_of("rust", line, "done"), Some(TokenKind::Comment));
}

#[test]
fn other_languages_read_into_the_same_kinds() {
    let python = "return f(a) if True else None\n";
    assert_eq!(kind_of("py", python, "True"), Some(TokenKind::Constant));
    assert_eq!(kind_of("py", python, "return"), Some(TokenKind::Keyword));
    assert_eq!(kind_of("py", "@cache\n", "cache"), Some(TokenKind::Macro));
    let html = "<div class=\"a\">x</div>\n";
    assert_eq!(kind_of("html", html, "div"), Some(TokenKind::Tag));
    assert_eq!(kind_of("html", html, "class"), Some(TokenKind::Attribute));
    assert_eq!(
        kind_of("diff", "+added\n", "added"),
        Some(TokenKind::Inserted)
    );
    assert_eq!(
        kind_of("diff", "-removed\n", "removed"),
        Some(TokenKind::Deleted)
    );
    assert_eq!(
        kind_of("md", "# Title\n", "Title"),
        Some(TokenKind::Heading)
    );
    assert_eq!(
        kind_of("js", "class A extends B {}\n", "B"),
        Some(TokenKind::Type)
    );
}
