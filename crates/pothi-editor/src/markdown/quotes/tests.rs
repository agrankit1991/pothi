// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `quotes.rs`. As its child module they reach its
//! private items.

use super::*;
use crate::markdown::style_lines;
use pothi_highlight::CodeHighlights;

/// How `note` is styled, a line at a time.
fn styled(note: &str) -> Vec<Vec<TextStyle>> {
    let lines: Vec<String> = note.split('\n').map(str::to_owned).collect();
    style_lines(&lines, &mut CodeHighlights::default()).bytes
}

/// The bytes of each line of `note` that are a quote's marker.
fn markers(note: &str) -> Vec<Vec<usize>> {
    styled(note)
        .iter()
        .map(|line| {
            line.iter()
                .enumerate()
                .filter(|(_, style)| style.quote_marker)
                .map(|(at, _)| at)
                .collect()
        })
        .collect()
}

#[test]
fn every_line_of_a_quote_has_its_marker_and_other_lines_none() {
    assert_eq!(
        markers("before\n> one\n>two\n   > three\n\nafter > not"),
        [vec![], vec![0], vec![0], vec![3], vec![], vec![]]
    );
}

#[test]
fn a_line_continued_without_its_marker_has_none() {
    // The second line belongs to the quote's paragraph all the same.
    assert_eq!(markers("> one\nlazy\n> three"), [vec![0], vec![], vec![0]]);
}

#[test]
fn nested_quotes_mark_one_marker_each() {
    assert_eq!(
        markers("> outer\n> > inner\n>> tight\n> back"),
        [vec![0], vec![0, 2], vec![0, 1], vec![0]]
    );
    // A line of the inner quote written with the outer marker alone.
    assert_eq!(markers("> > inner\n> lazy"), [vec![0, 2], vec![0]]);
}

#[test]
fn a_quote_in_a_list_item_is_marked_where_it_starts() {
    assert_eq!(
        markers("- > quoted\n  > more\n- plain"),
        [vec![2], vec![2], vec![]]
    );
    assert_eq!(
        markers("> - > deep\n>   > deeper"),
        [vec![0, 4], vec![0, 4]]
    );
}

#[test]
fn a_marker_in_code_is_code() {
    // The quote holds a code block whose line starts with `>`.
    assert_eq!(
        markers("> ```\n> > code\n> ```"),
        [vec![0], vec![0], vec![0]]
    );
    assert_eq!(markers("```\n> code\n```").concat().len(), 0);
    assert_eq!(markers("\\> escaped"), [Vec::<usize>::new()]);
}

/// The callout of each byte of `line`, as one letter: `.` for none.
fn callouts(line: &[TextStyle]) -> String {
    line.iter()
        .map(|style| match style.callout {
            Callout::None => '.',
            Callout::Info => 'i',
            Callout::Success => 's',
            Callout::Warning => 'w',
            Callout::Danger => 'd',
            Callout::Other => 'o',
        })
        .collect()
}

/// The bytes of `line` that are markup, as text: `^` where one is.
fn markup(line: &[TextStyle]) -> String {
    line.iter()
        .map(|style| if style.markup { '^' } else { '.' })
        .collect()
}

#[test]
fn a_quote_that_opens_with_a_kind_is_a_callout() {
    let styles = styled("> [!warning] Mind the gap\n> text\n\n> plain");
    //                    > [!warning] Mind the gap
    assert_eq!(callouts(&styles[0]), "w...wwwwwww..............");
    assert_eq!(markup(&styles[0]), "..^^.......^.............");
    assert!(styles[0][4..11].iter().all(|style| style.strong));
    assert!(!styles[0][13].strong);
    // Its other lines' markers carry its colour; another quote's do not.
    assert_eq!(callouts(&styles[1]), "w.....");
    assert_eq!(callouts(&styles[3]), ".......");
    assert!(styles[3][0].quote_marker);
}

#[test]
fn kinds_are_told_by_name_whatever_their_case() {
    let kind = |note: &str| styled(note)[0][0].callout;
    assert_eq!(kind("> [!NOTE]"), Callout::Info);
    assert_eq!(kind("> [!tip] Try this"), Callout::Info);
    assert_eq!(kind("> [!Success]"), Callout::Success);
    assert_eq!(kind("> [!caution]"), Callout::Warning);
    assert_eq!(kind("> [!bug] Crash"), Callout::Danger);
    assert_eq!(kind("> [!quote]"), Callout::Other);
    assert_eq!(kind("> [!my-own_kind2]"), Callout::Other);
    assert_eq!(kind(">[!note] tight"), Callout::Info);
}

#[test]
fn a_fold_sign_after_the_kind_is_markup_too() {
    let styles = styled("> [!faq]- Folded\n\n> [!faq]+\n> [!faq] in the same quote");
    assert_eq!(markup(&styles[0]), "..^^...^^.......");
    assert_eq!(markup(&styles[2]), "..^^...^^");
    // Only a quote's first line names its kind.
    assert!(styles[3].iter().all(|style| !style.markup));
}

#[test]
fn text_that_only_looks_like_a_kind_is_a_plain_quote() {
    for note in [
        "> [!] empty",
        "> [!two words]",
        "> [!note]glued",
        "> [!note",
        "> text [!note]",
        "> [note]",
        &format!("> [!{}]", "a".repeat(MAX_KIND_BYTES + 1)),
    ] {
        let styles = styled(note);
        assert_eq!(styles[0][0].callout, Callout::None, "{note}");
        assert!(styles[0][0].quote_marker, "{note}");
        assert!(!styles[0][2].markup, "{note}");
    }
    // The longest kind still counts.
    let longest = format!("> [!{}]", "a".repeat(MAX_KIND_BYTES));
    assert_eq!(styled(&longest)[0][0].callout, Callout::Other);
}

#[test]
fn a_nested_callout_colours_its_own_markers() {
    let styles = styled("> [!note]\n> > [!danger] Inner\n> > text\n> outer");
    assert_eq!(callouts(&styles[1]), "i.d...dddddd.......");
    assert_eq!(callouts(&styles[2]), "i.d.....");
    assert_eq!(callouts(&styles[3]), "i......");
}

#[test]
fn notes_without_quotes_and_deep_ones_are_marked_in_one_pass() {
    assert_eq!(markers("plain\ntext").concat().len(), 0);
    let deep = "> ".repeat(2_000) + "deep";
    assert_eq!(markers(&deep)[0].len(), 2_000);
}
