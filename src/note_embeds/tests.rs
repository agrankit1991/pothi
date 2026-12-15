// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `note_embeds.rs`. As its child module they reach its
//! private items.

use super::*;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

/// An index of notes given as (path, text).
fn index(notes: &[(&str, &str)]) -> Index {
    Index::new(notes.iter().map(|&(note, text)| (path(note), text)))
}

const GUIDE: &str = "---\ntags: [doc]\n---\n# Guide\nintro\n\n## Setup\nsteps\n\n### Details\nmore\n\n## Use\nend\n";

/// The vault's notes: `plan.md` embeds, `guide.md` is embedded.
fn notes() -> Index {
    index(&[("plan.md", ""), ("guide.md", GUIDE), ("shot.png", "")])
}

/// What each embed of `document` shows, as text.
fn shown(embeds: &NoteEmbeds, document: &Document, index: &Index) -> Vec<String> {
    let from = path("plan.md");
    document
        .embeds()
        .map(|embed| match embeds.view(embed, Some(&from), index) {
            Some(EmbedView::Note(text)) => text.to_string(),
            Some(EmbedView::Notice(text)) => {
                format!("notice: {}", text.replace(['\u{2068}', '\u{2069}'], ""))
            }
            Some(EmbedView::Pending) => "pending".to_owned(),
            Some(EmbedView::Image(_)) => "an image".to_owned(),
            None => "not a note".to_owned(),
        })
        .collect()
}

/// Starts the reads `document` needs and ends each with `text`.
fn read_all(embeds: &mut NoteEmbeds, document: &Document, index: &Index, text: Option<&str>) {
    let from = path("plan.md");
    for (note, ticket) in embeds.start_reading(document, Some(&from), index) {
        embeds.read(&note, ticket, text.map(str::to_owned));
    }
    // What the embeds show is worked out from the texts read.
    assert_eq!(embeds.start_reading(document, Some(&from), index).len(), 0);
}

#[test]
fn an_embedded_note_shows_its_text_without_its_frontmatter() {
    let index = notes();
    let document =
        Document::new("see\n![[guide]]\n![[shot.png]] ![[gone]] ![](https://x.org/a.png)");
    let mut embeds = NoteEmbeds::default();
    // Nothing shows before the note is read; other embeds are not notes.
    assert_eq!(
        shown(&embeds, &document, &index),
        ["pending", "not a note", "not a note", "not a note"]
    );
    read_all(&mut embeds, &document, &index, Some(GUIDE));
    assert_eq!(
        shown(&embeds, &document, &index)[0],
        "# Guide\nintro\n\n## Setup\nsteps\n\n### Details\nmore\n\n## Use\nend"
    );
}

#[test]
fn an_embed_that_names_a_heading_shows_its_section() {
    let index = notes();
    let document = Document::new(
        "![[guide#Setup]]\n![[guide#use]]\n![[guide#Guide]]\n![[guide#Nowhere]]\n![[guide#  DETAILS ]]",
    );
    let mut embeds = NoteEmbeds::default();
    read_all(&mut embeds, &document, &index, Some(GUIDE));
    assert_eq!(
        shown(&embeds, &document, &index),
        [
            // Down to the next heading of its level, the deeper ones in.
            "## Setup\nsteps\n\n### Details\nmore",
            "## Use\nend",
            // The first heading holds the whole note under it.
            "# Guide\nintro\n\n## Setup\nsteps\n\n### Details\nmore\n\n## Use\nend",
            "notice: No heading \"Nowhere\" in guide",
            "### Details\nmore",
        ]
    );
}

#[test]
fn one_note_is_read_once_however_many_embeds_name_it() {
    let index = notes();
    let document = Document::new("![[guide]]\n![[guide#Setup]]\n![[guide]]");
    let from = path("plan.md");
    let mut embeds = NoteEmbeds::default();
    let started = embeds.start_reading(&document, Some(&from), &index);
    assert_eq!(started.len(), 1);
    assert_eq!(started[0].0, path("guide.md"));
    // While it is read nothing more starts.
    assert_eq!(
        embeds.start_reading(&document, Some(&from), &index).len(),
        0
    );
    // A read under another ticket is not the one waited for.
    let (note, ticket) = started[0].clone();
    embeds.read(&note, EmbedTicket(ticket.0 + 7), Some("stray".to_owned()));
    embeds.read(&path("other.md"), ticket, Some("stray".to_owned()));
    assert_eq!(shown(&embeds, &document, &index)[0], "pending");
    embeds.read(&note, ticket, Some(GUIDE.to_owned()));
    assert_eq!(
        embeds.start_reading(&document, Some(&from), &index).len(),
        0
    );
    assert_eq!(
        shown(&embeds, &document, &index)[1],
        "## Setup\nsteps\n\n### Details\nmore"
    );
}

#[test]
fn a_note_that_cannot_be_read_says_so() {
    let index = notes();
    let document = Document::new("![[guide]]");
    let mut embeds = NoteEmbeds::default();
    read_all(&mut embeds, &document, &index, None);
    assert_eq!(
        shown(&embeds, &document, &index),
        ["notice: Can't read this note: guide"]
    );
}

#[test]
fn a_changed_vault_reads_again_and_shows_the_old_text_meanwhile() {
    let index = notes();
    let document = Document::new("![[guide#Use]]");
    let from = path("plan.md");
    let mut embeds = NoteEmbeds::default();
    read_all(&mut embeds, &document, &index, Some(GUIDE));
    embeds.files_changed();
    let started = embeds.start_reading(&document, Some(&from), &index);
    assert_eq!(started.len(), 1);
    assert_eq!(shown(&embeds, &document, &index), ["## Use\nend"]);
    let changed = GUIDE.replace("end", "the end");
    embeds.read(&started[0].0, started[0].1, Some(changed));
    embeds.start_reading(&document, Some(&from), &index);
    assert_eq!(shown(&embeds, &document, &index), ["## Use\nthe end"]);
    // The same text read again keeps what shows.
    embeds.files_changed();
    read_all(
        &mut embeds,
        &document,
        &index,
        Some(&GUIDE.replace("end", "the end")),
    );
    assert_eq!(shown(&embeds, &document, &index), ["## Use\nthe end"]);
}

#[test]
fn another_document_starts_over_and_late_reads_are_ignored() {
    let index = notes();
    let document = Document::new("![[guide]]");
    let from = path("plan.md");
    let mut embeds = NoteEmbeds::default();
    let started = embeds.start_reading(&document, Some(&from), &index);
    let other = Document::new("![[guide]]");
    let restarted = embeds.start_reading(&other, Some(&from), &index);
    assert_eq!(restarted.len(), 1);
    assert_ne!(started[0].1, restarted[0].1);
    embeds.read(&started[0].0, started[0].1, Some("late".to_owned()));
    assert_eq!(shown(&embeds, &other, &index), ["pending"]);
    embeds.read(&restarted[0].0, restarted[0].1, Some("on time".to_owned()));
    embeds.start_reading(&other, Some(&from), &index);
    assert_eq!(shown(&embeds, &other, &index), ["on time"]);
    embeds.forget();
    assert_eq!(shown(&embeds, &other, &index), ["pending"]);
    // Without an open note nothing resolves.
    assert_eq!(embeds.start_reading(&other, None, &index).len(), 0);
}

#[test]
fn no_more_notes_are_read_at_once_than_the_limit() {
    let names: Vec<String> = (0..MAX_READING + 2).map(|n| format!("n{n}.md")).collect();
    let notes: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), "x")).collect();
    let index = index(&[&notes[..], &[("plan.md", "")]].concat());
    let embeds_written: Vec<String> = (0..MAX_READING + 2).map(|n| format!("![[n{n}]]")).collect();
    let text = embeds_written.join(
        "
",
    );
    let document = Document::new(&text);
    let from = path("plan.md");
    let mut embeds = NoteEmbeds::default();
    let first = embeds.start_reading(&document, Some(&from), &index);
    assert_eq!(first.len(), MAX_READING);
    embeds.read(&first[0].0, first[0].1, Some("x".to_owned()));
    assert_eq!(
        embeds.start_reading(&document, Some(&from), &index).len(),
        1
    );
}

#[test]
fn a_long_text_is_cut_and_says_so() {
    let lines: Vec<String> = (0..SHOWN_LINES + 5).map(|n| format!("line {n}")).collect();
    let long = lines.join(
        "
",
    );
    let cut_text = cut(&long);
    assert_eq!(cut_text.lines().count(), SHOWN_LINES + 1);
    assert!(cut_text.ends_with(&format!("line {}\n{CUT_MARK}", SHOWN_LINES - 1)));
    // One very long line is cut at a character, never inside one.
    let wide = "\u{915}".repeat(SHOWN_BYTES);
    let cut_text = cut(&wide);
    assert!(cut_text.len() <= SHOWN_BYTES + 1 + CUT_MARK.len());
    assert!(cut_text.ends_with(CUT_MARK));
    // A short text loses only the blank lines around it.
    assert_eq!(&*cut("\n\nshort\ntext\n\n"), "short\ntext");
    assert_eq!(&*cut(""), "");
}
