// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `code_highlights.rs`. As its child module they reach its
//! private items.

use super::*;

/// The kinds of line `line` of block `block`, each with its text.
fn kinds(
    highlights: &CodeHighlights,
    source: &[&str],
    block: usize,
    line: usize,
) -> Vec<(String, TokenKind)> {
    highlights
        .tokens(block, line)
        .iter()
        .map(|token| (source[line][token.range.clone()].to_owned(), token.kind))
        .collect()
}

fn update(highlights: &mut CodeHighlights, blocks: &[(&str, &[&str])]) {
    let blocks: Vec<CodeBlock<'_>> = blocks
        .iter()
        .map(|(info, lines)| CodeBlock { info, lines })
        .collect();
    highlights.update(&blocks);
}

/// Where each line's pieces live, for telling which lines were re-read:
/// a re-read line holds new pieces at a new address.
fn addresses(highlights: &CodeHighlights, block: usize) -> Vec<*const Token> {
    highlights.blocks[block]
        .lines
        .iter()
        .map(|line| line.tokens.as_ptr())
        .collect()
}

#[test]
fn a_block_is_read_in_its_fences_language() {
    let mut highlights = CodeHighlights::default();
    let code: &[&str] = &["let x = 1; // one", "\"text\""];
    update(&mut highlights, &[("rust", code)]);
    assert_eq!(highlights.language(0).map(Language::name), Some("Rust"));
    assert_eq!(
        kinds(&highlights, code, 0, 0),
        [
            ("let".to_owned(), TokenKind::Keyword),
            ("=".to_owned(), TokenKind::Operator),
            ("1".to_owned(), TokenKind::Number),
            ("// one".to_owned(), TokenKind::Comment),
        ]
    );
    assert_eq!(
        kinds(&highlights, code, 0, 1),
        [("\"text\"".to_owned(), TokenKind::String)]
    );
}

#[test]
fn a_block_in_an_unknown_language_and_missing_lines_have_no_pieces() {
    let mut highlights = CodeHighlights::default();
    let code: &[&str] = &["let x = 1;"];
    update(&mut highlights, &[("mermaid", code), ("", code)]);
    assert_eq!(highlights.language(0), None);
    assert_eq!(highlights.tokens(0, 0), []);
    assert_eq!(highlights.tokens(1, 0), []);
    assert_eq!(highlights.tokens(0, 5), []);
    assert_eq!(highlights.tokens(7, 0), []);
    assert_eq!(highlights.language(7), None);
}

#[test]
fn a_state_carries_from_line_to_line() {
    let mut highlights = CodeHighlights::default();
    let code: &[&str] = &["/* opens", "still comment", "*/ let"];
    update(&mut highlights, &[("rust", code)]);
    assert_eq!(
        kinds(&highlights, code, 0, 1),
        [("still comment".to_owned(), TokenKind::Comment)]
    );
    assert_eq!(
        kinds(&highlights, code, 0, 2),
        [
            ("*/".to_owned(), TokenKind::Comment),
            ("let".to_owned(), TokenKind::Keyword)
        ]
    );
}

#[test]
fn typing_in_a_line_rereads_that_line_only() {
    let mut highlights = CodeHighlights::default();
    let before: &[&str] = &["let a = 1;", "let b = 2;", "let c = 3;"];
    update(&mut highlights, &[("rust", before)]);
    let first = addresses(&highlights, 0);
    let after: &[&str] = &["let a = 1;", "let b = 22;", "let c = 3;"];
    update(&mut highlights, &[("rust", after)]);
    let second = addresses(&highlights, 0);
    assert_eq!(first[0], second[0]);
    assert_ne!(first[1], second[1]);
    assert_eq!(first[2], second[2]);
    assert_eq!(
        kinds(&highlights, after, 0, 1)[2],
        ("22".to_owned(), TokenKind::Number)
    );
}

#[test]
fn a_line_added_in_the_middle_leaves_the_lines_after_it_reused() {
    let mut highlights = CodeHighlights::default();
    let before: &[&str] = &["let a = 1;", "let c = 3;", "let d = 4;"];
    update(&mut highlights, &[("rust", before)]);
    let first = addresses(&highlights, 0);
    let after: &[&str] = &["let a = 1;", "let b = 2;", "let c = 3;", "let d = 4;"];
    update(&mut highlights, &[("rust", after)]);
    let second = addresses(&highlights, 0);
    assert_eq!(second[0], first[0]);
    assert_eq!(second[2], first[1]);
    assert_eq!(second[3], first[2]);
    assert_eq!(
        kinds(&highlights, after, 0, 3)[0],
        ("let".to_owned(), TokenKind::Keyword)
    );
}

#[test]
fn a_change_of_state_rereads_the_lines_after_it() {
    let mut highlights = CodeHighlights::default();
    let before: &[&str] = &["let a = 1;", "let b = 2;"];
    update(&mut highlights, &[("rust", before)]);
    let after: &[&str] = &["/* let a = 1;", "let b = 2;"];
    update(&mut highlights, &[("rust", after)]);
    assert_eq!(
        kinds(&highlights, after, 0, 1),
        [("let b = 2;".to_owned(), TokenKind::Comment)]
    );
}

#[test]
fn a_new_language_rereads_the_block() {
    let mut highlights = CodeHighlights::default();
    let code: &[&str] = &["# heading"];
    update(&mut highlights, &[("md", code)]);
    assert_eq!(kinds(&highlights, code, 0, 0)[0].1, TokenKind::Heading);
    update(&mut highlights, &[("py", code)]);
    assert_eq!(
        kinds(&highlights, code, 0, 0),
        [("# heading".to_owned(), TokenKind::Comment)]
    );
    update(&mut highlights, &[]);
    assert_eq!(highlights.tokens(0, 0), []);
}

#[test]
fn a_line_too_long_ends_its_block_and_only_its_block() {
    let mut highlights = CodeHighlights::default();
    let long = format!("let x = \"{}\";", "a".repeat(LONGEST_LINE));
    let first: &[&str] = &["let a = 1;", &long, "let b = 2;"];
    let second: &[&str] = &["let c = 3;"];
    update(&mut highlights, &[("rust", first), ("rust", second)]);
    assert_ne!(highlights.tokens(0, 0), []);
    assert_eq!(highlights.tokens(0, 1), []);
    assert_eq!(highlights.tokens(0, 2), []);
    assert_ne!(highlights.tokens(1, 0), []);
    // A line exactly at the limit is still read.
    let at_limit = "1".repeat(LONGEST_LINE);
    let third: &[&str] = &[&at_limit];
    update(&mut highlights, &[("rust", third)]);
    assert_ne!(highlights.tokens(0, 0), []);
}

#[test]
fn code_past_the_notes_budget_shows_plain() {
    let mut highlights = CodeHighlights::default();
    let line = "let x = 1; // a comment that fills the line with forty bytes or so";
    let count = NOTE_BUDGET / (line.len() + 1) + 10;
    let lines: Vec<&str> = vec![line; count];
    let after: &[&str] = &["let y = 2;"];
    update(&mut highlights, &[("rust", &lines), ("rust", after)]);
    assert_ne!(highlights.tokens(0, 0), []);
    assert_eq!(highlights.tokens(0, count - 1), []);
    assert_eq!(highlights.tokens(1, 0), []);
    let within = NOTE_BUDGET / (line.len() + 1) - 1;
    assert_ne!(highlights.tokens(0, within), []);
}

#[test]
fn a_line_with_no_state_to_start_from_reads_as_plain() {
    let ended = read_line("let x = 1;", None);
    assert!(ended.after.is_none());
    assert_eq!(ended.tokens, []);
    assert_eq!(ended.text, "let x = 1;");
}
