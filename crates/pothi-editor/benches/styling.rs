// SPDX-License-Identifier: MIT OR Apache-2.0

//! Measures what styling costs on a large note: opening it, and the full
//! restyle that every keystroke pays while the whole note is re-parsed.
//!
//! Run with `cargo bench -p pothi-editor`. It prints timings and asserts
//! nothing, because timings vary by machine.

use pothi_editor::{Action, Document};
use std::time::Instant;

fn main() {
    let paragraph = "Some **bold** and *italic* text with a [[Wiki link]] and `code`.";
    let text: Vec<String> = (0..5000)
        .map(|i| {
            if i % 20 == 0 {
                format!("## Heading {i}")
            } else {
                paragraph.to_owned()
            }
        })
        .collect();

    let started = Instant::now();
    let mut document = Document::new(&text.join("\n"));
    println!("open a 5000-line note: {:?}", started.elapsed());

    let started = Instant::now();
    document.perform(Action::Insert("x".into()));
    println!("one keystroke (full restyle): {:?}", started.elapsed());
}
