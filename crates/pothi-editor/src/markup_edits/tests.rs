// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;

const MARKUPS: [Markup; 4] = [
    Markup::Strong,
    Markup::Emphasis,
    Markup::Strikethrough,
    Markup::Code,
];

/// `text` as lines, and the selection its `[` and `]` stand for, anchor
/// at `[`; a single `|` is a caret. The marks are taken out of the text.
fn marked(text: &str) -> (Vec<String>, (Position, Position)) {
    let mut lines = Vec::new();
    let (mut anchor, mut head) = (None, None);
    for (index, line) in text.split('\n').enumerate() {
        let mut plain = String::new();
        for character in line.chars() {
            let here = Some(Position::new(index, plain.len()));
            match character {
                '[' => anchor = here,
                ']' => head = here,
                '|' => (anchor, head) = (here, here),
                _ => plain.push(character),
            }
        }
        lines.push(plain);
    }
    let selection = (
        anchor.expect("the text marks an anchor"),
        head.expect("the text marks a head"),
    );
    (lines, selection)
}

/// `lines` after `replacement`, with its selection marked as [`marked`]
/// reads it.
fn shown(lines: &[String], replacement: &Replacement) -> String {
    assert_eq!(replacement.start.line, replacement.end.line);
    let index = replacement.start.line;
    let mut line = lines[index].clone();
    line.replace_range(
        replacement.start.byte..replacement.end.byte,
        &replacement.text,
    );
    let (anchor, head) = replacement.selection;
    assert_eq!((anchor.line, head.line), (index, index));
    if anchor == head {
        line.insert(head.byte, '|');
    } else {
        let (first, second) = if anchor < head {
            ('[', ']')
        } else {
            (']', '[')
        };
        line.insert(anchor.byte.max(head.byte), second);
        line.insert(anchor.byte.min(head.byte), first);
    }
    let mut lines = lines.to_vec();
    lines[index] = line;
    lines.join("\n")
}

/// The text after `markup` is toggled on `text`'s selection, marked the
/// same way; `None` where the command does not apply.
fn toggle(text: &str, markup: Markup) -> Option<String> {
    let (lines, selection) = marked(text);
    toggled(&lines, selection, markup).map(|replacement| shown(&lines, &replacement))
}

/// The text after the selection of `text` is made a link.
fn link(text: &str) -> Option<String> {
    let (lines, selection) = marked(text);
    linked(&lines, selection).map(|replacement| shown(&lines, &replacement))
}

/// The text after the caret's line of `text` is made a heading of level
/// `level`.
fn heading(text: &str, level: usize) -> Option<String> {
    let (lines, selection) = marked(text);
    headed(
        &lines,
        selection.1.line,
        HeadingLevel::ALL[level - 1],
        selection,
    )
    .map(|replacement| shown(&lines, &replacement))
}

#[test]
fn selected_text_gains_each_styles_markers_and_stays_selected() {
    let styled = MARKUPS.map(|markup| toggle("a [word] here", markup));
    assert_eq!(
        styled.map(Option::unwrap),
        [
            "a **[word]** here",
            "a *[word]* here",
            "a ~~[word]~~ here",
            "a `[word]` here"
        ]
    );
}

#[test]
fn toggling_again_takes_the_markers_off() {
    for markup in MARKUPS {
        let on = toggle("a [word] here", markup).unwrap();
        assert_eq!(toggle(&on, markup).as_deref(), Some("a [word] here"));
    }
}

#[test]
fn markers_selected_with_their_text_come_off_too() {
    assert_eq!(
        toggle("a [**word**] here", Markup::Strong).as_deref(),
        Some("a [word] here")
    );
    assert_eq!(
        toggle("a [~~word~~] here", Markup::Strikethrough).as_deref(),
        Some("a [word] here")
    );
    assert_eq!(toggle("[`x`]", Markup::Code).as_deref(), Some("[x]"));
    // Markers alone hold no text to free.
    assert_eq!(
        toggle("[~~~~]", Markup::Strikethrough).as_deref(),
        Some("~~[~~~~]~~")
    );
}

#[test]
fn a_selection_made_backwards_stays_backwards() {
    assert_eq!(
        toggle("a ]word[ here", Markup::Strong).as_deref(),
        Some("a **]word[** here")
    );
    assert_eq!(
        toggle("a **]word[** here", Markup::Strong).as_deref(),
        Some("a ]word[ here")
    );
}

#[test]
fn blanks_at_the_selections_ends_stay_outside_the_markers() {
    assert_eq!(
        toggle("a[ word ]here", Markup::Emphasis).as_deref(),
        Some("a *[word]* here")
    );
    assert_eq!(toggle("a[   ]b", Markup::Strong), None);
}

#[test]
fn strong_and_emphasis_share_their_asterisks() {
    // Emphasis joins strong text and leaves it again.
    assert_eq!(
        toggle("**[word]**", Markup::Emphasis).as_deref(),
        Some("***[word]***")
    );
    assert_eq!(
        toggle("***[word]***", Markup::Emphasis).as_deref(),
        Some("**[word]**")
    );
    // Strong joins emphasised text and leaves it again.
    assert_eq!(
        toggle("*[word]*", Markup::Strong).as_deref(),
        Some("***[word]***")
    );
    assert_eq!(
        toggle("***[word]***", Markup::Strong).as_deref(),
        Some("*[word]*")
    );
}

#[test]
fn a_caret_gets_a_pair_to_type_between_and_removes_an_empty_one() {
    assert_eq!(
        toggle("a | b", Markup::Strong).as_deref(),
        Some("a **|** b")
    );
    assert_eq!(
        toggle("a **|** b", Markup::Strong).as_deref(),
        Some("a | b")
    );
    assert_eq!(toggle("|", Markup::Code).as_deref(), Some("`|`"));
    assert_eq!(toggle("`|`", Markup::Code).as_deref(), Some("|"));
    assert_eq!(
        toggle("x~~|~~", Markup::Strikethrough).as_deref(),
        Some("x|")
    );
    // A caret inside a word styles nothing around it.
    assert_eq!(
        toggle("wo|rd", Markup::Emphasis).as_deref(),
        Some("wo*|*rd")
    );
}

#[test]
fn text_beyond_ascii_is_wrapped_at_its_own_bytes() {
    assert_eq!(
        toggle("नमस्ते [दुनिया]", Markup::Strong).as_deref(),
        Some("नमस्ते **[दुनिया]**")
    );
    assert_eq!(
        toggle("नमस्ते **[दुनिया]**", Markup::Strong).as_deref(),
        Some("नमस्ते [दुनिया]")
    );
}

#[test]
fn a_selection_over_several_lines_is_left_alone() {
    assert_eq!(toggle("one [two\nthree] four", Markup::Strong), None);
    assert_eq!(link("one [two\nthree] four"), None);
}

#[test]
fn a_selection_past_the_lines_is_left_alone() {
    let lines = vec!["short".to_owned()];
    let far = Position::new(3, 0);
    assert_eq!(toggled(&lines, (far, far), Markup::Strong), None);
    assert_eq!(linked(&lines, (far, far)), None);
    let beyond = (Position::new(0, 2), Position::new(0, 40));
    assert_eq!(toggled(&lines, beyond, Markup::Strong), None);
    assert_eq!(headed(&lines, 3, HeadingLevel::ALL[0], (far, far)), None);
}

#[test]
fn a_link_takes_the_selection_as_its_text_and_waits_for_its_address() {
    assert_eq!(
        link("see [the docs] now").as_deref(),
        Some("see [the docs](|) now")
    );
    assert_eq!(
        link("see ]the docs[ now").as_deref(),
        Some("see [the docs](|) now")
    );
    assert_eq!(link("see | now").as_deref(), Some("see [|]() now"));
    assert_eq!(link("see[ ]now"), None);
}

#[test]
fn a_line_becomes_a_heading_of_the_level_asked_for() {
    assert_eq!(heading("ti|tle", 1).as_deref(), Some("# ti|tle"));
    assert_eq!(heading("ti|tle", 3).as_deref(), Some("### ti|tle"));
    assert_eq!(heading("[title]", 6).as_deref(), Some("###### [title]"));
    assert_eq!(heading("|", 2).as_deref(), Some("## |"));
    assert_eq!(
        heading("above\nti|tle\nbelow", 2).as_deref(),
        Some("above\n## ti|tle\nbelow")
    );
}

#[test]
fn a_heading_changes_its_level_or_becomes_plain_text() {
    assert_eq!(heading("# ti|tle", 2).as_deref(), Some("## ti|tle"));
    assert_eq!(heading("### ti|tle", 1).as_deref(), Some("# ti|tle"));
    assert_eq!(heading("## ti|tle", 2).as_deref(), Some("ti|tle"));
    assert_eq!(heading("##   ti|tle", 2).as_deref(), Some("ti|tle"));
    assert_eq!(heading("##|", 2).as_deref(), Some("|"));
    // A caret among the old marker's characters ends up after the new.
    assert_eq!(heading("#|## title", 1).as_deref(), Some("# |title"));
    assert_eq!(heading("|## title", 1).as_deref(), Some("# |title"));
    // Up to three spaces may come before a heading and stay.
    assert_eq!(heading("  ## ti|tle", 1).as_deref(), Some("  # ti|tle"));
}

#[test]
fn hashes_that_start_no_heading_are_text() {
    assert_eq!(heading("#tag |here", 1).as_deref(), Some("# #tag |here"));
    assert_eq!(
        heading("####### sev|en", 2).as_deref(),
        Some("## ####### sev|en")
    );
}

#[test]
fn a_line_indented_as_code_is_made_no_heading() {
    assert_eq!(heading("    co|de", 1), None);
    assert_eq!(heading("\tco|de", 1), None);
}

#[test]
fn a_selection_on_other_lines_keeps_its_place() {
    let lines = vec!["title".to_owned(), "body".to_owned()];
    let selection = (Position::new(1, 1), Position::new(1, 3));
    let replacement = headed(&lines, 0, HeadingLevel::ALL[1], selection).unwrap();
    assert_eq!(replacement.selection, selection);
    assert_eq!(replacement.text, "## ");
}

#[test]
fn levels_run_from_one_to_six() {
    assert_eq!(
        HeadingLevel::ALL.map(HeadingLevel::number),
        [1, 2, 3, 4, 5, 6]
    );
}

#[test]
fn every_formatting_has_an_id_of_its_own() {
    let mut ids = Formatting::ALL.map(Formatting::id).to_vec();
    assert_eq!(ids[0], "editor.bold");
    assert_eq!(ids[10], "editor.heading-6");
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), Formatting::ALL.len());
}

#[test]
fn each_formatting_makes_its_own_edit() {
    let (lines, selection) = marked("some [text] here");
    let texts: Vec<String> = Formatting::ALL
        .into_iter()
        .map(|formatting| {
            let replacement = formatted(&lines, selection, formatting).unwrap();
            shown(&lines, &replacement)
        })
        .collect();
    assert_eq!(
        texts,
        [
            "some **[text]** here",
            "some *[text]* here",
            "some ~~[text]~~ here",
            "some `[text]` here",
            "some [text](|) here",
            "# some [text] here",
            "## some [text] here",
            "### some [text] here",
            "#### some [text] here",
            "##### some [text] here",
            "###### some [text] here",
        ]
    );
}
