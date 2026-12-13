// SPDX-License-Identifier: MIT OR Apache-2.0

//! Measures what styling costs on a large note: opening it, and the full
//! restyle that every keystroke pays while the whole note is re-parsed. Then
//! times hostile notes (deep nesting, long runs of markup), where a parser
//! with quadratic cases would stall, and code blocks at the highlighting
//! budget (D50): opening one, typing in it, and opening a fence above it.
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
        (
            "5,000 items on one line over 5,000 lines",
            "- ".repeat(5_000) + "deep\n" + &"lazy\n".repeat(5_000),
        ),
        (
            "5,000 empty nested items",
            "- [ ] a\n".to_owned() + &"    - \n".repeat(5_000),
        ),
        ("5,000 embeds on one line", "![[a.png|1]]".repeat(5_000)),
        (
            "5,000 images nested in alt text",
            "![".repeat(5_000) + &"](a.png)".repeat(5_000),
        ),
        (
            "5,000 images inside 5,000 nested strong",
            "**a ".repeat(5_000) + &"![x](a.png)".repeat(5_000),
        ),
    ] {
        let started = Instant::now();
        let _ = Document::new(&note);
        println!("open {name}: {:?}", started.elapsed());
    }

    let rust_line = "    let value = compute(\"text\", 0x1F) * other; // note";
    let code: Vec<&str> = vec![rust_line; 10_000];
    let note = format!("```rust\n{}\n```", code.join("\n"));
    let started = Instant::now();
    let _ = Document::new(&note);
    println!(
        "open a 10,000-line Rust block, first use of Rust (budget: about 1,150 lines): {:?}",
        started.elapsed()
    );
    let started = Instant::now();
    let mut document = Document::new(&note);
    println!("open it again: {:?}", started.elapsed());
    document.perform(Action::MoveTo {
        position: pothi_editor::Position::new(500, 4),
        select: false,
    });
    let started = Instant::now();
    document.perform(Action::Insert("x".into()));
    println!("one keystroke in that block: {:?}", started.elapsed());
    document.perform(Action::MoveTo {
        position: pothi_editor::Position::new(1, 0),
        select: false,
    });
    let started = Instant::now();
    document.perform(Action::Insert("/*".into()));
    println!(
        "open a comment on its first line (re-reads the budget): {:?}",
        started.elapsed()
    );
    let started = Instant::now();
    document.perform(Action::Undo);
    println!(
        "undo that comment (re-reads the budget as code): {:?}",
        started.elapsed()
    );
    let long_line = format!("```rust\n{}\n```", "a".repeat(1_000_000));
    let started = Instant::now();
    let _ = Document::new(&long_line);
    println!("open a block with one 1 MB line: {:?}", started.elapsed());
}
