// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `markdown.rs`. As its child module they reach its
//! private items.

use super::*;
use pothi_highlight::CodeHighlights;

/// The byte styles of `lines`, styled with no highlights kept from before.
fn styled(lines: &[String]) -> Vec<Vec<TextStyle>> {
    style_lines(lines, &mut pothi_highlight::CodeHighlights::default()).bytes
}

/// Styles a single line and returns, per byte, whether it is syntax,
/// written as `^` for syntax and `.` for visible text.
fn syntax_mask(line: &str) -> String {
    let styles = styled(&[line.to_owned()]);
    styles[0]
        .iter()
        .map(|s| if s.markup { '^' } else { '.' })
        .collect()
}

#[test]
fn strong_hides_its_delimiters() {
    assert_eq!(syntax_mask("a **bold** b"), "..^^....^^..");
    let styles = &styled(&["**bold**".to_owned()])[0];
    assert!(styles[2..6].iter().all(|s| s.strong && !s.markup));
}

#[test]
fn nested_emphasis_hides_all_delimiters() {
    assert_eq!(syntax_mask("***both***"), "^^^....^^^");
}

/// Per line, `^` for syntax and `.` for shown text.
fn syntax_masks(lines: &[&str]) -> Vec<String> {
    let lines: Vec<String> = lines.iter().map(|line| (*line).to_owned()).collect();
    styled(&lines)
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
    let styles = &styled(&["**a *b ~~c~~* d** e".to_owned()])[0];
    let at = |byte: usize| styles[byte];
    assert!(at(2).strong && !at(2).emphasis);
    assert!(at(5).strong && at(5).emphasis && !at(5).strikethrough);
    assert!(at(9).strong && at(9).emphasis && at(9).strikethrough);
    assert!(at(14).strong && !at(14).emphasis);
    assert_eq!(at(18), TextStyle::default());

    let deep = "**a ".repeat(300) + &" a**".repeat(300);
    let styles = &styled(std::slice::from_ref(&deep))[0];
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
    let styles = &styled(&["## Title".to_owned()])[0];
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
fn an_image_hides_all_of_its_syntax_and_is_kept_with_its_line() {
    assert_eq!(syntax_mask("![[Shot.png|300]]"), "^".repeat(17));
    assert_eq!(syntax_mask("see ![a](b.png) here"), "....^^^^^^^^^^^.....");
    let (lines, styling) =
        styling_of("# Shots\n![[a.png]] and ![b|40](pics/b.png)\n\n> ![](https://x.org/c.png)");
    assert_eq!(lines.len(), 4);
    let in_vault = |target: &str, width| Embed {
        source: pothi_markdown::EmbedSource::Vault(target.to_owned()),
        heading: None,
        width,
    };
    assert_eq!(styling.embeds[0], []);
    assert_eq!(
        styling.embeds[1],
        [in_vault("a.png", None), in_vault("pics/b.png", Some(40))]
    );
    assert_eq!(
        styling.embeds[3],
        [Embed {
            source: pothi_markdown::EmbedSource::Outside("https://x.org/c.png".to_owned()),
            heading: None,
            width: None,
        }]
    );
}

#[test]
fn an_image_that_names_no_file_keeps_its_text_and_is_no_embed() {
    // A heading of the same note names no file: it shows as written.
    assert_eq!(syntax_mask("![[#Part]]"), "..........");
    let (_, styling) = styling_of("![[#Part]]");
    assert_eq!(styling.embeds, [Vec::<Embed>::new()]);
}

#[test]
fn code_span_hides_backticks_and_is_code() {
    assert_eq!(syntax_mask("`x`"), "^.^");
    assert_eq!(syntax_mask("``a`b``"), "^^...^^");
    let styles = &styled(&["`x`".to_owned()])[0];
    assert!(styles.iter().all(|s| s.code));
}

#[test]
fn strikethrough_hides_tildes() {
    assert_eq!(syntax_mask("~~gone~~"), "^^....^^");
}

#[test]
fn code_block_lines_are_code_and_keep_their_text() {
    let lines: Vec<String> = ["```", "let **x** = 1;", "```"].map(String::from).into();
    let styles = styled(&lines);
    assert!(
        styles[1]
            .iter()
            .all(|s| s.code_block && !s.markup && !s.strong)
    );
}

#[test]
fn styles_split_back_per_line() {
    let lines: Vec<String> = ["# One", "", "*two*"].map(String::from).into();
    let styles = styled(&lines);
    assert_eq!(styles.iter().map(Vec::len).collect::<Vec<_>>(), [5, 0, 5]);
    assert_eq!(styles[0][2].heading, 1);
    assert!(styles[2][1].emphasis);
}

#[test]
fn devanagari_inside_strong_keeps_its_bytes_visible() {
    let line = "**नमस्ते**";
    let styles = &styled(&[line.to_owned()])[0];
    let visible = styles.iter().filter(|s| !s.markup).count();
    assert_eq!(visible, "नमस्ते".len());
}

/// Styles `note` with no highlights kept from before, returning its lines
/// and their styling.
fn styling_of(note: &str) -> (Vec<String>, Styling) {
    let lines: Vec<String> = note.split('\n').map(str::to_owned).collect();
    let styling = style_lines(&lines, &mut CodeHighlights::default());
    (lines, styling)
}

/// The bytes of line `line` whose style passes `test`, as text.
fn bytes_where(
    (lines, styling): &(Vec<String>, Styling),
    line: usize,
    test: impl Fn(&TextStyle) -> bool,
) -> String {
    lines[line]
        .char_indices()
        .filter(|(at, _)| test(&styling.bytes[line][*at]))
        .map(|(_, character)| character)
        .collect()
}

/// The pieces of line `line` that read as `kind`, separated by `|`.
fn pieces_of(styled: &(Vec<String>, Styling), line: usize, kind: TokenKind) -> String {
    let (lines, styling) = styled;
    let mut pieces: Vec<String> = Vec::new();
    let mut last_end = None;
    for (at, character) in lines[line].char_indices() {
        if styling.bytes[line][at].token != kind {
            continue;
        }
        match pieces.last_mut() {
            Some(piece) if last_end == Some(at) => piece.push(character),
            _ => pieces.push(character.to_string()),
        }
        last_end = Some(at + character.len_utf8());
    }
    pieces.join("|")
}

fn code_line(is_first: bool, is_last: bool) -> CodeLine {
    CodeLine { is_first, is_last }
}

#[test]
fn a_fenced_block_hides_its_fences_and_labels_its_language() {
    let styled = styling_of("before\n```rust\nlet x = 1; // one\n```\nafter");
    assert_eq!(
        styled.1.code_lines,
        [
            None,
            Some(code_line(true, false)),
            Some(code_line(false, false)),
            Some(code_line(false, true)),
            None
        ]
    );
    assert_eq!(bytes_where(&styled, 1, |style| style.markup), "```");
    assert_eq!(bytes_where(&styled, 1, |style| style.fence_info), "rust");
    assert_eq!(bytes_where(&styled, 3, |style| style.markup), "```");
    assert_eq!(bytes_where(&styled, 2, |style| style.markup), "");
    assert!(styled.1.bytes[2].iter().all(|style| style.code_block));
    assert_eq!(pieces_of(&styled, 2, TokenKind::Keyword), "let");
    assert_eq!(pieces_of(&styled, 2, TokenKind::Number), "1");
    assert_eq!(pieces_of(&styled, 2, TokenKind::Comment), "// one");
    // Text outside the block is never highlighted.
    assert_eq!(pieces_of(&styled, 4, TokenKind::Plain), "after");
}

#[test]
fn frontmatter_is_one_block_of_yaml_with_its_fences_shown() {
    let styled =
        styling_of("---\ntags: [work]\ntitle: \"Plan\"\n---\n# Plan\n\n---\nlater: x\n---");
    assert_eq!(
        styled.1.code_lines[..5],
        [
            Some(code_line(true, false)),
            Some(code_line(false, false)),
            Some(code_line(false, false)),
            Some(code_line(false, true)),
            None
        ]
    );
    for line in [0, 3] {
        assert_eq!(bytes_where(&styled, line, |style| style.fence_info), "---");
        assert_eq!(bytes_where(&styled, line, |style| style.markup), "");
    }
    for styles in &styled.1.bytes[..4] {
        assert!(styles.iter().all(|style| style.code_block));
        assert!(styles.iter().all(|style| style.heading == 0));
    }
    assert_eq!(bytes_where(&styled, 1, |style| style.fence_info), "");
    assert_eq!(pieces_of(&styled, 2, TokenKind::String), "\"Plan\"");
    // The note under it reads as it did, and a block further down is no
    // frontmatter: its text is a heading underlined by a rule.
    assert!(styled.1.bytes[4].iter().all(|style| style.heading == 1));
    assert!(styled.1.headings[4].is_some());
    assert_eq!(styled.1.code_lines[6..], [None, None, None]);
    assert!(styled.1.bytes[7].iter().all(|style| style.heading == 2));
}

#[test]
fn empty_frontmatter_is_two_fence_lines() {
    let styled = styling_of("---\n---\ntext");
    assert_eq!(
        styled.1.code_lines,
        [
            Some(code_line(true, false)),
            Some(code_line(false, true)),
            None
        ]
    );
    assert_eq!(bytes_where(&styled, 1, |style| style.fence_info), "---");
}

#[test]
fn an_unclosed_block_runs_to_the_end_with_its_last_line_as_code() {
    let styled = styling_of("```py\nx = 'a'\nreturn x");
    assert_eq!(
        styled.1.code_lines,
        [
            Some(code_line(true, false)),
            Some(code_line(false, false)),
            Some(code_line(false, true))
        ]
    );
    assert_eq!(bytes_where(&styled, 2, |style| style.markup), "");
    assert_eq!(pieces_of(&styled, 2, TokenKind::Keyword), "return");
    assert_eq!(pieces_of(&styled, 1, TokenKind::String), "'a'");
}

#[test]
fn a_block_in_a_quote_highlights_its_code_and_leaves_the_quote_alone() {
    let styled = styling_of("> ```py\n> x = 'a'\n>\n> ```");
    assert_eq!(bytes_where(&styled, 0, |style| style.markup), "```");
    assert_eq!(bytes_where(&styled, 0, |style| style.fence_info), "py");
    assert_eq!(pieces_of(&styled, 1, TokenKind::String), "'a'");
    assert_eq!(pieces_of(&styled, 1, TokenKind::Operator), "=");
    assert!(!styled.1.bytes[1][0].markup);
    assert_eq!(styled.1.bytes[1][0].token, TokenKind::Plain);
    assert_eq!(bytes_where(&styled, 3, |style| style.markup), "```");
}

#[test]
fn tilde_and_longer_fences_hide_whole() {
    let styled = styling_of("~~~~ python extra\nx = 1\n~~~~");
    assert_eq!(bytes_where(&styled, 0, |style| style.markup), "~~~~");
    assert_eq!(
        bytes_where(&styled, 0, |style| style.fence_info),
        "python extra"
    );
    assert_eq!(bytes_where(&styled, 2, |style| style.markup), "~~~~");
    assert_eq!(pieces_of(&styled, 1, TokenKind::Number), "1");
    let indented = styling_of("  ```rust\n  let x\n  ```");
    assert_eq!(bytes_where(&indented, 0, |style| style.markup), "```");
    assert_eq!(bytes_where(&indented, 2, |style| style.markup), "```");
    assert_eq!(pieces_of(&indented, 1, TokenKind::Keyword), "let");
}

#[test]
fn an_indented_block_is_shaded_but_neither_fenced_nor_highlighted() {
    let styled = styling_of("para\n\n    let x = 1;\n    let y = 2;");
    assert_eq!(
        styled.1.code_lines,
        [
            None,
            None,
            Some(code_line(true, false)),
            Some(code_line(false, true))
        ]
    );
    assert_eq!(bytes_where(&styled, 2, |style| style.markup), "");
    assert_eq!(pieces_of(&styled, 2, TokenKind::Keyword), "");
}

#[test]
fn empty_blocks_blank_lines_and_unknown_languages_hold_no_pieces() {
    let empty = styling_of("```rust\n```");
    assert_eq!(
        empty.1.code_lines,
        [Some(code_line(true, false)), Some(code_line(false, true))]
    );
    assert_eq!(bytes_where(&empty, 1, |style| style.markup), "```");
    let blank = styling_of("```rust\nlet a = 1;\n\nlet b = 2;\n```");
    assert_eq!(pieces_of(&blank, 1, TokenKind::Keyword), "let");
    assert_eq!(pieces_of(&blank, 3, TokenKind::Keyword), "let");
    let unknown = styling_of("```mermaid\ngraph TD;\n```");
    assert_eq!(
        bytes_where(&unknown, 0, |style| style.fence_info),
        "mermaid"
    );
    assert_eq!(pieces_of(&unknown, 1, TokenKind::Plain), "graph TD;");
    let bare = styling_of("```\nlet x\n```");
    assert_eq!(bytes_where(&bare, 0, |style| style.fence_info), "");
    assert_eq!(pieces_of(&bare, 1, TokenKind::Keyword), "");
    let alone = styling_of("```rust");
    assert_eq!(alone.1.code_lines, [Some(code_line(true, true))]);
    assert_eq!(bytes_where(&alone, 0, |style| style.markup), "```");
}

#[test]
fn each_fenced_block_is_highlighted_in_its_own_language() {
    let styled = styling_of(
        "```rust\nlet x\n```\n\n```py\nlet x\n```\n\n    indented\n\n```sh\necho hi\n```",
    );
    assert_eq!(pieces_of(&styled, 1, TokenKind::Keyword), "let");
    assert_eq!(pieces_of(&styled, 5, TokenKind::Keyword), "");
    assert_eq!(pieces_of(&styled, 11, TokenKind::Function), "echo");
}

/// The headings sections fold under, as `(line, level, last line)`.
fn fold_headings(lines: &[&str]) -> Vec<(usize, u8, usize)> {
    let lines: Vec<String> = lines.iter().map(|line| (*line).to_owned()).collect();
    style_lines(&lines, &mut CodeHighlights::default())
        .headings
        .iter()
        .enumerate()
        .filter_map(|(line, heading)| heading.map(|found| (line, found.level, found.last_line)))
        .collect()
}

#[test]
fn headings_at_the_notes_own_level_are_recorded_for_folding() {
    assert_eq!(
        fold_headings(&["# One", "text", "", "### Three", "text", "## Two"]),
        [(0, 1, 0), (3, 3, 3), (5, 2, 5)]
    );
    assert_eq!(
        fold_headings(&["text", "#"]),
        [(1, 1, 1)],
        "an empty heading"
    );
    assert_eq!(fold_headings(&["text"]), []);
    assert_eq!(fold_headings(&[""]), []);
}

#[test]
fn a_heading_underlined_ends_on_its_underline() {
    assert_eq!(
        fold_headings(&[
            "Title",
            "=====",
            "text",
            "",
            "Part",
            "over two lines",
            "---",
            "x"
        ]),
        [(0, 1, 1), (4, 2, 6)]
    );
    // Text right above joins the heading, as markdown reads it.
    assert_eq!(fold_headings(&["text", "Part", "---"]), [(0, 2, 2)]);
}

#[test]
fn headings_in_quotes_lists_and_code_fold_nothing() {
    assert_eq!(
        fold_headings(&["> # Quoted", "", "- # Listed", "", "```", "# code", "```"]),
        []
    );
    assert_eq!(fold_headings(&["    # indented code"]), []);
}

/// Per line, `L` for a link's text, `^` for syntax and `.` for the rest.
fn link_masks(lines: &[&str]) -> Vec<String> {
    let lines: Vec<String> = lines.iter().map(|line| (*line).to_owned()).collect();
    styled(&lines)
        .iter()
        .map(|line| {
            let mask = |style: &TextStyle| match (style.markup, style.link) {
                (true, _) => '^',
                (false, true) => 'L',
                (false, false) => '.',
            };
            line.iter().map(mask).collect()
        })
        .collect()
}

#[test]
fn a_footnote_shows_as_a_link_without_its_caret_sign() {
    assert_eq!(
        link_masks(&["A claim[^1] here.", "", "[^1]: The *source*.", "    More."]),
        [".......L^LL......", "", "L^LL......^......^.", "........."]
    );
    // A label that nothing defines is text, and a definition alone is
    // still a footnote.
    assert_eq!(link_masks(&["A claim[^1] here."]), ["................."]);
    assert_eq!(link_masks(&["[^note]: Text"]), ["L^LLLLL......"]);
}

#[test]
fn a_footnote_keeps_the_styles_around_and_inside_it() {
    let lines = [
        "**bold[^1]**".to_owned(),
        String::new(),
        "[^1]: - [ ] task".to_owned(),
    ];
    let styling = style_lines(&lines, &mut CodeHighlights::default());
    assert!(
        styling.bytes[0][6..10]
            .iter()
            .all(|style| style.strong && style.link)
    );
    // A list inside a definition is a list.
    assert!(styling.items[2].is_some());
}
