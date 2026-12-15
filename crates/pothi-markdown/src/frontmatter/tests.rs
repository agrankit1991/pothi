// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `frontmatter.rs`. As its child module they reach its
//! private items.

use super::*;

fn tags(text: &str) -> Vec<String> {
    frontmatter(text)
        .expect("the note opens with frontmatter")
        .tags()
}

#[test]
fn frontmatter_is_the_block_between_two_fences_at_the_notes_top() {
    let text = "---\ntags: [a]\ntitle: Plan\n---\n# Plan\n";
    let found = frontmatter(text).unwrap();
    assert_eq!(
        &text[found.range.clone()],
        "---\ntags: [a]\ntitle: Plan\n---"
    );
    assert_eq!(&text[found.content.clone()], "tags: [a]\ntitle: Plan\n");
    assert_eq!(&text[found.note_start()..], "# Plan\n");

    // The block may be all of the note, and may be empty.
    let text = "---\ntags: a\n---";
    let found = frontmatter(text).unwrap();
    assert_eq!(found.range, 0..text.len());
    assert_eq!(found.note_start(), text.len());
    let found = frontmatter("--- \n---\t\nbody").unwrap();
    assert_eq!(found.content, 5..5);
    assert_eq!(found.range, 0..9);
    assert_eq!(found.note_start(), 10);
    assert_eq!(found.tags().len(), 0);
}

#[test]
fn a_note_that_opens_otherwise_has_no_frontmatter() {
    for text in [
        "",
        "---",
        "# Plan\n---\ntags: a\n---\n",
        "\n---\ntags: a\n---\n",
        " ---\ntags: a\n---\n",
        "----\ntags: a\n---\n",
        "---\ntags: a\n",
        "---\ntags: a\n----\n",
        // A rule, prose and another rule stay what they are.
        "---\nSome words here\n---\n",
        "---\nhttps://example.org\n---\n",
        "---\n: no key\n---\n",
    ] {
        assert_eq!(frontmatter(text), None, "{text:?}");
    }
}

#[test]
fn lines_among_properties_are_comments_items_and_indented_lines() {
    let text = "---\n# a comment\n\nlist:\n- one\n  - two\nnested:\n  key: value\n\ttabbed\ndate created: 2026-01-02\nempty:\n---\n";
    assert!(frontmatter(text).is_some());
}

#[test]
fn tags_are_read_in_every_form_obsidian_writes() {
    assert_eq!(
        tags("---\ntags: [work, idea/new]\n---\n"),
        ["work", "idea/new"]
    );
    assert_eq!(
        tags("---\ntags:\n  - work\n  - idea\n---\n"),
        ["work", "idea"]
    );
    assert_eq!(
        tags("---\ntags:\n- work\n-\n- idea\ntitle: x\n---\n"),
        ["work", "idea"]
    );
    assert_eq!(tags("---\ntags: work\n---\n"), ["work"]);
    assert_eq!(
        tags("---\ntags: work, idea other\n---\n"),
        ["work", "idea", "other"]
    );
    assert_eq!(
        tags("---\ntag: work\nTAGS: [idea]\n---\n"),
        ["work", "idea"]
    );
    assert_eq!(
        tags("---\ntags: [\"work\", 'idea', \"#marked\"]\n---\n"),
        ["work", "idea", "marked"]
    );
    assert_eq!(tags("---\ntags: [work, idea\n---\n"), ["work", "idea"]);
    assert_eq!(
        tags("---\ntags:\n  - \"work\"\n  - #idea\n---\n"),
        ["work", "idea"]
    );
}

#[test]
fn values_that_are_no_tags_and_other_properties_give_none() {
    assert_eq!(tags("---\ntags: [2026, a.b, , ok]\n---\n"), ["ok"]);
    assert_eq!(tags("---\ntitle: tags\nalias: [tags]\n---\n").len(), 0);
    assert_eq!(tags("---\ntags:\ntitle: x\n---\n").len(), 0);
    // Items belong to the key right above them.
    assert_eq!(tags("---\ntags:\n\n- late\n---\n").len(), 0);
    assert_eq!(tags("---\nother:\n- a\ntags: b\n---\n"), ["b"]);
    // An indented key is another property's.
    assert_eq!(tags("---\nmore:\n  tags: [a]\n---\n").len(), 0);
}

#[test]
fn aliases_are_read_in_every_form_and_keep_their_blanks() {
    let aliases = |text: &str| frontmatter(text).map(|found| found.aliases());
    assert_eq!(
        aliases("---\naliases: [Road map, \"The Plan\"]\n---\n"),
        Some(vec!["Road map".to_owned(), "The Plan".to_owned()])
    );
    assert_eq!(
        aliases("---\naliases:\n  - Road map\n  - 'Q3'\nalias: Sketch, Draft one\n---\n"),
        Some(vec![
            "Road map".to_owned(),
            "Q3".to_owned(),
            "Sketch".to_owned(),
            "Draft one".to_owned()
        ])
    );
    // A value that would break the label of a link is no alias, and
    // neither is an empty one.
    assert_eq!(
        aliases("---\nAliases: [a|b, , c]d, ok]\ntags: [work]\n---\n"),
        Some(vec!["ok".to_owned()])
    );
    assert_eq!(aliases("---\ntags: [work]\n---\n"), Some(Vec::new()));
}

#[test]
fn quotes_come_off_in_pairs() {
    assert_eq!(unquoted(" \"a b\" "), "a b");
    assert_eq!(unquoted("'a'"), "a");
    assert_eq!(unquoted("\"a'"), "\"a'");
    assert_eq!(unquoted("\""), "\"");
    assert_eq!(unquoted("a"), "a");
}
