// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;

fn item(id: &str) -> wire::Item {
    wire::Item {
        id: id.to_owned(),
        text: format!("row {id}"),
        caption: None,
        checked: None,
    }
}

#[test]
fn shown_text_is_cut_between_characters() {
    assert_eq!(shown("plain"), "plain");
    let wide = "\u{e9}".repeat(300);
    assert_eq!(shown(&wide), "\u{e9}".repeat(TEXT_BYTES / 2));
    let shifted = format!("a{wide}");
    assert_eq!(shown(&shifted).len(), TEXT_BYTES - 1);
}

#[test]
fn shown_text_is_one_line() {
    assert_eq!(shown("one\ntwo\r\n\tthree\u{0}"), "one two   three ");
}

#[test]
fn commands_without_an_id_pothi_can_hand_back_are_left_out() {
    let command = |id: &str| wire::Command {
        id: id.to_owned(),
        name: "Do\nit".to_owned(),
    };
    let longest = "i".repeat(ID_BYTES);
    let given = vec![
        command(""),
        command("first"),
        command(&"i".repeat(ID_BYTES + 1)),
        command(&longest),
    ];
    let kept = commands(given);
    let ids: Vec<&str> = kept.iter().map(|command| command.id.as_str()).collect();
    assert_eq!(ids, ["first", longest.as_str()]);
    assert_eq!(kept[0].name, "Do it");
}

#[test]
fn commands_past_the_bound_are_left_out() {
    let given = (0..COMMANDS_SHOWN + 10)
        .map(|number| wire::Command {
            id: number.to_string(),
            name: String::new(),
        })
        .collect();
    assert_eq!(commands(given).len(), COMMANDS_SHOWN);
}

#[test]
fn a_panel_keeps_its_rows_within_bounds_and_counts_the_rest() {
    let kept = wire::Item {
        caption: Some("in\nwork".to_owned()),
        checked: Some(true),
        ..item("kept")
    };
    let mut rows = vec![wire::Row::Item(item("")), wire::Row::Item(kept)];
    rows.extend((0..ROWS_SHOWN).map(|number| wire::Row::Item(item(&number.to_string()))));
    let panel = panel(wire::Panel {
        title: "Tasks\n".to_owned(),
        rows,
    });
    assert_eq!(panel.title, "Tasks ");
    assert_eq!(panel.rows.len(), ROWS_SHOWN);
    assert_eq!(panel.rows_left_out, 2);
    assert_eq!(
        panel.rows[0],
        Row::Item(Item {
            id: "kept".to_owned(),
            text: "row kept".to_owned(),
            caption: Some("in work".to_owned()),
            checked: Some(true),
        })
    );
}

#[test]
fn headings_and_lines_of_text_need_no_id_and_are_one_line_each() {
    let heading = wire::Heading {
        text: "plan\n".to_owned(),
        caption: Some("work\tdone".to_owned()),
    };
    let rows = vec![
        wire::Row::Heading(heading),
        wire::Row::Text("nothing\nto show".to_owned()),
    ];
    let panel = panel(wire::Panel {
        title: String::new(),
        rows,
    });
    assert_eq!(panel.rows_left_out, 0);
    assert_eq!(
        panel.rows,
        [
            Row::Heading(Heading {
                text: "plan ".to_owned(),
                caption: Some("work done".to_owned()),
            }),
            Row::Text("nothing to show".to_owned()),
        ]
    );
}

#[test]
fn a_place_is_a_note_inside_the_vault_or_nothing() {
    let place_in = |note: &str| {
        place(&wire::Place {
            note: note.to_owned(),
            line: 7,
        })
    };
    let found = place_in("work/plan.md").expect("a place");
    assert_eq!((found.note.as_str(), found.line), ("work/plan.md", 7));
    assert_eq!(place_in("../plan.md"), None);
    assert_eq!(place_in("/etc/passwd"), None);
    assert_eq!(place_in("work/shot.png"), None);
    assert_eq!(place_in(""), None);
}
