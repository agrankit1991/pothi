// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `drag_label.rs`. As its child module they reach its
//! private items.

use super::*;
use cosmic::iced::Event;
use cosmic::iced::mouse::Button;
use cosmic::widget::button;
use iced_test::Simulator;
use std::path::Path;
use tempfile::TempDir;

const WINDOW: Size = Size::new(400.0, 300.0);

/// A 400 x 300 window holding a button labelled "Go" and, with `label`, a
/// drag label for a pointer there.
fn window(label: Option<(&str, Point)>) -> Simulator<'static, (), Theme, Renderer> {
    let mut row = cosmic::iced::widget::row![button::text("Go").on_press(())];
    if let Some((text, pointer)) = label {
        row = row.push(drag_label(text, pointer));
    }
    Simulator::with_size(cosmic::iced::Settings::default(), WINDOW, row)
}

/// Whether the window, rendered, matches the image at `path`; the first
/// render is written there, and matches.
fn matches(ui: &mut Simulator<'static, (), Theme, Renderer>, path: &Path) -> bool {
    ui.snapshot(&Theme::dark())
        .expect("the window renders")
        .matches_image(path)
        .expect("the snapshot is compared")
}

#[test]
fn the_label_sits_below_and_right_of_the_pointer() {
    let label = Size::new(80.0, 28.0);
    assert_eq!(
        place(Point::new(100.0, 50.0), label, WINDOW),
        Point::new(114.0, 68.0)
    );
}

#[test]
fn the_label_stays_inside_the_window() {
    let label = Size::new(80.0, 28.0);
    assert_eq!(
        place(Point::new(395.0, 295.0), label, WINDOW),
        Point::new(320.0, 272.0),
        "pulled back from the right and bottom edges"
    );
    assert_eq!(
        place(Point::new(-50.0, -50.0), label, WINDOW),
        Point::ORIGIN,
        "a pointer left of and above the window"
    );
    assert_eq!(
        place(Point::new(10.0, 10.0), Size::new(500.0, 400.0), WINDOW),
        Point::ORIGIN,
        "a label larger than the window starts at its corner"
    );
}

#[test]
fn the_label_shows_and_follows_the_pointer() {
    let images = TempDir::new().unwrap();
    let plain = images.path().join("plain");
    let labelled = images.path().join("labelled");
    assert!(
        matches(&mut window(None), &plain),
        "the first render is kept"
    );
    let at = Point::new(100.0, 100.0);
    assert!(
        !matches(&mut window(Some(("plan", at))), &plain),
        "the label is drawn"
    );
    assert!(matches(&mut window(Some(("plan", at))), &labelled));
    assert!(
        !matches(
            &mut window(Some(("plan", Point::new(200.0, 150.0)))),
            &labelled
        ),
        "the label moves with the pointer"
    );
    assert!(
        !matches(&mut window(Some(("goals", at))), &labelled),
        "the label names what is dragged"
    );
    let long = "a very long name ".repeat(40);
    assert!(
        !matches(&mut window(Some((&long, at))), &labelled),
        "a long name still draws"
    );
}

#[test]
fn the_label_takes_no_room_and_leaves_the_pointer_to_what_is_under_it() {
    let go = window(None).find("Go").expect("the button shows").bounds();
    // The label lands right over the button.
    let pointer = go.center() - OFFSET;
    let mut ui = window(Some(("plan", pointer)));
    assert_eq!(ui.find("Go").expect("the button shows").bounds(), go);
    ui.point_at(go.center());
    ui.simulate([
        Event::Mouse(mouse::Event::ButtonPressed(Button::Left)),
        Event::Mouse(mouse::Event::ButtonReleased(Button::Left)),
    ]);
    assert_eq!(ui.into_messages().count(), 1, "the button is pressed");
}

#[test]
fn the_label_shows_when_its_widget_is_the_whole_view() {
    let images = TempDir::new().unwrap();
    let plan = images.path().join("plan");
    let alone = |text: &'static str, at: Point| {
        let label: Element<'static, ()> = drag_label(text, at).into();
        Simulator::with_size(cosmic::iced::Settings::default(), WINDOW, label)
    };
    let at = Point::new(100.0, 100.0);
    assert!(
        matches(&mut alone("plan", at), &plan),
        "the first render is kept"
    );
    assert!(
        matches(&mut alone("plan", at), &plan),
        "and drawn the same again"
    );
    assert!(
        !matches(&mut alone("goals", at), &plan),
        "the label names what is dragged"
    );
    assert!(
        !matches(&mut alone("plan", Point::new(200.0, 150.0)), &plan),
        "the label is at the pointer"
    );
}
