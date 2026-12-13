// SPDX-License-Identifier: MIT OR Apache-2.0

//! Renders the editor headlessly to PNG files for visual review, with no
//! window: `cargo run -p pothi-editor --example snapshots`. The images go to
//! `target/snapshots/`, replacing the previous run's: the welcome note with
//! the caret on its title, its formatting paragraph, its links, its Hindi
//! line and its code block, so each kind of markup shows once rendered and
//! once as source.

use cosmic::Element;
use cosmic::iced::{Settings, Size};
use iced_test::simulator::Simulator;
use pothi_editor::{Action, Document, Position, live_preview};
use std::path::Path;

const WELCOME: &str = include_str!("../../../resources/welcome.md");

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
    for entry in std::fs::read_dir(&directory)? {
        println!("{}", entry?.path().canonicalize()?.display());
    }
    Ok(())
}
