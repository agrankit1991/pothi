// SPDX-License-Identifier: MIT OR Apache-2.0

//! Headless tests of the live-preview widget: simulated input goes in, and the
//! actions the widget publishes come out, as when a user drives it. No window
//! is opened; `iced_test` lays the widget out at a fixed size.
//!
//! Geometry used below: the editor has 16 px padding and 16 px text in 24 px
//! rows, so line `n` of plain text spans y = 16 + 24n to 40 + 24n.

use cosmic::Element;
use cosmic::iced::advanced::clipboard;
use cosmic::iced::advanced::input_method;
use cosmic::iced::advanced::renderer::Headless;
use cosmic::iced::keyboard::{self, Key, Modifiers, key::Named};
use cosmic::iced::{Event, Point, Size, mouse};
use iced_test::futures::futures::executor::block_on;
use iced_test::runtime::user_interface::{self, UserInterface};
use iced_test::simulator::{self, Simulator};
use pothi_editor::{Action, Document, Motion, Position, live_preview};

type Editor<'a> = Simulator<'a, Action, cosmic::Theme, cosmic::Renderer>;

const SIZE: Size = Size::new(800.0, 600.0);

/// The vertical middle of line `line` of plain text.
fn row(line: u16) -> f32 {
    16.0 + 24.0 * f32::from(line) + 12.0
}

/// An editable editor over `document`.
fn editor(document: &Document) -> Editor<'_> {
    let element: Element<'_, Action> = live_preview(document).on_action(|action| action).into();
    Simulator::with_size(cosmic::iced::Settings::default(), SIZE, element)
}

/// The actions the editor publishes for `events`.
fn actions(document: &Document, events: impl IntoIterator<Item = Event>) -> Vec<Action> {
    let mut ui = editor(document);
    ui.simulate(events);
    ui.into_messages().collect()
}

/// A key press, as the windowing layer reports it, without composed text.
fn press(key: impl Into<Key>, modifiers: Modifiers) -> Event {
    let key = key.into();
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers,
        repeat: false,
        text: None,
    })
}

fn letter(letter: &str) -> Key {
    Key::Character(letter.into())
}

fn moved(motion: Motion, select: bool) -> Action {
    Action::Move { motion, select }
}

fn moved_to(line: usize, byte: usize, select: bool) -> Action {
    Action::MoveTo {
        position: Position::new(line, byte),
        select,
    }
}

/// The editor as the app runs it: rebuilt over the current document for
/// every round of events, with its state kept between rounds. The
/// simulator starts from fresh state each time, so it can't show what
/// carries over from one edit or one document to the next.
struct Window {
    document: Document,
    cache: user_interface::Cache,
    renderer: cosmic::Renderer,
}

impl Window {
    fn new(document: Document) -> Self {
        let settings = cosmic::iced::Settings::default();
        let renderer = block_on(<cosmic::Renderer as Headless>::new(
            cosmic::iced::Font::with_name("Fira Sans"),
            settings.default_text_size,
            None,
        ))
        .expect("a headless renderer");
        Self {
            document,
            cache: user_interface::Cache::default(),
            renderer,
        }
    }

    /// Lays the editor out over the current document, delivers `events`
    /// with the pointer at `point`, and returns the published actions
    /// without applying them.
    fn events(&mut self, point: Point, events: impl IntoIterator<Item = Event>) -> Vec<Action> {
        let events: Vec<Event> = events.into_iter().collect();
        let element: Element<'_, Action> = live_preview(&self.document)
            .on_action(|action| action)
            .into();
        let mut ui = UserInterface::build(
            element,
            SIZE,
            std::mem::take(&mut self.cache),
            &mut self.renderer,
        );
        let mut actions = Vec::new();
        ui.update(
            &events,
            mouse::Cursor::Available(point),
            &mut self.renderer,
            &mut clipboard::Null,
            &mut actions,
        );
        self.cache = ui.into_cache();
        actions
    }

    /// Where the caret is drawn, as the editor reports it to the input
    /// method on a redraw.
    fn caret(&mut self) -> cosmic::iced::Rectangle {
        let events = [Event::Window(cosmic::iced::window::Event::RedrawRequested(
            cosmic::iced::time::Instant::now(),
        ))];
        let element: Element<'_, Action> = live_preview(&self.document)
            .on_action(|action| action)
            .into();
        let mut ui = UserInterface::build(
            element,
            SIZE,
            std::mem::take(&mut self.cache),
            &mut self.renderer,
        );
        let (state, _) = ui.update(
            &events,
            mouse::Cursor::Unavailable,
            &mut self.renderer,
            &mut clipboard::Null,
            &mut Vec::new(),
        );
        self.cache = ui.into_cache();
        match state {
            user_interface::State::Updated {
                input_method: cosmic::iced::advanced::InputMethod::Enabled { cursor, .. },
                ..
            } => cursor,
            _ => panic!("a focused editor asks for the input method"),
        }
    }

    /// Where a click at the top-left of the text lands: the first shown
    /// position.
    fn first_shown(&mut self) -> Position {
        match self
            .events(Point::new(17.0, row(0)), simulator::click())
            .first()
        {
            Some(Action::MoveTo { position, .. }) => *position,
            other => panic!("a click moves the caret, got {other:?}"),
        }
    }
}

/// A note long enough to scroll: `line 0` to `line 99`.
fn long_note() -> Document {
    let lines: Vec<String> = (0..100).map(|n| format!("line {n}")).collect();
    Document::new(&lines.join("\n"))
}

#[test]
fn typing_publishes_one_insert_per_character() {
    let document = Document::new("");
    let mut ui = editor(&document);
    ui.typewrite("hi");
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        [Action::Insert("h".into()), Action::Insert("i".into())]
    );
}

#[test]
fn editing_keys_publish_their_edits() {
    let document = Document::new("ab");
    let none = Modifiers::empty();
    assert_eq!(
        actions(
            &document,
            [
                press(Named::Enter, none),
                press(Named::Backspace, none),
                press(Named::Delete, none),
            ]
        ),
        [Action::Enter, Action::Backspace, Action::Delete]
    );
}

#[test]
fn arrows_move_by_character_word_line_and_document_and_shift_selects() {
    let document = Document::new("one two");
    let (none, shift, ctrl) = (Modifiers::empty(), Modifiers::SHIFT, Modifiers::CTRL);
    assert_eq!(
        actions(
            &document,
            [
                press(Named::ArrowLeft, none),
                press(Named::ArrowRight, shift),
                press(Named::ArrowLeft, ctrl),
                press(Named::ArrowRight, ctrl | shift),
                press(Named::Home, none),
                press(Named::End, shift),
                press(Named::Home, ctrl),
                press(Named::End, ctrl),
            ]
        ),
        [
            moved(Motion::Left, false),
            moved(Motion::Right, true),
            moved(Motion::WordLeft, false),
            moved(Motion::WordRight, true),
            moved(Motion::LineStart, false),
            moved(Motion::LineEnd, true),
            moved(Motion::DocumentStart, false),
            moved(Motion::DocumentEnd, false),
        ]
    );
}

#[test]
fn up_and_down_move_between_lines_through_the_layout() {
    let document = Document::new("first\nsecond\nthird");
    assert_eq!(
        actions(
            &document,
            [
                press(Named::ArrowDown, Modifiers::empty()),
                press(Named::ArrowDown, Modifiers::SHIFT),
                press(Named::ArrowUp, Modifiers::empty()),
            ]
        ),
        // The document stays unchanged between presses, so each move starts
        // from the caret at the start of the note.
        [
            moved_to(1, 0, false),
            moved_to(1, 0, true),
            moved_to(0, 0, false)
        ]
    );
}

#[test]
fn up_on_the_last_row_of_the_last_line_goes_to_its_end() {
    let mut document = Document::new("only line");
    document.perform(Action::Move {
        motion: Motion::LineEnd,
        select: false,
    });
    assert_eq!(
        actions(&document, [press(Named::ArrowDown, Modifiers::empty())]),
        [moved_to(0, 9, false)]
    );
}

#[test]
fn page_down_moves_a_screenful_and_page_up_returns() {
    let mut document = long_note();
    let down = actions(&document, [press(Named::PageDown, Modifiers::empty())]);
    let [
        Action::MoveTo {
            position,
            select: false,
        },
    ] = down.as_slice()
    else {
        panic!("one MoveTo expected, got {down:?}");
    };
    // 568 px of text area hold 23 rows of 24 px; a page keeps one of them
    // in view for context.
    assert_eq!(position.line, 22);

    document.perform(down[0].clone());
    assert_eq!(
        actions(&document, [press(Named::PageUp, Modifiers::empty())]),
        [moved_to(0, 0, false)]
    );
}

#[test]
fn command_shortcuts_select_all_and_cut_the_selection() {
    let mut document = Document::new("some text");
    assert_eq!(
        actions(&document, [press(letter("a"), Modifiers::CTRL)]),
        [Action::SelectAll]
    );

    // Copy and paste publish nothing with an empty clipboard and no
    // selection; cut deletes a selection after copying it.
    assert_eq!(
        actions(
            &document,
            [
                press(letter("c"), Modifiers::CTRL),
                press(letter("v"), Modifiers::CTRL),
                press(letter("x"), Modifiers::CTRL),
            ]
        ),
        []
    );
    document.perform(Action::SelectAll);
    assert_eq!(
        actions(&document, [press(letter("x"), Modifiers::CTRL)]),
        [Action::Backspace]
    );
}

#[test]
fn undo_and_redo_have_their_usual_keys() {
    let document = Document::new("some text");
    assert_eq!(
        actions(
            &document,
            [
                press(letter("z"), Modifiers::CTRL),
                press(letter("Z"), Modifiers::CTRL | Modifiers::SHIFT),
                press(letter("y"), Modifiers::CTRL),
                // Without Ctrl these are plain letters, which the key map
                // types only when the press carries text.
                press(letter("z"), Modifiers::empty()),
                press(letter("q"), Modifiers::CTRL),
            ]
        ),
        [Action::Undo, Action::Redo, Action::Redo]
    );
}

#[test]
fn a_click_places_the_caret_where_it_lands() {
    let document = Document::new("hello\nworld");
    for (point, expected) in [
        (Point::new(17.0, row(0)), moved_to(0, 0, false)),
        (Point::new(700.0, row(1)), moved_to(1, 5, false)),
        // Below the text: the last line.
        (Point::new(700.0, 500.0), moved_to(1, 5, false)),
    ] {
        let mut ui = editor(&document);
        ui.point_at(point);
        ui.simulate(simulator::click());
        assert_eq!(
            ui.into_messages().collect::<Vec<_>>(),
            [expected],
            "click at {point:?}"
        );
    }
}

/// The layout starts a paragraph at a paragraph separator, which would
/// split one source line into rows whose click offsets restart at zero.
#[test]
fn a_paragraph_separator_inside_a_line_keeps_clicks_on_their_bytes() {
    let document = Document::new("क\u{2029}hello\nworld");
    for (point, expected) in [
        (Point::new(700.0, row(0)), moved_to(0, 11, false)),
        (Point::new(700.0, row(1)), moved_to(1, 5, false)),
    ] {
        let mut ui = editor(&document);
        ui.point_at(point);
        ui.simulate(simulator::click());
        assert_eq!(
            ui.into_messages().collect::<Vec<_>>(),
            [expected],
            "click at {point:?}"
        );
    }
}

#[test]
fn double_and_triple_clicks_select_a_word_then_the_line() {
    let document = Document::new("hello world");
    let mut ui = editor(&document);
    ui.point_at(Point::new(17.0, row(0)));
    for _ in 0..3 {
        ui.simulate(simulator::click());
    }
    let start = moved_to(0, 0, false);
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        [
            start.clone(),
            start.clone(),
            Action::SelectWord,
            start,
            Action::SelectLine
        ]
    );
}

#[test]
fn shift_click_extends_the_selection() {
    let document = Document::new("hello\nworld");
    let mut ui = editor(&document);
    ui.simulate([Event::Keyboard(keyboard::Event::ModifiersChanged(
        Modifiers::SHIFT,
    ))]);
    ui.point_at(Point::new(700.0, row(1)));
    ui.simulate(simulator::click());
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        [moved_to(1, 5, true)]
    );
}

#[test]
fn dragging_selects_until_the_button_is_released() {
    let document = Document::new("hello\nworld");
    let mut ui = editor(&document);
    ui.point_at(Point::new(17.0, row(0)));
    ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
        mouse::Button::Left,
    ))]);
    ui.simulate([Event::Mouse(mouse::Event::CursorMoved {
        position: Point::new(700.0, row(1)),
    })]);
    ui.simulate([Event::Mouse(mouse::Event::ButtonReleased(
        mouse::Button::Left,
    ))]);
    ui.simulate([Event::Mouse(mouse::Event::CursorMoved {
        position: Point::new(17.0, row(1)),
    })]);
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        [moved_to(0, 0, false), moved_to(1, 5, true)]
    );
}

#[test]
fn escape_unfocuses_and_a_click_focuses_again() {
    let document = Document::new("hello");
    let mut ui = editor(&document);
    ui.simulate([press(Named::Escape, Modifiers::empty())]);
    ui.typewrite("x");
    ui.point_at(Point::new(17.0, row(0)));
    ui.simulate(simulator::click());
    ui.typewrite("y");
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        [moved_to(0, 0, false), Action::Insert("y".into())]
    );
}

#[test]
fn a_read_only_editor_publishes_nothing() {
    let document = Document::new("hello");
    let element: Element<'_, Action> = live_preview(&document).into();
    let mut ui = Simulator::with_size(cosmic::iced::Settings::default(), SIZE, element);
    ui.typewrite("x");
    ui.point_at(Point::new(17.0, row(0)));
    ui.simulate(simulator::click());
    assert_eq!(ui.into_messages().count(), 0);
}

#[test]
fn input_method_commits_insert_and_composition_alone_does_not() {
    let document = Document::new("");
    let mut ui = editor(&document);
    ui.simulate([
        Event::InputMethod(input_method::Event::Opened),
        Event::InputMethod(input_method::Event::Preedit("नम".into(), Some(0..6))),
    ]);
    // Drawing while composing asks the input method to show its window at
    // the caret.
    ui.snapshot(&cosmic::Theme::dark())
        .expect("the editor renders");
    ui.simulate([
        Event::InputMethod(input_method::Event::Commit("नमस्ते".into())),
        Event::InputMethod(input_method::Event::Closed),
    ]);
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        [Action::Insert("नमस्ते".into())]
    );
}

#[test]
fn the_wheel_scrolls_by_three_rows_per_step() {
    let document = long_note();
    let mut ui = editor(&document);
    ui.point_at(Point::new(17.0, row(0)));
    ui.simulate([Event::Mouse(mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Lines { x: 0.0, y: -2.0 },
    })]);
    ui.simulate(simulator::click());
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        [moved_to(6, 0, false)]
    );
}

#[test]
fn another_document_opens_at_its_top() {
    let mut window = Window::new(long_note());
    window.events(
        Point::new(17.0, row(0)),
        [Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Lines { x: 0.0, y: -10.0 },
        })],
    );
    assert_eq!(window.first_shown().line, 30);
    // A note opened next starts at its top, not where the last one was.
    window.document = long_note();
    assert_eq!(window.first_shown(), Position::new(0, 0));
}

#[test]
fn a_line_taller_than_the_view_keeps_the_caret_in_view_while_typing() {
    let mut window = Window::new(Document::new(&"word ".repeat(1_500)));
    window.events(Point::ORIGIN, []);
    window.document.perform(Action::Move {
        motion: Motion::DocumentEnd,
        select: false,
    });
    for letter in ["x", "y", "z", "w"] {
        window.document.perform(Action::Insert(letter.into()));
        let first = window.first_shown();
        assert!(
            first.byte > 5_000,
            "after {letter}: the view starts at {first:?}"
        );
    }
    // A caret in the middle of the line is shown too, not just its ends.
    window.document.perform(Action::MoveTo {
        position: Position::new(0, 3_750),
        select: false,
    });
    let first = window.first_shown();
    assert!(
        (1_500..=3_750).contains(&first.byte),
        "the view starts at {first:?}"
    );
}

#[test]
fn a_caret_at_a_soft_wrap_shows_at_the_start_of_the_next_row() {
    let mut window = Window::new(Document::new(&"word ".repeat(40)));
    window.events(Point::ORIGIN, []);
    let clicked = window.events(Point::new(17.0, row(1)), simulator::click());
    let Some(Action::MoveTo { position, .. }) = clicked.first() else {
        panic!("a click moves the caret, got {clicked:?}");
    };
    assert!(position.byte > 0, "the line wraps: {position:?}");
    window.document.perform(Action::MoveTo {
        position: *position,
        select: false,
    });
    let caret = window.caret();
    assert!(
        caret.y > row(0) && caret.x < 40.0,
        "drawn at {caret:?} for {position:?}"
    );
}

#[test]
fn a_key_press_that_types_several_characters_inserts_them_all() {
    let key = Event::Keyboard(keyboard::Event::KeyPressed {
        key: letter("b"),
        modified_key: letter("b"),
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers: Modifiers::empty(),
        repeat: false,
        text: Some("\u{b4}b".into()),
    });
    let document = Document::new("");
    assert_eq!(
        actions(&document, [key]),
        [Action::Insert("\u{b4}b".into())]
    );
}

#[test]
fn a_tiny_text_size_still_takes_clicks() {
    let document = Document::new("hello");
    let element: Element<'_, Action> = live_preview(&document)
        .text_size(0.5)
        .on_action(|action| action)
        .into();
    let mut ui = Simulator::with_size(cosmic::iced::Settings::default(), SIZE, element);
    ui.point_at(Point::new(17.0, row(0)));
    ui.simulate(simulator::click());
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(
        matches!(messages.as_slice(), [Action::MoveTo { .. }]),
        "{messages:?}"
    );
}

#[test]
fn pixel_scrolling_moves_by_pixels_and_stops_at_the_top() {
    let document = long_note();
    let mut ui = editor(&document);
    ui.point_at(Point::new(17.0, row(0)));
    ui.simulate([
        Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Pixels { x: 0.0, y: -48.0 },
        }),
        Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Pixels { x: 0.0, y: 1000.0 },
        }),
        Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Pixels { x: 0.0, y: -48.0 },
        }),
    ]);
    ui.simulate(simulator::click());
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        [moved_to(2, 0, false)]
    );
}

/// Renders `document` in the dark theme and returns the snapshot's path,
/// named `name`, under Cargo's scratch directory for integration tests.
fn render(document: &Document, name: &str) -> std::path::PathBuf {
    let directory = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("live_preview");
    let path = directory.join(name);
    // A stale image from an earlier run would be compared instead of written.
    if let Ok(entries) = std::fs::read_dir(&directory) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with(name) {
                std::fs::remove_file(entry.path()).expect("stale snapshot removable");
            }
        }
    }
    let element: Element<'_, Action> = live_preview(document).into();
    Simulator::with_size(cosmic::iced::Settings::default(), SIZE, element)
        .snapshot(&cosmic::Theme::dark())
        .expect("the editor renders")
        .matches_image(&path)
        .expect("the snapshot is written");
    path
}

#[test]
fn a_selection_and_inline_code_change_what_is_drawn() {
    let plain = Document::new("some `code` here\nand more");
    let plain_image = render(&plain, "plain");

    let mut selected = plain.clone();
    selected.perform(Action::SelectAll);
    let element: Element<'_, Action> = live_preview(&selected).into();
    let matches = Simulator::with_size(cosmic::iced::Settings::default(), SIZE, element)
        .snapshot(&cosmic::Theme::dark())
        .expect("the editor renders")
        .matches_image(&plain_image)
        .expect("the snapshot is compared");
    assert!(
        !matches,
        "a selected note looks different from an unselected one"
    );
}

#[test]
fn a_click_on_a_rendered_line_maps_back_to_the_source() {
    // Line 0 renders as "bold x" with its `**` hidden, because the caret is
    // on line 1. A click before the shown "b" lands before "b" in the source,
    // after the hidden `**`; a click past the end lands after the last byte.
    let mut document = Document::new("**bold** x\nnext");
    document.perform(Action::MoveTo {
        position: Position::new(1, 0),
        select: false,
    });
    for (x, expected) in [
        (17.0, moved_to(0, 2, false)),
        (700.0, moved_to(0, 10, false)),
    ] {
        let mut ui = editor(&document);
        ui.point_at(Point::new(x, row(0)));
        ui.simulate(simulator::click());
        assert_eq!(
            ui.into_messages().collect::<Vec<_>>(),
            [expected],
            "click at x = {x}"
        );
    }
}
