// SPDX-License-Identifier: MIT OR Apache-2.0

//! Renders the editor headlessly to PNG files for visual review, with no
//! window: `cargo run -p pothi-editor --example snapshots`. The images go to
//! `target/snapshots/`, replacing the previous run's: the welcome note with
//! the caret on its title, its formatting paragraph, its links, its Hindi
//! line and its code block, so each kind of markup shows once rendered and
//! once as source; a note of tables; and a note that opens with
//! frontmatter.

use cosmic::Element;
use cosmic::iced::{Settings, Size};
use iced_test::simulator::Simulator;
use pothi_editor::{Action, Document, Position, live_preview};
use std::path::Path;

const WELCOME: &str = include_str!("../../../resources/welcome.md");

/// A note of tables (D71): alignments, markup in cells, a cell that wraps,
/// a short row, another script, and a table too wide for the window.
const TABLES: &str = "\
# Tables

| Feature | State | Notes |
|:--|:-:|--:|
| **Grid** | done | drawn away from the caret |
| Editing in cells | *next* | the caret will sit inside a cell, and pipes never show while it does; this cell is long enough to wrap onto more rows |
| `code` and [[Links\\|a link]] | ~~old~~ | 12 |
| short row |

Text between the tables.

| नाम | शहर |
|---|---|
| आशा | पुणे |

| a | b | c | d | e | f | g | h | i | j | k | l | m | n | o | p | q | r | s | t | u | v | w | x | y | z |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| one | two | three | four | five | six | seven | eight | nine | ten | eleven | twelve | thirteen | fourteen | fifteen | sixteen | seventeen | eighteen | nineteen | twenty | twenty-one | twenty-two | twenty-three | twenty-four | twenty-five | twenty-six |
";

/// A note that opens with frontmatter (D83).
const FRONTMATTER: &str = "\
---
tags: [work, idea/new]
aliases:
  - The plan
created: 2026-12-16
---
# Plan

The note itself, with a #tag of its own.
";

/// A note with quotes and callouts (D90).
const QUOTES: &str = "\
# Quotes

> A plain quote, long enough to wrap onto a second row of the window when it is not very wide at all.
> Its second line.
>
> > A quote inside it.

> [!note] Worth knowing
> The body of a callout, with **bold** text and a [[link]].

> [!warning]
> Careful here.

> [!danger] Do not
> - a list item in a callout

> [!success]- Done
> It worked.

Text after the quotes.
";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/snapshots");
    if directory.exists() {
        std::fs::remove_dir_all(&directory)?;
    }
    for (name, line) in [
        ("caret-on-title", 0),
        ("caret-on-formatting", 6),
        ("caret-on-links", 10),
        ("caret-on-hindi", 14),
        ("caret-on-code", 22),
        ("caret-on-lists", 30),
    ] {
        let mut document = Document::new(WELCOME);
        document.perform(Action::MoveTo {
            position: Position::new(line, 0),
            select: false,
        });
        let element: Element<'_, Action> = live_preview(&document).into();
        let mut ui = Simulator::with_size(Settings::default(), Size::new(900.0, 1000.0), element);
        // Dark only: the widget takes its colours from libcosmic's active
        // theme, which only the app runtime can change.
        ui.snapshot(&cosmic::Theme::dark())?
            .matches_image(directory.join(name))?;
    }
    // A table away from the caret, with the caret in a cell that holds
    // markup, and with a selection that crosses cells (D71).
    for (name, caret, selected_to) in [
        ("table-as-a-grid", (0, 0), None),
        ("table-with-the-caret-in-a-cell", (4, 6), None),
        ("table-with-a-selection-in-a-cell", (5, 2), Some((5, 9))),
        ("table-with-a-selection-across-cells", (4, 6), Some((5, 9))),
    ] {
        let mut document = Document::new(TABLES);
        document.perform(Action::MoveTo {
            position: Position::new(caret.0, caret.1),
            select: false,
        });
        if let Some((line, byte)) = selected_to {
            document.perform(Action::MoveTo {
                position: Position::new(line, byte),
                select: true,
            });
        }
        let element: Element<'_, Action> = live_preview(&document).into();
        let mut ui = Simulator::with_size(Settings::default(), Size::new(900.0, 700.0), element);
        ui.snapshot(&cosmic::Theme::dark())?
            .matches_image(directory.join(name))?;
    }
    // Frontmatter away from the caret and with the caret in it (D83).
    for (name, line) in [("frontmatter", 6), ("frontmatter-with-the-caret", 1)] {
        let mut document = Document::new(FRONTMATTER);
        document.perform(Action::MoveTo {
            position: Position::new(line, 0),
            select: false,
        });
        let element: Element<'_, Action> = live_preview(&document).into();
        let mut ui = Simulator::with_size(Settings::default(), Size::new(900.0, 400.0), element);
        ui.snapshot(&cosmic::Theme::dark())?
            .matches_image(directory.join(name))?;
    }
    // Quotes and callouts away from the caret and with the caret in one
    // (D90).
    for (name, line) in [("quotes", 20), ("quotes-with-the-caret", 8)] {
        let mut document = Document::new(QUOTES);
        document.perform(Action::MoveTo {
            position: Position::new(line, 0),
            select: false,
        });
        let element: Element<'_, Action> = live_preview(&document).into();
        let mut ui = Simulator::with_size(Settings::default(), Size::new(900.0, 640.0), element);
        ui.snapshot(&cosmic::Theme::dark())?
            .matches_image(directory.join(name))?;
    }
    // A note embedded whole and by one of its sections (D95).
    {
        let document = Document::new(
            "# Plan\n\nThe guide, in full:\n\n![[guide]]\n\nAnd only its setup:\n\n![[guide#Setup]]\n\nText after.\n",
        );
        let whole: std::sync::Arc<str> = std::sync::Arc::from(
            "# Guide\nAn *introduction* with a [[link]].\n\n## Setup\n- install it\n- [ ] try it\n\n> [!tip] Read on\n> There is more.",
        );
        let section: std::sync::Arc<str> =
            std::sync::Arc::from("## Setup\n- install it\n- [ ] try it");
        let element: Element<'_, Action> = live_preview(&document)
            .embeds(|embed| {
                pothi_editor::EmbedView::Note(if embed.heading.is_some() {
                    section.clone()
                } else {
                    whole.clone()
                })
            })
            .into();
        let mut ui = Simulator::with_size(Settings::default(), Size::new(900.0, 640.0), element);
        ui.snapshot(&cosmic::Theme::dark())?
            .matches_image(directory.join("note-embeds"))?;
    }
    for entry in std::fs::read_dir(&directory)? {
        println!("{}", entry?.path().canonicalize()?.display());
    }
    Ok(())
}
