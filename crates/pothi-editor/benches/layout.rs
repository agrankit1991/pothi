// SPDX-License-Identifier: MIT OR Apache-2.0

//! Measures what the widget costs on a large note, headlessly: the first
//! layout, which shapes only the lines in view, and scrolling, which shapes
//! the lines that come into view.
//!
//! Run with `cargo bench -p pothi-editor`. It prints timings and asserts
//! nothing, because timings vary by machine. The headless renderer is the CPU
//! one (tiny-skia); shaping, which dominates layout, is the same code the
//! window uses.

use cosmic::Element;
use cosmic::iced::{Event, Point, Settings, Size, mouse};
use iced_test::simulator::Simulator;
use pothi_editor::{Action, Document, live_preview};
use std::time::{Duration, Instant};

fn main() {
    let paragraph = "Some **bold** and *italic* text with a [[Wiki link]] and `code`, long enough to wrap onto a second row at this width.";
    let text: Vec<String> = (0..5000)
        .map(|i| {
            if i % 20 == 0 {
                format!("## Heading {i}")
            } else {
                paragraph.to_owned()
            }
        })
        .collect();
    let document = Document::new(&text.join("\n"));

    // The first simulator also starts the renderer and loads system fonts,
    // which a running app pays once at startup.
    let empty = Document::new("");
    let started = Instant::now();
    let warm_up: Element<'_, Action> = live_preview(&empty).into();
    drop(Simulator::with_size(
        Settings::default(),
        Size::new(900.0, 760.0),
        warm_up,
    ));
    println!("renderer and font start-up: {:?}", started.elapsed());

    let started = Instant::now();
    let element: Element<'_, Action> = live_preview(&document).on_action(|action| action).into();
    let mut ui = Simulator::with_size(Settings::default(), Size::new(900.0, 760.0), element);
    println!("first layout of a 5000-line note: {:?}", started.elapsed());

    // Opening another large note, with fonts and glyph caches warm.
    let started = Instant::now();
    let again: Element<'_, Action> = live_preview(&document).into();
    drop(Simulator::with_size(
        Settings::default(),
        Size::new(900.0, 760.0),
        again,
    ));
    println!("layout of a 5000-line note, warm: {:?}", started.elapsed());

    ui.point_at(Point::new(100.0, 100.0));
    let steps = 200;
    let mut slowest = Duration::ZERO;
    let started = Instant::now();
    for _ in 0..steps {
        let step = Instant::now();
        ui.simulate([Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Lines { x: 0.0, y: -1.0 },
        })]);
        slowest = slowest.max(step.elapsed());
    }
    println!(
        "wheel scroll, {steps} steps of 3 rows: {:?} per step on average, slowest {slowest:?}",
        started.elapsed() / steps
    );

    // Tables (D71): a grid measures its first rows once, then lays out
    // the rows in view.
    for (name, columns, rows) in [
        ("a table of 5 columns and 20 rows", 5, 20),
        ("a table of 8 columns and 5000 rows", 8, 5000),
        ("a table of 64 columns and 5000 rows", 64, 5000),
    ] {
        let header = "| column ".repeat(columns) + "|\n" + &"|---".repeat(columns) + "|\n";
        let row = "| some **text** ".repeat(columns) + "|\n";
        let document = Document::new(&format!("intro\n\n{header}{}", row.repeat(rows)));
        let started = Instant::now();
        let element: Element<'_, Action> = live_preview(&document).into();
        drop(Simulator::with_size(
            Settings::default(),
            Size::new(900.0, 760.0),
            element,
        ));
        println!("first layout of {name}: {:?}", started.elapsed());
    }
}
