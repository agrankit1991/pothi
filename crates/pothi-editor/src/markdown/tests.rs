// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `markdown.rs`. As its child module they reach its
//! private items.

use super::*;

/// Styles a single line and returns, per byte, whether it is syntax,
/// written as `^` for syntax and `.` for visible text.
fn syntax_mask(line: &str) -> String {
    let styles = style_lines(&[line.to_owned()]);
    styles[0]
        .iter()
        .map(|s| if s.markup { '^' } else { '.' })
        .collect()
}

#[test]
fn strong_hides_its_delimiters() {
    assert_eq!(syntax_mask("a **bold** b"), "..^^....^^..");
    let styles = &style_lines(&["**bold**".to_owned()])[0];
    assert!(styles[2..6].iter().all(|s| s.strong && !s.markup));
}

#[test]
fn nested_emphasis_hides_all_delimiters() {
    assert_eq!(syntax_mask("***both***"), "^^^....^^^");
}

/// Per line, `^` for syntax and `.` for shown text.
fn syntax_masks(lines: &[&str]) -> Vec<String> {
    let lines: Vec<String> = lines.iter().map(|line| (*line).to_owned()).collect();
    style_lines(&lines)
        .iter()
        .map(|line| {
            line.iter()
                .map(|s| if s.markup { '^' } else { '.' })
                .collect()
        })
        .collect()
}

#[test]
fn nesting_styles_each_level_and_stops_where_it_ends() {
    let styles = &style_lines(&["**a *b ~~c~~* d** e".to_owned()])[0];
    let at = |byte: usize| styles[byte];
    assert!(at(2).strong && !at(2).emphasis);
    assert!(at(5).strong && at(5).emphasis && !at(5).strikethrough);
    assert!(at(9).strong && at(9).emphasis && at(9).strikethrough);
    assert!(at(14).strong && !at(14).emphasis);
    assert_eq!(at(18), TextStyle::default());

    let deep = "**a ".repeat(300) + &" a**".repeat(300);
    let styles = &style_lines(std::slice::from_ref(&deep))[0];
    for (byte, character) in deep.char_indices() {
        if character == 'a' {
            assert!(styles[byte].strong && !styles[byte].markup, "byte {byte}");
        }
    }
}

#[test]
fn a_quote_marker_shows_on_every_line_an_element_spans() {
    assert_eq!(syntax_masks(&["> *a", "> b*"]), ["..^.", "...^"]);
    assert_eq!(syntax_masks(&["- **a", "  b**"]), ["..^^.", "...^^"]);
}

#[test]
fn heading_hides_its_hashes() {
    assert_eq!(syntax_mask("## Title"), "^^^.....");
    let styles = &style_lines(&["## Title".to_owned()])[0];
    assert!(styles.iter().all(|s| s.heading == 2));
}

#[test]
fn inline_link_shows_only_its_text() {
    assert_eq!(syntax_mask("[text](https://x.y)"), "^....^^^^^^^^^^^^^^");
}

#[test]
fn wikilink_shows_target_or_alias() {
    assert_eq!(syntax_mask("[[Note]]"), "^^....^^");
    assert_eq!(syntax_mask("[[Note|alias]]"), "^^^^^^^.....^^");
}

#[test]
fn code_span_hides_backticks_and_is_code() {
    assert_eq!(syntax_mask("`x`"), "^.^");
    assert_eq!(syntax_mask("``a`b``"), "^^...^^");
    let styles = &style_lines(&["`x`".to_owned()])[0];
    assert!(styles.iter().all(|s| s.code));
}

#[test]
fn strikethrough_hides_tildes() {
    assert_eq!(syntax_mask("~~gone~~"), "^^....^^");
}

#[test]
fn code_block_lines_are_code_and_keep_their_text() {
    let lines: Vec<String> = ["```", "let **x** = 1;", "```"].map(String::from).into();
    let styles = style_lines(&lines);
    assert!(
        styles[1]
            .iter()
            .all(|s| s.code_block && !s.markup && !s.strong)
    );
}

#[test]
fn styles_split_back_per_line() {
    let lines: Vec<String> = ["# One", "", "*two*"].map(String::from).into();
    let styles = style_lines(&lines);
    assert_eq!(styles.iter().map(Vec::len).collect::<Vec<_>>(), [5, 0, 5]);
    assert_eq!(styles[0][2].heading, 1);
    assert!(styles[2][1].emphasis);
}

#[test]
fn devanagari_inside_strong_keeps_its_bytes_visible() {
    let line = "**नमस्ते**";
    let styles = &style_lines(&[line.to_owned()])[0];
    let visible = styles.iter().filter(|s| !s.markup).count();
    assert_eq!(visible, "नमस्ते".len());
}
