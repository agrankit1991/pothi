// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `outline.rs`. As its child module they reach its private
//! items.

use super::*;

/// A link as the tests compare it: target, heading and form.
type Target = (String, Option<String>, LinkForm);

const NO_LINKS: [Target; 0] = [];

fn targets(text: &str) -> Vec<Target> {
    outline(text)
        .links
        .into_iter()
        .map(|link| (link.target, link.heading, link.form))
        .collect()
}

fn wiki(target: &str, heading: Option<&str>) -> Target {
    (target.into(), heading.map(Into::into), LinkForm::Wikilink)
}

#[test]
fn headings_keep_their_level_and_plain_text() {
    let text = "# Plan\n\nbody\n\n## Step *two* with `code`\n\nSetext\n---\n";
    let headings = outline(text).headings;
    let found: Vec<(u8, &str)> = headings
        .iter()
        .map(|heading| (heading.level, heading.text.as_str()))
        .collect();
    assert_eq!(
        found,
        [(1, "Plan"), (2, "Step two with code"), (2, "Setext")]
    );
    assert_eq!(&text[headings[0].range.clone()], "# Plan\n");
}

#[test]
fn wikilinks_give_their_note_and_heading() {
    let text = "See [[Plan]], [[projects/Old|the old one]] and [[Plan#Steps]].";
    assert_eq!(
        targets(text),
        [
            wiki("Plan", None),
            wiki("projects/Old", None),
            wiki("Plan", Some("Steps"))
        ]
    );
    let first = &outline(text).links[0];
    assert_eq!(&text[first.range.clone()], "[[Plan]]");
}

#[test]
fn links_in_table_cells_count_with_an_escaped_pipe_before_their_text() {
    let text = "| Note | Why |\n|---|---|\n| [[Plan]] | [[projects/Old\\|the old one]] |\n";
    assert_eq!(
        targets(text),
        [wiki("Plan", None), wiki("projects/Old", None)]
    );
    // Each target can be rewritten where it stands, the `\\|` left alone.
    let written: Vec<&str> = outline(text)
        .links
        .iter()
        .map(|link| {
            &text[link
                .written
                .as_ref()
                .expect("written in place")
                .range
                .clone()]
        })
        .collect();
    assert_eq!(written, ["Plan", "projects/Old"]);
    // Outside a table the backslash is part of what the link names.
    assert_eq!(targets("[[Old\\|x]]"), [wiki("Old\\", None)]);
}

#[test]
fn links_to_a_heading_of_the_same_note_have_no_target() {
    assert_eq!(targets("[[#Steps]]"), [wiki("", Some("Steps"))]);
    assert_eq!(
        targets("[back](#Top)"),
        [(String::new(), Some("Top".into()), LinkForm::Markdown)]
    );
    assert_eq!(targets("[[#]]"), NO_LINKS);
}

#[test]
fn embeds_and_relative_markdown_links_count_but_web_links_do_not() {
    let text = "![[Diagram.png]] ![photo](img/cat%20one.jpg) \
                [old](../Old%20Plan.md#Why) <https://example.org> \
                [site](https://example.org) [mail](mailto:a@b.c) <a@b.c> \
                [vault](obsidian://open?vault=x)";
    assert_eq!(
        targets(text),
        [
            ("Diagram.png".into(), None, LinkForm::Embed),
            ("img/cat one.jpg".into(), None, LinkForm::Embed),
            (
                "../Old Plan.md".into(),
                Some("Why".into()),
                LinkForm::Markdown
            ),
        ]
    );
}

#[test]
fn a_markdown_link_that_is_not_utf8_once_decoded_is_left_out() {
    assert_eq!(targets("[bad](%FF.md)"), NO_LINKS);
}

#[test]
fn tasks_are_the_list_items_that_open_with_a_checkbox() {
    let text = "- [ ] buy milk\n- [x] done **well**  \n- plain item\n  - [X] nested\r\n1. [ ]\n[ ] no item\n```\n- [ ] code\n```\n> - [ ] quoted";
    let tasks = outline(text).tasks;
    let told: Vec<(bool, &str, &str)> = tasks
        .iter()
        .map(|task| {
            (
                task.is_done,
                task.text.as_str(),
                &text[task.checkbox.clone()],
            )
        })
        .collect();
    assert_eq!(
        told,
        [
            (false, "buy milk", "[ ]"),
            (true, "done **well**", "[x]"),
            (true, "nested", "[X]"),
            (false, "", "[ ]"),
            (false, "quoted", "[ ]"),
        ]
    );
    assert_eq!(outline("no tasks here").tasks.len(), 0);
}

#[test]
fn code_holds_no_links_or_tags() {
    let text =
        "`[[Inline]] #inline`\n\n```\n[[Fenced]] #fenced\n```\n\n    [[Indented]] #indented\n";
    let found = outline(text);
    assert!(found.links.is_empty(), "{:?}", found.links);
    assert!(found.tags.is_empty(), "{:?}", found.tags);
}

#[test]
fn tags_come_from_text_and_headings_but_not_from_link_labels() {
    let text = "# Plan #draft\n\nWork on #pothi/index today. [[Note|#label]] [x #no](Note.md)\n\n- #listed\n> #quoted\n";
    assert_eq!(
        outline(text).tags,
        ["draft", "pothi/index", "listed", "quoted"]
    );
}

#[test]
fn schemes_are_letters_then_letters_digits_or_plus_minus_dot() {
    assert!(has_scheme("https://x"));
    assert!(has_scheme("git+ssh://x"));
    assert!(!has_scheme("Note.md"));
    assert!(!has_scheme("1a:b"));
    assert!(!has_scheme(":x"));
    assert!(!has_scheme("a b:c"));
}

#[test]
fn frontmatter_gives_its_tags_first_and_no_heading_link_or_inline_tag() {
    let text = "---\ntags: [work, idea]\nnote: \"#hidden [[Elsewhere]]\"\n---\n# Plan #inline\n\n[[Note]] #later\n";
    let found = outline(text);
    assert_eq!(found.tags, ["work", "idea", "inline", "later"]);
    assert_eq!(found.headings.len(), 1);
    assert_eq!(&text[found.headings[0].range.clone()], "# Plan #inline\n");
    assert_eq!(targets(text), [wiki("Note", None)]);
    assert_eq!(&text[found.links[0].range.clone()], "[[Note]]");
}
