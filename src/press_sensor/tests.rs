// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `press_sensor.rs`. As its child module they reach its
//! private items.

use super::*;
use cosmic::iced::advanced::renderer::Headless;
use cosmic::iced::{Point, mouse::Button};
use cosmic::widget::{button, container, text};
use iced_test::Simulator;
use iced_test::futures::futures::executor::block_on;

/// What the test window heard.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Heard {
    Sensor,
    Button,
}

/// A 400 x 300 window with a sensor over the 200 x 100 box at its top
/// left, holding a button labelled "Go".
fn window() -> Simulator<'static, Heard, Theme, Renderer> {
    let content = container(button::text("Go").on_press(Heard::Button))
        .width(200)
        .height(100);
    let sensor: Element<'static, Heard> = press_sensor(content, Heard::Sensor).into();
    Simulator::with_size(
        cosmic::iced::Settings::default(),
        Size::new(400.0, 300.0),
        sensor,
    )
}

/// Presses and releases the left button at `point`; returns what was heard.
fn click_at(point: Point) -> Vec<Heard> {
    let mut ui = window();
    ui.point_at(point);
    ui.simulate([
        Event::Mouse(mouse::Event::ButtonPressed(Button::Left)),
        Event::Mouse(mouse::Event::ButtonReleased(Button::Left)),
    ]);
    ui.into_messages().collect()
}

#[test]
fn a_press_the_content_handles_is_reported_first() {
    let mut ui = window();
    let go = ui.find("Go").expect("the button shows through the sensor");
    let centre = go.bounds().center();
    assert_eq!(click_at(centre), [Heard::Sensor, Heard::Button]);
}

#[test]
fn a_press_on_the_content_away_from_its_widgets_is_reported() {
    assert_eq!(click_at(Point::new(190.0, 90.0)), [Heard::Sensor]);
}

#[test]
fn a_press_outside_is_not_reported() {
    assert_eq!(click_at(Point::new(300.0, 250.0)), []);
}

#[test]
fn any_button_and_a_touch_count_as_presses() {
    let mut ui = window();
    ui.point_at(Point::new(190.0, 90.0));
    ui.simulate([
        Event::Mouse(mouse::Event::ButtonPressed(Button::Right)),
        Event::Mouse(mouse::Event::CursorMoved {
            position: Point::new(190.0, 90.0),
        }),
        Event::Touch(touch::Event::FingerPressed {
            id: touch::Finger(0),
            position: Point::new(190.0, 90.0),
        }),
    ]);
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        [Heard::Sensor, Heard::Sensor]
    );
}

#[test]
fn the_content_draws_exactly_as_it_would_alone() {
    let theme = Theme::dark();
    let content = || {
        container(button::text("Go").on_press(Heard::Button))
            .width(200)
            .height(100)
    };
    let draw = |element: Element<'static, Heard>| {
        Simulator::with_size(
            cosmic::iced::Settings::default(),
            Size::new(400.0, 300.0),
            element,
        )
        .snapshot(&theme)
        .expect("a snapshot")
    };
    let folder = tempfile::TempDir::new().unwrap();
    let hash = folder.path().join("drawing");
    // The first comparison writes the bare content's hash, the second
    // compares the wrapped content's pixels with it.
    assert!(draw(content().into()).matches_hash(&hash).unwrap());
    let wrapped = press_sensor(content(), Heard::Sensor).into();
    assert!(draw(wrapped).matches_hash(&hash).unwrap());
}

#[test]
fn accessibility_and_drop_targets_are_the_contents() {
    let renderer = block_on(<Renderer as Headless>::new(
        cosmic::iced::Font::with_name("Fira Sans"),
        cosmic::iced::Settings::default().default_text_size,
        // Named, or the renderer starts a GPU device first (D89).
        Some("tiny-skia"),
    ))
    .expect("a headless renderer");
    let limits = layout::Limits::new(Size::ZERO, Size::new(400.0, 300.0));
    let mut bare: Element<'static, Heard> = text("Go").into();
    let mut wrapped: Element<'static, Heard> = press_sensor(text("Go"), Heard::Sensor).into();
    let mut bare_tree = Tree::new(&bare);
    let mut wrapped_tree = Tree::new(&wrapped);
    let bare_node = bare
        .as_widget_mut()
        .layout(&mut bare_tree, &renderer, &limits);
    let wrapped_node = wrapped
        .as_widget_mut()
        .layout(&mut wrapped_tree, &renderer, &limits);
    assert_eq!(bare_node.bounds(), wrapped_node.bounds());

    let cursor = mouse::Cursor::Unavailable;
    let bare_nodes = bare
        .as_widget()
        .a11y_nodes(Layout::new(&bare_node), &bare_tree, cursor);
    let wrapped_nodes =
        wrapped
            .as_widget()
            .a11y_nodes(Layout::new(&wrapped_node), &wrapped_tree, cursor);
    // Each text widget has its own unique id, so the trees match in shape
    // and labels rather than byte for byte.
    assert_eq!(bare_nodes.root().len(), 1);
    assert_eq!(wrapped_nodes.root().len(), 1);
    assert!(format!("{wrapped_nodes:?}").contains("label: \"Go\""));

    let mut rectangles = clipboard::DndDestinationRectangles::new();
    wrapped.as_widget().drag_destinations(
        &wrapped_tree,
        Layout::new(&wrapped_node),
        &renderer,
        &mut rectangles,
    );
    assert!(rectangles.into_rectangles().is_empty());
    assert_eq!(
        wrapped.as_widget().size_hint(),
        bare.as_widget().size_hint()
    );
    assert_eq!(wrapped.as_widget().size(), bare.as_widget().size());
}
