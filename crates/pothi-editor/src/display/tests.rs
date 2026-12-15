// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `display.rs`. As its child module they reach its
//! private items.

use super::*;
use crate::markdown::style_lines;

/// The byte styles of `lines`, styled with no highlights kept from before.
fn styled(lines: &[String]) -> Vec<Vec<TextStyle>> {
    style_lines(lines, &mut pothi_highlight::CodeHighlights::default()).bytes
}

fn display(source: &str, view: LineView) -> DisplayLine {
    let styles = styled(&[source.to_owned()]);
    DisplayLine::new(source, &styles[0], view)
}

#[test]
fn rendered_view_drops_syntax_and_source_view_keeps_it() {
    assert_eq!(display("a **b** c", LineView::Rendered).text(), "a b c");
    assert_eq!(display("a **b** c", LineView::Source).text(), "a **b** c");
}

#[test]
fn maps_round_trip_on_visible_text() {
    let line = display("a **b** c", LineView::Rendered);
    // 'b' is shown at 2 and sits at 4 in the source.
    assert_eq!(line.to_source(2), 4);
    assert_eq!(line.to_display(4), 2);
    // Hidden bytes land on the next shown byte: the opening "**" maps to 'b'.
    assert_eq!(line.to_display(2), 2);
    assert_eq!(line.to_display(3), 2);
    // The ends map to the ends.
    assert_eq!(line.to_source(line.text().len()), "a **b** c".len());
    assert_eq!(line.to_display(999), line.text().len());
}

#[test]
fn runs_cover_the_text_and_split_on_style() {
    let line = display("a **b** c", LineView::Rendered);
    let covered: usize = line.runs().iter().map(|r| r.range.len()).sum();
    assert_eq!(covered, line.text().len());
    assert_eq!(line.runs().len(), 3);
    assert!(line.runs()[1].style.strong);
}

#[test]
fn paragraph_separators_show_as_stand_ins_of_the_same_length() {
    for separator in ['\r', '\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2029}'] {
        let stand_in = shown_as(separator);
        assert_ne!(stand_in, separator);
        assert_eq!(stand_in.len_utf8(), separator.len_utf8(), "{separator:?}");
    }
    let source = "क\u{2029}hi\r";
    for view in [LineView::Rendered, LineView::Source] {
        let line = display(source, view);
        assert_eq!(line.text(), "क\u{21b5}hi ");
        assert_eq!(line.to_source(6), 6);
    }
}

#[test]
fn multibyte_characters_map_by_byte() {
    let source = "*क*";
    let line = display(source, LineView::Rendered);
    assert_eq!(line.text(), "क");
    assert_eq!(line.to_source(0), 1);
    assert_eq!(line.to_source("क".len()), source.len());
}

#[test]
fn style_before_follows_the_caret_side() {
    let line = display("# Title", LineView::Source);
    assert_eq!(line.style_before(0).heading, 1);
    assert_eq!(line.style_before(4).heading, 1);
}

/// Lines a hostile or broken note could hold: deep nesting and long runs
/// of markup characters, which some parsers handle in quadratic time or
/// with unbounded recursion.
#[test]
fn a_quotes_marker_shows_as_a_bar_away_from_the_caret() {
    let source = "> > [!tip] Try it";
    let rendered = display(source, LineView::Rendered);
    assert_eq!(
        rendered.text(),
        format!("{QUOTE_BAR} {QUOTE_BAR} tip Try it")
    );
    // A bar is longer than the `>` it stands for: every byte of it shows
    // the marker's start, and bytes after it map back in step.
    let bar = QUOTE_BAR.len_utf8();
    assert_eq!(rendered.to_source(0), 0);
    assert_eq!(rendered.to_source(bar - 1), 0);
    assert_eq!(rendered.to_source(bar), 1);
    assert_eq!(rendered.to_source(bar + 1), 2);
    // The hidden `[!` lands where the kind word shows.
    assert_eq!(rendered.to_display(4), 2 * bar + 2);
    assert_eq!(rendered.to_display(6), 2 * bar + 2);
    let shown_as_source = display(source, LineView::Source);
    assert_eq!(shown_as_source.text(), source);
}

fn pathological_notes() -> Vec<String> {
    let mut notes = vec![
        "[".repeat(20_000),
        "*".repeat(20_000),
        "_a".repeat(10_000),
        "`".repeat(20_000),
        "> ".repeat(5_000) + "deep",
        // Quotes nested on one line, each a callout (D90).
        "> [!note] ".repeat(3_000),
        // A quote of many lines, markers at every depth.
        "> > > text\n".repeat(4_000),
        "- ".repeat(5_000) + "deep",
        "[[".repeat(10_000),
        "**a ".repeat(5_000),
        "![x](".repeat(5_000),
        "<".repeat(20_000),
        // Items nested on one line, each spanning every line after it:
        // lines of text, blank lines, and empty items to recover (D51).
        "- ".repeat(5_000) + "deep\n" + &"lazy\n".repeat(5_000),
        "- ".repeat(5_000) + "deep" + &"\n".repeat(5_000),
        "- [ ] a\n".to_owned() + &"    - \n".repeat(5_000),
        // Frontmatter (D83): thousands of properties, and a block of list
        // items that never closes.
        "---\n".to_owned() + &"tags: [a, #b, \"c\"]\n".repeat(5_000) + "---\n# after",
        "---\n".to_owned() + &"- a\n".repeat(20_000),
        "---\ntags:\n".to_owned() + &"  - a\n".repeat(20_000) + "---",
        // Images: thousands on one line, and nested inside each other's alt
        // text (D55).
        "![[a.png|1]]".repeat(5_000),
        "![".repeat(5_000) + &"](a.png)".repeat(5_000),
        "**a ".repeat(5_000) + &"![x](a.png)".repeat(5_000),
        // Tables (D71): thousands of columns, thousands of rows, rows far
        // wider than their header, and markup left open across cells.
        "|a".repeat(5_000) + "|\n" + &"|-".repeat(5_000) + "|\n" + &"|b".repeat(5_000),
        "| a | b |\n|---|---|\n".to_owned() + &"| **x | [[y |\n".repeat(5_000),
        "| a |\n|---|\n".to_owned() + &"| x ".repeat(20_000),
    ];
    notes.push((0..5_000).fold(String::new(), |mut note, depth| {
        note.push_str(&"  ".repeat(depth % 200));
        note.push_str(
            "- item
",
        );
        note
    }));
    notes
}

fn check_line(source: &str, styles: &[TextStyle]) {
    assert_eq!(styles.len(), source.len(), "one style per byte");
    for view in [LineView::Rendered, LineView::Source] {
        let line = DisplayLine::new(source, styles, view);
        let text = line.text();
        if view == LineView::Source {
            let shown: String = source.chars().map(shown_as).collect();
            assert_eq!(text, shown);
        }
        // The runs tile the shown text exactly.
        let mut covered = 0;
        for run in line.runs() {
            assert_eq!(run.range.start, covered);
            assert!(run.range.end > run.range.start);
            covered = run.range.end;
        }
        assert_eq!(covered, text.len());
        // Every shown character maps back to the source character it
        // shows, and the maps never run backwards.
        let mut previous = 0;
        for (display, character) in text.char_indices() {
            let source_byte = line.to_source(display);
            assert!(source_byte >= previous);
            assert!(source.is_char_boundary(source_byte));
            assert_eq!(
                source[source_byte..]
                    .chars()
                    .next()
                    .and_then(|shown_here| shown(shown_here, &styles[source_byte], view)),
                Some(character)
            );
            assert_eq!(line.to_display(source_byte), display);
            previous = source_byte;
        }
        for byte in 0..=source.len() {
            assert!(text.is_char_boundary(line.to_display(byte)));
        }
    }
}

#[test]
fn pathological_notes_style_and_display_without_breaking() {
    for note in pathological_notes() {
        let lines: Vec<String> = note.split('\n').map(str::to_owned).collect();
        let styles = styled(&lines);
        assert_eq!(styles.len(), lines.len());
        for (line, styles) in lines.iter().zip(&styles) {
            check_line(line, styles);
        }
    }
}

/// Random notes built from markdown's special characters, scripts with
/// combining marks and emoji, and both kinds of line break: whatever a
/// note holds, styling and display keep their contracts.
#[test]
fn random_notes_keep_every_display_invariant() {
    const TOKENS: [&str; 47] = [
        "*",
        "**",
        "_",
        "~~",
        "`",
        "```",
        "```rust\n",
        "~~~py\n",
        "let x = 'a'; // c\n",
        "[",
        "]",
        "(",
        ")",
        "[[",
        "]]",
        "!",
        "#",
        "# ",
        "> ",
        "- ",
        "1. ",
        "* ",
        "2) ",
        "- [ ] ",
        "- [x] ",
        "[ ]",
        "    ",
        "\t",
        "\\",
        "<",
        " ",
        "\n",
        "\r\n",
        "word",
        "स्ते",
        "e\u{301}👍🏽",
        "![[",
        "|300",
        "a.png",
        "](b.png)",
        "|",
        " | ",
        "\n|---|:-:|\n",
        "\\|",
        "> ",
        "[!note] ",
        "\n> [!bug]- ",
    ];
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = |bound: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        usize::try_from(state % u64::try_from(bound).unwrap()).unwrap()
    };
    for round in 0..300 {
        let mut note: String = (0..next(120)).map(|_| TOKENS[next(TOKENS.len())]).collect();
        // Every fourth note opens with frontmatter (D83).
        if round % 4 == 0 {
            note.insert_str(0, "---\ntags: [a, b]\nmore:\n  - c\n---\n");
        }
        let lines: Vec<String> = note
            .split('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line).to_owned())
            .collect();
        let styles = styled(&lines);
        assert_eq!(styles.len(), lines.len(), "{note:?}");
        for (line, styles) in lines.iter().zip(&styles) {
            check_line(line, styles);
        }
    }
}

#[test]
fn a_fence_shows_only_its_label_away_from_the_caret() {
    let lines = ["```rust".to_owned(), "let x".to_owned(), "```".to_owned()];
    let styles = styled(&lines);
    let opening = DisplayLine::new(&lines[0], &styles[0], LineView::Rendered);
    assert_eq!(opening.text(), "rust");
    let closing = DisplayLine::new(&lines[2], &styles[2], LineView::Rendered);
    assert_eq!(closing.text(), "");
    let source = DisplayLine::new(&lines[0], &styles[0], LineView::Source);
    assert_eq!(source.text(), "```rust");
    // The label and the code are separate runs, each with its own style.
    let code = DisplayLine::new(&lines[1], &styles[1], LineView::Rendered);
    assert!(code.runs().len() >= 2);
}

#[test]
fn a_bullet_shows_as_a_bullet_away_from_the_caret() {
    let rendered = display("- milk", LineView::Rendered);
    assert_eq!(rendered.text(), "\u{2022} milk");
    // The bullet's three bytes all show the marker's one.
    assert_eq!(rendered.to_source(0), 0);
    assert_eq!(rendered.to_source(3), 1);
    assert_eq!(rendered.to_display(1), 3);
    assert_eq!(display("- milk", LineView::Source).text(), "- milk");
    assert_eq!(display("1. milk", LineView::Rendered).text(), "1. milk");
}

#[test]
fn a_task_shows_its_checkbox_alone_away_from_the_caret() {
    let open = display("- [ ] call", LineView::Rendered);
    assert_eq!(open.text(), "\u{2003} call");
    assert_eq!(open.to_source(0), 2);
    assert_eq!(open.to_source(3), 5);
    let done = display("- [x] called", LineView::Rendered);
    assert_eq!(done.text(), "\u{2003} called");
    let box_style = done.runs()[0].style;
    assert_eq!(box_style.task, TaskBox::Done);
    assert!(done.runs().last().is_some_and(|run| run.style.task_done));
    assert_eq!(display("- [ ] call", LineView::Source).text(), "- [ ] call");
    // A numbered task keeps its number.
    assert_eq!(
        display("3. [ ] call", LineView::Rendered).text(),
        "3. \u{2003} call"
    );
}
