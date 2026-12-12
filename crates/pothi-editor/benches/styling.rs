// SPDX-License-Identifier: MIT OR Apache-2.0

//! Measures what styling costs on a large note: opening it, and the full
//! restyle that every keystroke pays while the whole note is re-parsed. Then
//! times hostile notes (deep nesting, long runs of markup), where a parser
//! with quadratic cases would stall.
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

    let nested_list: String = (0..5_000).fold(String::new(), |mut note, depth| {
        note.push_str(&"  ".repeat(depth % 200));
        note.push_str(
            "- item
",
        );
        note
    });
    for (name, note) in [
        ("20,000 [", "[".repeat(20_000)),
        ("20,000 *", "*".repeat(20_000)),
        ("10,000 [[", "[[".repeat(10_000)),
        ("5,000 nested quotes", "> ".repeat(5_000)),
        (
            "4,000 nested strong",
            "**a ".repeat(4_000) + &" a**".repeat(4_000),
        ),
        (
            "16,000 * around a",
            "*".repeat(16_000) + "a" + &"*".repeat(16_000),
        ),
        ("5,000 nested list items", nested_list),
    ] {
        let started = Instant::now();
        let _ = Document::new(&note);
        println!("open {name}: {:?}", started.elapsed());
    }
}
