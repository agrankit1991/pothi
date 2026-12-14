// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `menu_entry.rs`.

use super::*;

#[test]
fn a_choice_that_does_not_apply_shows_greyed_out() {
    assert_eq!(
        MenuEntry::command("Save".to_owned(), 1, true),
        MenuEntry::Command {
            label: "Save".to_owned(),
            command: 1,
            state: EntryState::Enabled
        }
    );
    assert_eq!(
        MenuEntry::command("Save".to_owned(), 1, false),
        MenuEntry::Command {
            label: "Save".to_owned(),
            command: 1,
            state: EntryState::Disabled
        }
    );
}

#[test]
fn a_setting_is_ticked_when_in_force_and_a_group_holds_its_entries() {
    let left = MenuEntry::setting("Left".to_owned(), 'l', true);
    assert_eq!(
        left,
        MenuEntry::Command {
            label: "Left".to_owned(),
            command: 'l',
            state: EntryState::Ticked(true)
        }
    );
    let group = MenuEntry::group("Align".to_owned(), vec![left.clone(), MenuEntry::Divider]);
    assert_eq!(
        group,
        MenuEntry::Group {
            label: "Align".to_owned(),
            entries: vec![left, MenuEntry::Divider]
        }
    );
}

#[test]
fn a_menu_joins_a_wider_one_with_its_commands_wrapped() {
    let narrow = MenuEntry::group(
        "Row".to_owned(),
        vec![
            MenuEntry::command("Up".to_owned(), 1_u8, false),
            MenuEntry::Divider,
        ],
    );
    assert_eq!(
        narrow.map(u32::from),
        MenuEntry::group(
            "Row".to_owned(),
            vec![
                MenuEntry::command("Up".to_owned(), 1_u32, false),
                MenuEntry::Divider,
            ],
        )
    );
}
