// SPDX-License-Identifier: MIT OR Apache-2.0
//! Unit tests for `settings_screen.rs`.

use super::*;
use crate::app_command::is_known;
use pothi_keymap::{KeymapSettings, default_keymap};

const SAVE: Command = Command::App(AppCommand::SaveNote);
const NEW_NOTE: Command = Command::App(AppCommand::NewNote);
const ABOUT: Command = Command::App(AppCommand::ShowAbout);

fn chord(text: &str) -> Chord {
    text.parse().unwrap()
}

fn recording(command: Command) -> SettingsScreen {
    let mut screen = SettingsScreen::default();
    assert_eq!(screen.follow(SettingsEvent::Record(command), 15), None);
    assert_eq!(screen.recording(), Some(command));
    screen
}

#[test]
fn a_text_size_is_a_change_kept_within_the_bounds() {
    let mut screen = SettingsScreen::default();
    assert_eq!(
        screen.follow(SettingsEvent::TextSize(18), 15),
        Some(ConfigChange::TextSize(18))
    );
    assert_eq!(
        screen.follow(SettingsEvent::TextSize(4), 15),
        Some(ConfigChange::TextSize(10))
    );
    assert_eq!(
        screen.follow(SettingsEvent::TextSize(90), 15),
        Some(ConfigChange::TextSize(32))
    );
}

#[test]
fn the_lock_offers_the_usual_minutes_and_the_one_in_use() {
    assert_eq!(lock_choices(15), [1, 5, 10, 15, 30, 60, 120]);
    assert_eq!(lock_choices(7), [1, 5, 7, 10, 15, 30, 60, 120]);
    assert_eq!(lock_choices(1440), [1, 5, 10, 15, 30, 60, 120, 1440]);
    let mut screen = SettingsScreen::default();
    assert_eq!(
        screen.follow(SettingsEvent::LockAfter(3), 7),
        Some(ConfigChange::LockAfterMinutes(10))
    );
    assert_eq!(screen.follow(SettingsEvent::LockAfter(99), 7), None);
}

#[test]
fn a_free_shortcut_pressed_while_recording_becomes_the_commands_only_one() {
    let keymap = default_keymap();
    let mut screen = recording(SAVE);
    assert_eq!(
        screen.pressed(chord("Ctrl+Alt+S"), &keymap),
        Some(ConfigChange::Shortcuts {
            command: "note.save".to_owned(),
            chords: vec!["Ctrl+Alt+S".to_owned()],
        })
    );
    assert_eq!(screen.recording(), None);
    assert_eq!(screen.notice(), None);
}

#[test]
fn a_key_that_is_no_shortcut_is_told_and_the_wait_goes_on() {
    let keymap = default_keymap();
    let mut screen = recording(SAVE);
    assert_eq!(screen.pressed(chord("A"), &keymap), None);
    assert_eq!(screen.recording(), Some(SAVE));
    assert_eq!(
        screen.notice(),
        Some(&SettingsNotice::NotAShortcut(chord("A")))
    );
    assert!(
        screen
            .notice()
            .unwrap()
            .text()
            .starts_with("\u{2068}A\u{2069} can't be")
    );
    // The next press starts afresh.
    assert!(screen.pressed(chord("Ctrl+Alt+S"), &keymap).is_some());
    assert_eq!(screen.notice(), None);
}

#[test]
fn a_shortcut_another_command_runs_is_refused_by_that_commands_name() {
    let keymap = default_keymap();
    let mut screen = recording(NEW_NOTE);
    assert_eq!(screen.pressed(chord("Ctrl+S"), &keymap), None);
    assert_eq!(screen.recording(), Some(NEW_NOTE));
    let notice = screen.notice().unwrap();
    assert_eq!(
        notice,
        &SettingsNotice::Taken {
            chord: chord("Ctrl+S"),
            by: SAVE
        }
    );
    assert!(notice.text().contains("Save"), "{}", notice.text());
}

#[test]
fn the_commands_own_shortcut_and_escape_end_the_wait_without_a_change() {
    let keymap = default_keymap();
    let mut screen = recording(SAVE);
    assert_eq!(screen.pressed(chord("Ctrl+S"), &keymap), None);
    assert_eq!(screen.recording(), None);
    let mut screen = recording(SAVE);
    assert_eq!(screen.pressed(chord("Escape"), &keymap), None);
    assert_eq!(screen.recording(), None);
    assert_eq!(screen.notice(), None);
    // With no command waiting, a press is not the screen's.
    assert_eq!(screen.pressed(chord("Ctrl+Alt+S"), &keymap), None);
    let mut screen = recording(SAVE);
    assert_eq!(screen.follow(SettingsEvent::StopRecording, 15), None);
    assert_eq!(screen.recording(), None);
}

#[test]
fn removing_and_resetting_are_changes_that_end_a_wait() {
    let mut screen = recording(SAVE);
    assert_eq!(
        screen.follow(SettingsEvent::Unbind(SAVE), 15),
        Some(ConfigChange::Shortcuts {
            command: "note.save".to_owned(),
            chords: Vec::new(),
        })
    );
    assert_eq!(screen.recording(), None);
    let mut screen = recording(SAVE);
    assert_eq!(
        screen.follow(SettingsEvent::UsePreset(SAVE), 15),
        Some(ConfigChange::PresetShortcuts {
            command: "note.save".to_owned(),
        })
    );
    assert_eq!(screen.recording(), None);
}

#[test]
fn how_a_change_went_is_told_until_the_next_thing_asked() {
    let mut screen = SettingsScreen::default();
    screen.changed(Ok(Vec::new()));
    assert_eq!(screen.notice(), None);
    screen.changed(Ok(vec!["first".to_owned(), "second".to_owned()]));
    assert_eq!(
        screen.notice(),
        Some(&SettingsNotice::SetAside("first".to_owned()))
    );
    assert!(screen.notice().unwrap().text().contains("first"));
    screen.changed(Err(SettingsNotice::NotSaved("config.toml: bad".to_owned())));
    assert!(screen.notice().unwrap().text().contains("config.toml: bad"));
    screen.changed(Err(SettingsNotice::NoFile));
    assert!(
        screen
            .notice()
            .unwrap()
            .text()
            .contains("no settings folder")
    );
    assert_eq!(screen.follow(SettingsEvent::DismissNotice, 15), None);
    assert_eq!(screen.notice(), None);
    screen.changed(Err(SettingsNotice::NoFile));
    assert!(screen.follow(SettingsEvent::TextSize(16), 15).is_some());
    assert_eq!(screen.notice(), None);
}

#[test]
fn every_command_is_listed_once_with_its_shortcuts() {
    let groups = shortcut_groups(&default_keymap(), &Config::default());
    assert_eq!(groups.len(), 3);
    let rows: Vec<&ShortcutRow> = groups.iter().flat_map(|group| &group.rows).collect();
    assert_eq!(rows.len(), AppCommand::ALL.len() + EditorCommand::ALL.len());
    assert!(rows.iter().all(|row| is_known(row.command.id())));
    assert!(rows.iter().all(|row| !row.is_users));
    let save = rows.iter().find(|row| row.command == SAVE).unwrap();
    assert_eq!(
        (save.name.as_str(), &save.chords),
        ("Save", &vec!["Ctrl+S".to_owned()])
    );
    let about = rows.iter().find(|row| row.command == ABOUT).unwrap();
    assert_eq!(about.chords, Vec::<String>::new());
    // The tables' commands are a group of their own.
    assert_eq!(groups[2].rows.len(), 15);
    assert!(groups[2].rows.iter().all(|row| matches!(
        row.command,
        Command::Editor(EditorCommand::Table(_) | EditorCommand::ShowTableSource)
    )));
}

#[test]
fn a_command_the_config_names_is_the_users() {
    let config = Config {
        keymap: KeymapSettings {
            commands: [("note.save".to_owned(), vec!["Ctrl+Alt+S".to_owned()])].into(),
            ..KeymapSettings::default()
        },
        ..Config::default()
    };
    let (keymap, problems) = pothi_keymap::keymap(&config.keymap, is_known);
    assert_eq!(problems, []);
    let groups = shortcut_groups(&keymap, &config);
    let save = groups[0]
        .rows
        .iter()
        .find(|row| row.command == SAVE)
        .unwrap();
    assert!(save.is_users);
    assert_eq!(save.chords, ["Ctrl+Alt+S"]);
    assert_eq!(groups[0].rows.iter().filter(|row| row.is_users).count(), 1);
}
