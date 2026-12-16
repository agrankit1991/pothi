// SPDX-License-Identifier: MIT OR Apache-2.0

//! The plugin Pothi's plugin host is tested with. Its panel lists the
//! vault's open tasks, a press on a row answers with the task's place, and
//! with the `edits` feature a row's checkbox ticks its task. Its `run`
//! takes more than its listed commands, so a test can make it misbehave
//! the ways a real plugin might: `spin`, `grow`, `trap`, `flood`.
//!
//! `just plugin-fixtures` builds it into `../tests/fixtures`.

wit_bindgen::generate!({ world: "plugin", path: "../wit" });

use std::sync::Mutex;

use pothi::plugin::notes;
use pothi::plugin::types::{Heading, Item, Row};

/// What the plugin keeps between calls.
struct Kept {
    /// What the last command or tick left to show in the panel's title.
    title: String,
    /// How many commands were run.
    runs: u32,
    /// Whether the panel is gone.
    is_hidden: bool,
    /// Whether the panel holds more than Pothi takes.
    is_flooded: bool,
}

static KEPT: Mutex<Kept> = Mutex::new(Kept {
    title: String::new(),
    runs: 0,
    is_hidden: false,
    is_flooded: false,
});

/// A row's id: its task's note, line and text, a line each.
fn row_id(task: &notes::Task) -> String {
    format!("{}\n{}\n{}", task.note, task.line, task.text)
}

/// The note, line and text a row's id names.
fn task_of(row: &str) -> Option<(&str, u32, &str)> {
    let mut parts = row.splitn(3, '\n');
    let note = parts.next()?;
    let line = parts.next()?.parse().ok()?;
    Some((note, line, parts.next()?))
}

/// Rows no panel should hold: ids Pothi cannot hand back, text that is
/// too long and not one line, and far too many of them.
fn flood() -> Vec<Row> {
    let plain = |id: String, text: String| {
        Row::Item(Item {
            id,
            text,
            caption: None,
            checked: None,
        })
    };
    let mut rows = vec![
        plain("x".repeat(5000), "an id too long".to_owned()),
        plain(String::new(), "no id".to_owned()),
        Row::Item(Item {
            id: "long".to_owned(),
            text: "\u{e9}".repeat(1000),
            caption: Some("one\ntwo\tthree".to_owned()),
            checked: Some(true),
        }),
        Row::Heading(Heading {
            text: "a heading".to_owned(),
            caption: Some("over\nrows".to_owned()),
        }),
        Row::Heading(Heading {
            text: "a bare heading".to_owned(),
            caption: None,
        }),
        Row::Text("a line\nof text".to_owned()),
    ];
    rows.extend((0..2000).map(|number| plain(number.to_string(), format!("row {number}"))));
    rows
}

struct Fixture;

impl Guest for Fixture {
    fn commands() -> Vec<Command> {
        let command = |id: &str, name: &str| Command {
            id: id.to_owned(),
            name: name.to_owned(),
        };
        vec![
            command("count", "Fixture: count a run"),
            command("hide", "Fixture: hide the panel"),
            command("", "Fixture: a command without an id"),
        ]
    }

    fn run(command: String) -> Option<Place> {
        let (verb, rest) = command.split_once(' ').unwrap_or((&command, ""));
        let mut kept = KEPT.lock().expect("one thread");
        kept.runs += 1;
        match verb {
            "spin" => loop {
                std::hint::spin_loop();
            },
            "grow" => {
                let mut held = Vec::new();
                loop {
                    held.push(vec![1_u8; 1 << 20]);
                }
            }
            "trap" => panic!("asked to trap"),
            "hide" => kept.is_hidden = true,
            "flood" => kept.is_flooded = true,
            "read" => {
                kept.title = match notes::note_text(rest) {
                    Ok(text) => text,
                    Err(error) => format!("error: {error}"),
                };
            }
            "go" => {
                return Some(Place {
                    note: rest.to_owned(),
                    line: 3,
                });
            }
            _ => {}
        }
        None
    }

    fn panel() -> Option<Panel> {
        let kept = KEPT.lock().expect("one thread");
        if kept.is_hidden {
            return None;
        }
        let mut rows: Vec<Row> = notes::open_tasks()
            .into_iter()
            .map(|task| {
                Row::Item(Item {
                    id: row_id(&task),
                    text: task.text,
                    caption: Some(task.note),
                    checked: Some(false),
                })
            })
            .collect();
        if kept.is_flooded {
            rows.extend(flood());
        }
        Some(Panel {
            title: format!("{} ({})", kept.title, kept.runs),
            rows,
        })
    }

    fn pressed(row: String) -> Option<Place> {
        let (note, line, _) = task_of(&row)?;
        Some(Place {
            note: note.to_owned(),
            line,
        })
    }

    fn toggled(row: String) {
        #[cfg(feature = "edits")]
        if let Some((note, line, text)) = task_of(&row) {
            let ticked = pothi::plugin::note_edits::replace_on_line(
                note,
                line,
                &format!("[ ] {text}"),
                &format!("[x] {text}"),
            );
            KEPT.lock().expect("one thread").title = match ticked {
                Ok(()) => "ticked".to_owned(),
                Err(error) => format!("error: {error}"),
            };
        }
        #[cfg(not(feature = "edits"))]
        drop(row);
    }
}

export!(Fixture);
