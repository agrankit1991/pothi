// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `shortcuts.rs`. As its child module they reach its
//! private items.

use super::*;

fn chord(text: &str) -> Chord {
    text.parse().unwrap()
}

#[test]
fn every_command_reads_back_from_its_id_and_ids_are_unique() {
    for command in EditorCommand::ALL {
        assert_eq!(EditorCommand::from_id(command.id()), Some(command));
    }
    let mut ids: Vec<&str> = EditorCommand::ALL
        .iter()
        .map(|command| command.id())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), EditorCommand::ALL.len());
    assert_eq!(EditorCommand::from_id("note.save"), None);
}

#[test]
fn the_editor_takes_its_own_chords_and_leaves_the_rest_to_the_app() {
    let shortcuts = Shortcuts::new(&pothi_keymap::default_keymap());
    assert_eq!(
        shortcuts.get(&chord("Ctrl+Z")),
        Some(Shortcut::Editor(EditorCommand::Undo))
    );
    assert_eq!(shortcuts.get(&chord("Alt+Left")), Some(Shortcut::Elsewhere));
    assert_eq!(shortcuts.get(&chord("Ctrl+J")), None);
    assert_eq!(Shortcuts::default().get(&chord("Ctrl+Z")), None);
}

#[test]
fn the_default_preset_binds_every_editor_command_but_the_rarer_ones() {
    let keymap = pothi_keymap::default_keymap();
    let unbound: Vec<&str> = EditorCommand::ALL
        .into_iter()
        .map(EditorCommand::id)
        .filter(|id| keymap.chords(id).is_empty())
        .collect();
    assert_eq!(
        unbound,
        [
            "editor.line-start",
            "editor.line-end",
            "editor.select-to-line-start",
            "editor.select-to-line-end",
            "editor.table-insert-column-left",
            "editor.table-insert-column-right",
            "editor.table-delete-column",
            "editor.table-align-default",
            "editor.table-align-left",
            "editor.table-align-center",
            "editor.table-align-right",
            "editor.table-show-markdown",
            "editor.strikethrough",
        ]
    );
}

#[test]
fn every_table_change_is_an_editor_command() {
    for change in TableChange::ALL {
        assert_eq!(
            EditorCommand::from_id(change.id()),
            Some(EditorCommand::Table(change))
        );
    }
}

#[test]
fn a_command_is_carried_out_as_an_action_or_through_the_clipboard() {
    let mut document = Document::new("# Title\nbody\n\n- item");
    let step = |command: EditorCommand, document: &Document| command.step(document);
    assert_eq!(
        step(EditorCommand::Undo, &document),
        CommandStep::Perform(Action::Undo)
    );
    assert_eq!(
        step(EditorCommand::SelectWordRight, &document),
        CommandStep::Perform(Action::Move {
            motion: Motion::WordRight,
            select: true
        })
    );
    for (command, motion, select) in [
        (EditorCommand::LineStart, Motion::LineStart, false),
        (EditorCommand::LineEnd, Motion::LineEnd, false),
        (EditorCommand::SelectToLineStart, Motion::LineStart, true),
        (EditorCommand::SelectToLineEnd, Motion::LineEnd, true),
    ] {
        assert_eq!(
            step(command, &document),
            CommandStep::Perform(Action::Move { motion, select })
        );
    }
    assert_eq!(
        step(EditorCommand::DocumentEnd, &document),
        CommandStep::Perform(Action::Move {
            motion: Motion::DocumentEnd,
            select: false
        })
    );
    assert_eq!(
        step(EditorCommand::Cut, &document),
        CommandStep::Copy { cut: true }
    );
    assert_eq!(
        step(EditorCommand::Copy, &document),
        CommandStep::Copy { cut: false }
    );
    assert_eq!(step(EditorCommand::Paste, &document), CommandStep::Paste);
    let below = TableChange::Row(RowChange::InsertBelow);
    assert_eq!(
        step(EditorCommand::Table(below), &document),
        CommandStep::Perform(Action::ChangeTable(below))
    );
    assert_eq!(
        step(EditorCommand::ShowTableSource, &document),
        CommandStep::Perform(Action::ShowTableSource)
    );

    // A task and a fold are the ones where the caret is.
    assert_eq!(
        step(EditorCommand::ToggleFold, &document),
        CommandStep::Perform(Action::ToggleFold { line: 0 })
    );
    document.perform(Action::MoveTo {
        position: crate::Position::new(3, 2),
        select: false,
    });
    assert_eq!(
        step(EditorCommand::ToggleTask, &document),
        CommandStep::Perform(Action::ToggleTask { line: 3 })
    );
    // Above the first heading there is no section to fold.
    let plain = Document::new("no heading");
    assert_eq!(
        step(EditorCommand::ToggleFold, &plain),
        CommandStep::Nothing
    );
}

#[test]
fn every_command_has_a_step() {
    let document = Document::new("# Title\nbody");
    for command in EditorCommand::ALL {
        // No command panics on a document it has nothing to act on.
        let _ = command.step(&document);
    }
}

#[test]
fn every_formatting_is_an_editor_command_that_formats() {
    let document = Document::new("text");
    for formatting in crate::Formatting::ALL {
        let command = EditorCommand::Format(formatting);
        assert_eq!(EditorCommand::from_id(formatting.id()), Some(command));
        assert_eq!(
            command.step(&document),
            CommandStep::Perform(Action::Format(formatting))
        );
    }
}
