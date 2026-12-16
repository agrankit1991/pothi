// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `suggestions.rs`. As its child module they reach its
//! private items.

use super::*;
use keyboard::key::Named;

fn items(labels: &[&str]) -> Vec<Suggestion> {
    labels
        .iter()
        .map(|label| Suggestion {
            label: (*label).to_owned(),
            detail: None,
        })
        .collect()
}

fn press(state: &mut ListState, named: Named) -> Reaction {
    state.press(
        &keyboard::Key::Named(named),
        keyboard::Modifiers::empty(),
        3,
    )
}

#[test]
fn down_and_up_move_round_the_list() {
    let mut state = ListState::default();
    assert_eq!(press(&mut state, Named::ArrowUp), Reaction::Moved);
    assert_eq!(state.selected(3), 2);
    assert_eq!(press(&mut state, Named::ArrowDown), Reaction::Moved);
    assert_eq!(state.selected(3), 0);
    press(&mut state, Named::ArrowDown);
    assert_eq!(state.selected(3), 1);
}

#[test]
fn enter_and_tab_pick_and_escape_dismisses() {
    let mut state = ListState::default();
    press(&mut state, Named::ArrowDown);
    assert_eq!(
        press(&mut state, Named::Enter),
        Reaction::Report(SuggestionEvent::Picked(1))
    );
    assert_eq!(
        press(&mut state, Named::Tab),
        Reaction::Report(SuggestionEvent::Picked(1))
    );
    assert_eq!(
        press(&mut state, Named::Escape),
        Reaction::Report(SuggestionEvent::Dismissed)
    );
}

#[test]
fn other_keys_and_shortcuts_are_the_editors() {
    let mut state = ListState::default();
    assert_eq!(press(&mut state, Named::ArrowLeft), Reaction::Ignored);
    assert_eq!(
        state.press(
            &keyboard::Key::Character("a".into()),
            keyboard::Modifiers::empty(),
            3
        ),
        Reaction::Ignored
    );
    assert_eq!(
        state.press(
            &keyboard::Key::Named(Named::Enter),
            // Ctrl, or Cmd on macOS.
            keyboard::Modifiers::COMMAND,
            3
        ),
        Reaction::Ignored
    );
    assert_eq!(
        state.press(
            &keyboard::Key::Named(Named::Enter),
            keyboard::Modifiers::empty(),
            0
        ),
        Reaction::Ignored
    );
}

#[test]
fn other_items_start_the_selection_over_and_the_same_keep_it() {
    let mut state = ListState::default();
    state.sync(&items(&["a", "b", "c"]));
    press(&mut state, Named::ArrowDown);
    state.sync(&items(&["a", "b", "c"]));
    assert_eq!(state.selected(3), 1);
    state.sync(&items(&["a", "b"]));
    assert_eq!(state.selected(2), 0);
    // A shorter list never selects past its end.
    state.selected = 5;
    assert_eq!(state.selected(2), 1);
}

#[test]
fn the_list_goes_below_the_caret_or_above_it_inside_the_window() {
    let window = Size::new(800.0, 600.0);
    let size = Size::new(300.0, 100.0);
    let caret = Rectangle::new(Point::new(100.0, 50.0), Size::new(1.5, 24.0));
    assert_eq!(placement(caret, size, window), Point::new(100.0, 78.0));
    let low = Rectangle::new(Point::new(100.0, 550.0), Size::new(1.5, 24.0));
    assert_eq!(placement(low, size, window), Point::new(100.0, 446.0));
    let right = Rectangle::new(Point::new(700.0, 50.0), Size::new(1.5, 24.0));
    assert_eq!(placement(right, size, window).x, 496.0);
    // A window too short for either side keeps the list's top in view.
    let tiny = Size::new(800.0, 120.0);
    assert_eq!(
        placement(
            Rectangle::new(Point::new(0.0, 40.0), Size::new(1.5, 24.0)),
            size,
            tiny
        ),
        Point::new(4.0, 4.0)
    );
}
