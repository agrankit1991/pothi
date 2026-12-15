// SPDX-License-Identifier: MIT OR Apache-2.0
//! Unit tests for `command_names.rs`.

use super::*;
use std::collections::HashSet;

fn every_command() -> Vec<Command> {
    AppCommand::ALL
        .into_iter()
        .map(Command::App)
        .chain(EditorCommand::ALL.into_iter().map(Command::Editor))
        .collect()
}

#[test]
fn the_named_commands_are_all_of_them_in_order() {
    let named = named();
    let commands: Vec<Command> = named.iter().map(|(command, _)| *command).collect();
    assert_eq!(commands, every_command());
    assert!(
        named
            .iter()
            .all(|(command, shown)| *shown == name(*command))
    );
}

#[test]
fn every_command_has_a_name_of_its_own() {
    let commands = every_command();
    let names: HashSet<String> = commands.iter().map(|command| name(*command)).collect();
    assert_eq!(names.len(), commands.len());
    assert!(names.iter().all(|name| !name.trim().is_empty()));
}

#[test]
fn a_name_stands_without_its_menu() {
    assert_eq!(name(Command::App(AppCommand::SaveNote)), "Save");
    assert_eq!(
        name(Command::Editor(EditorCommand::Table(TableChange::Column(
            ColumnChange::Align(CellAlignment::Left)
        )))),
        "Align column left"
    );
    assert_eq!(
        name(Command::Editor(EditorCommand::WordLeft)),
        "Move a word left"
    );
}
