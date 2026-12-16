// SPDX-License-Identifier: MIT OR Apache-2.0

//! Headless tests of the live-preview widget: simulated input goes in, and the
//! actions the widget publishes come out, as when a user drives it. No window
//! is opened; `iced_test` lays the widget out at a fixed size.
//!
//! Geometry used below: the editor has 16 px padding and 16 px text in 24 px
//! rows, so line `n` of plain text spans y = 16 + 24n to 40 + 24n.

use cosmic::Element;
use cosmic::iced::advanced::InputMethod;
use cosmic::iced::advanced::clipboard;
use cosmic::iced::advanced::image;
use cosmic::iced::advanced::input_method;
use cosmic::iced::advanced::renderer::Headless;
use cosmic::iced::advanced::widget::{Id, operation};
use cosmic::iced::keyboard::{self, Key, Modifiers, key::Named};
use cosmic::iced::{Event, Point, Size, event, mouse};
use iced_test::futures::futures::executor::block_on;
use iced_test::runtime::user_interface::{self, UserInterface};
use iced_test::simulator::{self, Simulator};
use pothi_editor::{
    Action, ColumnChange, Document, EmbedImage, EmbedView, Formatting, HeadingLevel, Mark, Markup,
    Motion, Position, Reveal, RowChange, Shortcuts, Suggestion, SuggestionEvent, TableChange,
    live_preview,
};
use std::sync::LazyLock;

type Editor<'a> = Simulator<'a, Action, cosmic::Theme, cosmic::Renderer>;

const SIZE: Size = Size::new(800.0, 600.0);

/// The editor's shortcuts from Pothi's default keymap, as the app gives them.
static SHORTCUTS: LazyLock<Shortcuts> =
    LazyLock::new(|| Shortcuts::new(&pothi_keymap::default_keymap()));

/// The vertical middle of line `line` of plain text.
fn row(line: u16) -> f32 {
    16.0 + 24.0 * f32::from(line) + 12.0
}

/// An editable editor over `document`.
fn editor(document: &Document) -> Editor<'_> {
    let element: Element<'_, Action> = live_preview(document)
        .on_action(|action| action)
        .shortcuts(&SHORTCUTS)
        .into();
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

/// A renderer for laying the editor out without a window.
fn headless_renderer() -> cosmic::Renderer {
    let settings = cosmic::iced::Settings::default();
    block_on(<cosmic::Renderer as Headless>::new(
        cosmic::iced::Font::with_name("Fira Sans"),
        settings.default_text_size,
        // Named, or the renderer starts a GPU device first (D89).
        Some("tiny-skia"),
    ))
    .expect("a headless renderer")
}

/// The name the test window gives its editor.
const EDITOR: &str = "editor";

/// The editor as the app runs it: rebuilt over the current document for
/// every round of events, with its state kept between rounds. The
/// simulator starts from fresh state each time, so it can't show what
/// carries over from one edit or one document to the next.
struct Window {
    document: Document,
    /// Whether the editor is built covered, as under a dialog.
    is_covered: bool,
    /// The line the app asks the editor to show, if any.
    reveal: Option<Reveal>,
    cache: user_interface::Cache,
    renderer: cosmic::Renderer,
}

impl Window {
    fn new(document: Document) -> Self {
        Self {
            document,
            is_covered: false,
            reveal: None,
            cache: user_interface::Cache::default(),
            renderer: headless_renderer(),
        }
    }

    /// Lays the editor out over the current document, delivers `events`
    /// with the pointer at `point`, and returns the published actions
    /// without applying them.
    fn events(&mut self, point: Point, events: impl IntoIterator<Item = Event>) -> Vec<Action> {
        let events: Vec<Event> = events.into_iter().collect();
        let element: Element<'_, Action> = live_preview(&self.document)
            .id(Id::new(EDITOR))
            .on_action(|action| action)
            .shortcuts(&SHORTCUTS)
            .covered(self.is_covered)
            .reveal(self.reveal)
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

    /// Runs the toolkit's focus operation for the widget named `id`, as an
    /// app does to hand a widget the keyboard.
    fn focus(&mut self, id: Id) {
        let element: Element<'_, Action> = live_preview(&self.document)
            .id(Id::new(EDITOR))
            .on_action(|action| action)
            .into();
        let mut ui = UserInterface::build(
            element,
            SIZE,
            std::mem::take(&mut self.cache),
            &mut self.renderer,
        );
        ui.operate(&self.renderer, &mut operation::focusable::focus::<()>(id));
        self.cache = ui.into_cache();
    }

    /// What the editor asks of the input method on a redraw: where the
    /// caret is drawn while focused, or nothing.
    fn input_method(&mut self) -> InputMethod {
        let events = [Event::Window(cosmic::iced::window::Event::RedrawRequested(
            cosmic::iced::time::Instant::now(),
        ))];
        let element: Element<'_, Action> = live_preview(&self.document)
            .id(Id::new(EDITOR))
            .on_action(|action| action)
            .shortcuts(&SHORTCUTS)
            .covered(self.is_covered)
            .reveal(self.reveal)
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
            user_interface::State::Updated { input_method, .. } => input_method,
            user_interface::State::Outdated => panic!("the editor redraws without a new layout"),
        }
    }

    /// Where the caret is drawn, as the editor reports it to the input
    /// method on a redraw.
    fn caret(&mut self) -> cosmic::iced::Rectangle {
        match self.input_method() {
            InputMethod::Enabled { cursor, .. } => cursor,
            InputMethod::Disabled => panic!("a focused editor asks for the input method"),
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

/// Scrolls the editor in `window` by `lines` rows of the wheel (positive
/// moves the text down, toward the top of the note).
fn wheel(window: &mut Window, lines: f32) {
    window.events(
        Point::new(17.0, row(0)),
        [Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Lines { x: 0.0, y: lines },
        })],
    );
}

#[test]
fn up_and_down_move_between_the_rows_of_a_wrapped_line() {
    let mut document = Document::new(&"word ".repeat(400));
    let down = actions(&document, [press(Named::ArrowDown, Modifiers::empty())]);
    let [
        Action::MoveTo {
            position: second_row,
            select: false,
        },
    ] = down.as_slice()
    else {
        panic!("one MoveTo expected, got {down:?}");
    };
    assert_eq!(second_row.line, 0, "the move stays in the wrapped line");
    assert!(
        (50..400).contains(&second_row.byte),
        "the second row starts after the first: {second_row:?}"
    );

    document.perform(down[0].clone());
    assert_eq!(
        actions(&document, [press(Named::ArrowUp, Modifiers::empty())]),
        [moved_to(0, 0, false)]
    );
}

#[test]
fn a_caret_moved_below_the_view_scrolls_it_into_view() {
    let mut window = Window::new(long_note());
    window.events(Point::ORIGIN, []);
    window.document.perform(Action::MoveTo {
        position: Position::new(40, 0),
        select: false,
    });
    let caret = window.caret();
    assert!(
        caret.y >= 0.0 && caret.y + caret.height <= SIZE.height,
        "the caret is drawn inside the view: {caret:?}"
    );
    // Line 40 sits at the bottom: 23 and a bit rows of 24 px fit above it.
    assert_eq!(window.first_shown().line, 17);
}

#[test]
fn a_new_line_moves_the_caret_one_row_down() {
    let mut window = Window::new(Document::new("first"));
    window.events(Point::ORIGIN, []);
    let before = window.caret();
    window.document.perform(Action::Enter);
    let after = window.caret();
    assert!(
        (after.y - before.y - 24.0).abs() < 0.5,
        "{before:?} then {after:?}"
    );
}

#[test]
fn scrolling_stops_at_the_last_line_and_finds_the_top_again() {
    let lines: Vec<String> = (0..1_000).map(|n| format!("line {n}")).collect();
    let mut window = Window::new(Document::new(&lines.join("\n")));
    wheel(&mut window, -400.0);
    assert_eq!(window.first_shown(), Position::new(999, 0));
    // Lines far from the view were dropped on the way; they lay out again.
    wheel(&mut window, 400.0);
    assert_eq!(window.first_shown(), Position::new(0, 0));
}

#[test]
fn scrolling_stops_at_the_last_line_with_text_over_blank_lines_at_the_end() {
    let lines: Vec<String> = (0..200).map(|n| format!("line {n}")).collect();
    let mut window = Window::new(Document::new(&format!("{}\n\n \n", lines.join("\n"))));
    wheel(&mut window, -400.0);
    assert_eq!(window.first_shown(), Position::new(199, 0));
}

#[test]
fn a_note_of_blank_lines_alone_stays_at_its_top() {
    let mut window = Window::new(Document::new(&"\n".repeat(300)));
    wheel(&mut window, -50.0);
    assert_eq!(window.first_shown(), Position::new(0, 0));
}

#[test]
fn the_wheel_leaves_a_view_the_caret_took_into_blank_lines_at_the_end() {
    let text = format!("{}{}", "line\n".repeat(50), "\n".repeat(150));
    let mut window = Window::new(Document::new(&text));
    window.events(Point::ORIGIN, []);
    window.document.perform(Action::MoveTo {
        position: Position::new(199, 0),
        select: false,
    });
    let followed = window.first_shown().line;
    assert!(followed > 49, "the view followed the caret: {followed}");
    wheel(&mut window, -10.0);
    assert_eq!(window.first_shown().line, followed, "no further down");
    wheel(&mut window, 1.0);
    assert!(window.first_shown().line < followed, "and up as ever");
}

#[test]
fn a_caret_scrolled_out_of_view_puts_the_input_method_at_the_top() {
    let mut window = Window::new(long_note());
    wheel(&mut window, -10.0);
    let caret = window.caret();
    assert_eq!((caret.x, caret.y), (16.0, 16.0), "{caret:?}");
}

#[test]
fn an_unfocused_editor_turns_the_input_method_off() {
    let mut window = Window::new(Document::new("hello"));
    window.events(Point::ORIGIN, [press(Named::Escape, Modifiers::empty())]);
    assert_eq!(window.input_method(), InputMethod::Disabled);
}

#[test]
fn a_click_outside_the_editor_takes_its_focus_away() {
    let document = Document::new("hello");
    let mut ui = editor(&document);
    ui.point_at(Point::new(SIZE.width + 50.0, SIZE.height + 50.0));
    ui.simulate(simulator::click());
    ui.typewrite("x");
    assert_eq!(ui.into_messages().count(), 0);
}

#[test]
fn a_focus_operation_gives_the_named_editor_the_keyboard_back() {
    let mut window = Window::new(Document::new("hello"));
    let outside = Point::new(SIZE.width + 50.0, SIZE.height + 50.0);
    window.events(outside, simulator::click());
    assert_eq!(window.events(outside, simulator::typewrite("x")), []);
    // Another widget's name takes the keyboard nowhere near the editor.
    window.focus(Id::new("elsewhere"));
    assert_eq!(window.events(outside, simulator::typewrite("y")), []);
    window.focus(Id::new(EDITOR));
    assert_eq!(
        window.events(outside, simulator::typewrite("z")),
        [Action::Insert("z".into())]
    );
}

#[test]
fn copying_a_selection_changes_nothing() {
    let mut document = Document::new("some text");
    document.perform(Action::SelectAll);
    assert_eq!(
        actions(&document, [press(letter("c"), Modifiers::CTRL)]),
        []
    );
}

#[test]
fn padding_moves_the_text_and_its_click_targets() {
    let document = Document::new("a\nb\nc");
    let element: Element<'_, Action> = live_preview(&document)
        .padding(40)
        .on_action(|action| action)
        .into();
    let mut ui = Simulator::with_size(cosmic::iced::Settings::default(), SIZE, element);
    // With 40 px of padding line 1 spans y = 64 to 88; with the default
    // 16 px, y = 76 would be line 2.
    ui.point_at(Point::new(41.0, 76.0));
    ui.simulate(simulator::click());
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        [moved_to(1, 0, false)]
    );
}

#[test]
fn headings_are_taller_by_level_down_to_body_text() {
    let caret_below = |line: &str| {
        let mut document = Document::new(&format!("{line}\nx"));
        document.perform(Action::MoveTo {
            position: Position::new(1, 0),
            select: false,
        });
        let mut window = Window::new(document);
        window.events(Point::ORIGIN, []);
        window.caret().y
    };
    let below: Vec<f32> = ["# h", "## h", "### h", "#### h", "##### h", "h"]
        .into_iter()
        .map(caret_below)
        .collect();
    assert!(
        below.windows(2).take(4).all(|pair| pair[0] > pair[1]),
        "levels 1 to 5 shrink: {below:?}"
    );
    assert_eq!(below[4], below[5], "level 5 is body sized: {below:?}");
}

#[test]
fn links_and_strikethrough_draw_their_lines() {
    for (marked, plain, name) in [
        (
            "[gone](https://example.com) x\nnext",
            "gone x\nnext",
            "link",
        ),
        ("~~gone~~ x\nnext", "gone x\nnext", "strikethrough"),
    ] {
        let mut marked = Document::new(marked);
        marked.perform(Action::MoveTo {
            position: Position::new(1, 0),
            select: false,
        });
        let mut plain = Document::new(plain);
        plain.perform(Action::MoveTo {
            position: Position::new(1, 0),
            select: false,
        });
        let plain_image = render(&plain, &format!("{name}-plain"));
        let element: Element<'_, Action> = live_preview(&marked).into();
        let matches = Simulator::with_size(cosmic::iced::Settings::default(), SIZE, element)
            .snapshot(&cosmic::Theme::dark())
            .expect("the editor renders")
            .matches_image(&plain_image)
            .expect("the snapshot is compared");
        assert!(
            !matches,
            "{name}: the marked text looks different from plain text"
        );
    }
}

/// What an editor that follows links publishes.
#[derive(Debug, Clone, PartialEq)]
enum Published {
    Edit(Action),
    Follow(Position),
}

/// What one click at `point` publishes, with `modifiers` held, in an editor
/// that follows links. The caret starts at the top of the document.
fn click_with(document: &Document, point: Point, modifiers: Modifiers) -> Vec<Published> {
    let element: Element<'_, Published> = live_preview(document)
        .on_action(Published::Edit)
        .on_follow(Published::Follow)
        .into();
    let mut ui = Simulator::with_size(cosmic::iced::Settings::default(), SIZE, element);
    ui.simulate([Event::Keyboard(keyboard::Event::ModifiersChanged(
        modifiers,
    ))]);
    ui.point_at(point);
    ui.simulate(simulator::click());
    ui.into_messages().collect()
}

#[test]
fn a_click_on_a_rendered_link_follows_it() {
    // Line 1 is away from the caret, so it shows "Plan here".
    let document = Document::new("first\n[[Plan]] here");
    assert_eq!(
        click_with(&document, Point::new(20.0, row(1)), Modifiers::empty()),
        [Published::Follow(Position::new(1, 2))]
    );
    // Past the link's end the click places the caret.
    assert!(matches!(
        click_with(&document, Point::new(700.0, row(1)), Modifiers::empty())[..],
        [Published::Edit(Action::MoveTo { .. })]
    ));
}

#[test]
fn a_click_on_a_link_to_a_heading_follows_it() {
    // A heading of another note, then one of the note itself.
    let document = Document::new("first\n[[Plan#Next steps]] here\n[[#Later]] too");
    assert_eq!(
        click_with(&document, Point::new(20.0, row(1)), Modifiers::empty()),
        [Published::Follow(Position::new(1, 2))]
    );
    assert_eq!(
        click_with(&document, Point::new(20.0, row(2)), Modifiers::empty()),
        [Published::Follow(Position::new(2, 2))]
    );
}

#[test]
fn a_click_on_a_link_to_a_web_page_or_a_mail_address_follows_it() {
    let document =
        Document::new("first\n[the site](https://example.org) here\n<someone@example.org>");
    assert_eq!(
        click_with(&document, Point::new(20.0, row(1)), Modifiers::empty()),
        [Published::Follow(Position::new(1, 1))]
    );
    assert!(matches!(
        click_with(&document, Point::new(20.0, row(2)), Modifiers::empty())[..],
        [Published::Follow(Position { line: 2, .. })]
    ));
}

#[test]
fn on_the_carets_line_a_click_edits_and_a_ctrl_click_follows() {
    let document = Document::new("[[Plan]] here");
    assert!(matches!(
        click_with(&document, Point::new(20.0, row(0)), Modifiers::empty())[..],
        [Published::Edit(Action::MoveTo { .. })]
    ));
    assert_eq!(
        // Ctrl, or Cmd on macOS.
        click_with(&document, Point::new(20.0, row(0)), Modifiers::COMMAND),
        [Published::Follow(Position::new(0, 0))]
    );
}

#[test]
fn an_editor_that_does_not_follow_links_places_the_caret_on_them() {
    let document = Document::new("first\n[[Plan]] here");
    let mut ui = editor(&document);
    ui.point_at(Point::new(20.0, row(1)));
    ui.simulate(simulator::click());
    assert!(matches!(
        ui.into_messages().collect::<Vec<_>>()[..],
        [Action::MoveTo { .. }]
    ));
}

#[test]
fn a_covered_editor_leaves_keys_and_the_input_method_and_keeps_its_focus() {
    let mut window = Window::new(Document::new("one\ntwo"));
    let down = || [press(Named::ArrowDown, Modifiers::empty())];
    window.is_covered = true;
    assert_eq!(window.events(Point::ORIGIN, down()), []);
    assert!(matches!(window.input_method(), InputMethod::Disabled));
    window.is_covered = false;
    assert_eq!(window.events(Point::ORIGIN, down()).len(), 1);
    assert!(matches!(window.input_method(), InputMethod::Enabled { .. }));
}

#[test]
fn an_editor_without_the_keyboard_draws_no_caret_takes_no_key_and_tells_a_press() {
    let document = Document::new("one\ntwo");
    let beside = || -> Element<'_, Action> {
        live_preview(&document)
            .on_action(|action| action)
            .without_keyboard()
            .into()
    };

    // The caret is all that tells the two pictures apart.
    let with_caret = render(&document, "with-the-keyboard");
    let matches = Simulator::with_size(cosmic::iced::Settings::default(), SIZE, beside())
        .snapshot(&cosmic::Theme::dark())
        .expect("the editor renders")
        .matches_image(&with_caret)
        .expect("the snapshot is compared");
    assert!(!matches, "an editor without the keyboard shows no caret");

    let mut ui = Simulator::with_size(cosmic::iced::Settings::default(), SIZE, beside());
    ui.simulate([press(Named::ArrowDown, Modifiers::empty())]);
    assert_eq!(ui.into_messages().count(), 0);

    let mut ui = Simulator::with_size(cosmic::iced::Settings::default(), SIZE, beside());
    ui.point_at(Point::new(20.0, row(1)));
    ui.simulate(simulator::click());
    assert!(matches!(
        ui.into_messages().collect::<Vec<_>>()[..],
        [Action::MoveTo { .. }]
    ));
}

/// What an editor showing suggestions publishes.
#[derive(Debug, Clone, PartialEq)]
enum Suggested {
    Edit(Action),
    Suggestion(SuggestionEvent),
}

/// Three suggestions, the last with a detail.
fn three() -> Vec<Suggestion> {
    ["Plan", "Roadmap", "Ideas"]
        .into_iter()
        .map(|label| Suggestion {
            label: label.to_owned(),
            detail: (label == "Ideas").then(|| "projects/Pothi".to_owned()),
        })
        .collect()
}

/// An editor over `document` showing `items` under its caret.
fn suggesting<'a>(
    document: &'a Document,
    items: &'a [Suggestion],
) -> Simulator<'a, Suggested, cosmic::Theme, cosmic::Renderer> {
    let element: Element<'_, Suggested> = live_preview(document)
        .on_action(Suggested::Edit)
        .shortcuts(&SHORTCUTS)
        .suggestions(items, Suggested::Suggestion)
        .into();
    Simulator::with_size(cosmic::iced::Settings::default(), SIZE, element)
}

#[test]
fn suggestions_take_their_keys_and_leave_the_rest_to_the_note() {
    let document = Document::new("x");
    let items = three();
    let mut ui = suggesting(&document, &items);
    ui.simulate([
        press(Named::ArrowDown, Modifiers::empty()),
        press(Named::ArrowDown, Modifiers::empty()),
        press(Named::Enter, Modifiers::empty()),
        press(Named::ArrowUp, Modifiers::empty()),
        press(Named::Tab, Modifiers::empty()),
    ]);
    ui.typewrite("y");
    ui.simulate([press(Named::Escape, Modifiers::empty())]);
    // Escape went to the list, so the editor keeps its focus and types.
    ui.typewrite("z");
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        [
            Suggested::Suggestion(SuggestionEvent::Picked(2)),
            Suggested::Suggestion(SuggestionEvent::Picked(1)),
            Suggested::Edit(Action::Insert("y".to_owned())),
            Suggested::Suggestion(SuggestionEvent::Dismissed),
            Suggested::Edit(Action::Insert("z".to_owned())),
        ]
    );
}

#[test]
fn shortcuts_and_other_keys_still_edit_while_suggestions_show() {
    let document = Document::new("x");
    let items = three();
    let mut ui = suggesting(&document, &items);
    ui.simulate([
        press(letter("a"), Modifiers::CTRL),
        press(Named::ArrowLeft, Modifiers::empty()),
    ]);
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        [
            Suggested::Edit(Action::SelectAll),
            Suggested::Edit(moved(Motion::Left, false)),
        ]
    );
}

#[test]
fn the_pointer_selects_a_suggestion_and_a_click_picks_it() {
    // The caret's row is y = 16 to 40, so the list starts 4 px below it, at
    // y = 44, with 4 px of padding and 32 px rows: row 1 spans y = 80 to 112.
    let document = Document::new("x");
    let items = three();
    let mut ui = suggesting(&document, &items);
    let over_second = Point::new(60.0, 96.0);
    ui.point_at(over_second);
    ui.simulate([
        Event::Mouse(mouse::Event::CursorMoved {
            position: over_second,
        }),
        press(Named::Enter, Modifiers::empty()),
    ]);
    ui.simulate(simulator::click());
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        [
            Suggested::Suggestion(SuggestionEvent::Picked(1)),
            Suggested::Suggestion(SuggestionEvent::Picked(1)),
        ]
    );
}

#[test]
fn a_click_beside_the_list_reaches_the_note() {
    let document = Document::new("x\nsecond");
    let items = three();
    let mut ui = suggesting(&document, &items);
    ui.point_at(Point::new(600.0, row(1)));
    ui.simulate(simulator::click());
    assert!(matches!(
        ui.into_messages().collect::<Vec<_>>()[..],
        [Suggested::Edit(Action::MoveTo { .. })]
    ));
}

#[test]
fn no_suggestions_or_a_covered_editor_leave_every_key_to_the_note() {
    let document = Document::new("x");
    let mut ui = suggesting(&document, &[]);
    ui.simulate([press(Named::Enter, Modifiers::empty())]);
    assert!(matches!(
        ui.into_messages().collect::<Vec<_>>()[..],
        [Suggested::Edit(Action::Enter)]
    ));
    let items = three();
    let element: Element<'_, Suggested> = live_preview(&document)
        .on_action(Suggested::Edit)
        .suggestions(&items, Suggested::Suggestion)
        .covered(true)
        .into();
    let mut ui = Simulator::with_size(cosmic::iced::Settings::default(), SIZE, element);
    ui.simulate([press(Named::Enter, Modifiers::empty())]);
    assert_eq!(ui.into_messages().count(), 0);
}

#[test]
fn shown_suggestions_are_drawn_over_the_note() {
    let document = Document::new("x");
    let plain = render(&document, "without-suggestions");
    let items = three();
    let element: Element<'_, Suggested> = live_preview(&document)
        .suggestions(&items, Suggested::Suggestion)
        .into();
    let matches = Simulator::with_size(cosmic::iced::Settings::default(), SIZE, element)
        .snapshot(&cosmic::Theme::dark())
        .expect("the editor renders")
        .matches_image(&plain)
        .expect("the snapshot is compared");
    assert!(!matches, "the list shows over the note");
}

/// The pointer's shape over `point` in an editor that follows links, with
/// `modifiers` held. The caret starts at the top of the document.
fn pointer_over(document: &Document, point: Point, modifiers: Modifiers) -> mouse::Interaction {
    let mut renderer = headless_renderer();
    let element: Element<'_, Published> = live_preview(document)
        .on_action(Published::Edit)
        .on_follow(Published::Follow)
        .into();
    let mut ui = UserInterface::build(
        element,
        SIZE,
        user_interface::Cache::default(),
        &mut renderer,
    );
    let mut messages = Vec::new();
    let (state, _) = ui.update(
        &[
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)),
            Event::Mouse(mouse::Event::CursorMoved { position: point }),
        ],
        mouse::Cursor::Available(point),
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    match state {
        user_interface::State::Updated {
            mouse_interaction, ..
        } => mouse_interaction,
        user_interface::State::Outdated => panic!("the editor publishes nothing on a move"),
    }
}

#[test]
fn the_pointer_is_a_hand_exactly_where_a_click_follows_a_link() {
    // Line 1 is away from the caret, so its link renders as "Plan".
    let document = Document::new("[[Plan]] here\n[[Plan]] there");
    let on_rendered_link = Point::new(20.0, row(1));
    let on_carets_link = Point::new(20.0, row(0));
    assert_eq!(
        pointer_over(&document, on_rendered_link, Modifiers::empty()),
        mouse::Interaction::Pointer
    );
    assert_eq!(
        pointer_over(&document, on_carets_link, Modifiers::empty()),
        mouse::Interaction::Text
    );
    assert_eq!(
        pointer_over(&document, on_carets_link, Modifiers::COMMAND),
        mouse::Interaction::Pointer
    );
    assert_eq!(
        pointer_over(&document, Point::new(700.0, row(1)), Modifiers::empty()),
        mouse::Interaction::Text
    );
    assert_eq!(
        pointer_over(&document, Point::new(20.0, row(10)), Modifiers::empty()),
        mouse::Interaction::Text
    );
}

#[test]
fn an_editor_that_does_not_follow_links_keeps_the_text_pointer_on_them() {
    let document = Document::new("first\n[[Plan]] here");
    let mut renderer = headless_renderer();
    let element: Element<'_, Action> = live_preview(&document).on_action(|action| action).into();
    let mut ui = UserInterface::build(
        element,
        SIZE,
        user_interface::Cache::default(),
        &mut renderer,
    );
    let point = Point::new(20.0, row(1));
    let (state, _) = ui.update(
        &[Event::Mouse(mouse::Event::CursorMoved { position: point })],
        mouse::Cursor::Available(point),
        &mut renderer,
        &mut clipboard::Null,
        &mut Vec::new(),
    );
    assert!(matches!(
        state,
        user_interface::State::Updated {
            mouse_interaction: mouse::Interaction::Text,
            ..
        }
    ));
}

/// A key press carrying `text`, the text the keyboard layout types for it.
fn press_typing(key: impl Into<Key>, modifiers: Modifiers, text: &str) -> Event {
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
        text: Some(text.into()),
    })
}

#[test]
fn a_chord_bound_to_an_app_command_reaches_the_app_untouched() {
    let document = Document::new("text");
    let mut ui = editor(&document);
    let statuses = ui.simulate([
        press(Key::Named(Named::ArrowLeft), Modifiers::ALT),
        press(Key::Named(Named::ArrowLeft), Modifiers::empty()),
    ]);
    assert_eq!(statuses, [event::Status::Ignored, event::Status::Captured]);
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        [moved(Motion::Left, false)]
    );
}

#[test]
fn editing_chords_run_the_commands_the_keymap_binds() {
    let document = Document::new("some text");
    let ctrl = Modifiers::CTRL;
    let ctrl_shift = Modifiers::CTRL | Modifiers::SHIFT;
    assert_eq!(
        actions(
            &document,
            [
                press(Key::Named(Named::Backspace), ctrl),
                press(Key::Named(Named::Delete), ctrl),
                press(Key::Named(Named::ArrowLeft), ctrl),
                press(Key::Named(Named::ArrowRight), ctrl_shift),
                press(Key::Named(Named::Home), ctrl),
                press(Key::Named(Named::End), ctrl_shift),
            ]
        ),
        [
            Action::DeleteWordBackward,
            Action::DeleteWordForward,
            moved(Motion::WordLeft, false),
            moved(Motion::WordRight, true),
            moved(Motion::DocumentStart, false),
            moved(Motion::DocumentEnd, true),
        ]
    );
}

#[test]
fn an_unbound_chord_types_only_where_layouts_type_with_its_keys() {
    let document = Document::new("");
    assert_eq!(
        actions(
            &document,
            [
                // Option on macOS and AltGr reported as Ctrl+Alt on Windows.
                press_typing(letter("e"), Modifiers::ALT, "\u{e9}"),
                press_typing(letter("q"), Modifiers::CTRL | Modifiers::ALT, "@"),
                // Ctrl alone and Super never type.
                press_typing(letter("9"), Modifiers::CTRL, "9"),
                press_typing(letter("a"), Modifiers::LOGO, "a"),
                press_typing(letter("j"), Modifiers::CTRL, "\n"),
            ]
        ),
        [Action::Insert("\u{e9}".into()), Action::Insert("@".into())]
    );
}

#[test]
fn an_editor_without_shortcuts_runs_no_commands_from_the_keyboard() {
    let document = Document::new("some text");
    let element: Element<'_, Action> = live_preview(&document).on_action(|action| action).into();
    let mut ui = Simulator::with_size(cosmic::iced::Settings::default(), SIZE, element);
    ui.simulate([
        press(letter("z"), Modifiers::CTRL),
        press(Key::Named(Named::Backspace), Modifiers::CTRL),
    ]);
    ui.typewrite("x");
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        [Action::Insert("x".into())]
    );
}

/// What an editor taking a link dragged from the app's tree publishes.
#[derive(Debug, Clone, PartialEq)]
enum Dragged {
    Edit(Action),
    Dropped(Position),
}

/// An editor over `document` while the app drags a link toward it.
fn taking_a_link(document: &Document) -> Simulator<'_, Dragged, cosmic::Theme, cosmic::Renderer> {
    let element: Element<'_, Dragged> = live_preview(document)
        .on_action(Dragged::Edit)
        .on_link_drop(Dragged::Dropped)
        .into();
    Simulator::with_size(cosmic::iced::Settings::default(), SIZE, element)
}

/// The pointer moving to `point` and the left button released there, as at
/// the end of a drag that started outside the editor.
fn release_at(ui: &mut Simulator<'_, Dragged, cosmic::Theme, cosmic::Renderer>, point: Point) {
    ui.point_at(point);
    ui.simulate([
        Event::Mouse(mouse::Event::CursorMoved { position: point }),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
    ]);
}

#[test]
fn a_dragged_link_lands_where_the_button_is_released() {
    let document = Document::new("first\nsecond");
    let mut ui = taking_a_link(&document);
    release_at(&mut ui, Point::new(700.0, row(1)));
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        [Dragged::Dropped(Position::new(1, 6))]
    );
    let mut ui = taking_a_link(&document);
    release_at(&mut ui, Point::new(17.0, row(0)));
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        [Dragged::Dropped(Position::new(0, 0))]
    );
}

#[test]
fn a_dragged_link_moving_over_the_editor_or_released_outside_publishes_nothing() {
    let document = Document::new("first\nsecond");
    let mut ui = taking_a_link(&document);
    let over = Point::new(40.0, row(1));
    ui.point_at(over);
    ui.simulate([Event::Mouse(mouse::Event::CursorMoved { position: over })]);
    release_at(&mut ui, Point::new(900.0, 700.0));
    assert_eq!(ui.into_messages().count(), 0);
}

#[test]
fn after_a_drop_the_editor_takes_the_keyboard() {
    let document = Document::new("first");
    let element: Element<'_, Dragged> = live_preview(&document)
        .on_action(Dragged::Edit)
        .on_link_drop(Dragged::Dropped)
        .shortcuts(&SHORTCUTS)
        .into();
    let mut ui = Simulator::with_size(cosmic::iced::Settings::default(), SIZE, element);
    release_at(&mut ui, Point::new(700.0, row(0)));
    ui.simulate([press(Named::Enter, Modifiers::empty())]);
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        [
            Dragged::Dropped(Position::new(0, 5)),
            Dragged::Edit(Action::Enter)
        ]
    );
}

#[test]
fn the_pointer_shows_a_copy_while_a_link_is_dragged_over_the_editor() {
    let document = Document::new("first\n[[Plan]] here");
    let mut renderer = headless_renderer();
    let element: Element<'_, Dragged> = live_preview(&document)
        .on_action(Dragged::Edit)
        .on_link_drop(Dragged::Dropped)
        .into();
    let mut ui = UserInterface::build(
        element,
        SIZE,
        user_interface::Cache::default(),
        &mut renderer,
    );
    // Over a rendered link, where a click would follow it.
    let point = Point::new(20.0, row(1));
    let (state, _) = ui.update(
        &[Event::Mouse(mouse::Event::CursorMoved { position: point })],
        mouse::Cursor::Available(point),
        &mut renderer,
        &mut clipboard::Null,
        &mut Vec::new(),
    );
    assert!(matches!(
        state,
        user_interface::State::Updated {
            mouse_interaction: mouse::Interaction::Copy,
            ..
        }
    ));
}

#[test]
fn a_mark_shows_where_a_dragged_link_would_land() {
    let document = Document::new("first\nsecond");
    let plain = render(&document, "without-drop-mark");
    let mut ui = taking_a_link(&document);
    let over = Point::new(40.0, row(1));
    ui.point_at(over);
    ui.simulate([Event::Mouse(mouse::Event::CursorMoved { position: over })]);
    let matches = ui
        .snapshot(&cosmic::Theme::dark())
        .expect("the editor renders")
        .matches_image(&plain)
        .expect("the snapshot is compared");
    assert!(!matches, "the mark shows where the link would land");
}

#[test]
fn a_code_block_is_shaded_labelled_and_coloured_by_its_language() {
    let rust = Document::new("text\n```rust\nlet x = 1; // c\n```\nmore");
    let rust_image = render(&rust, "code-rust");
    for other in [
        "text\n```\nlet x = 1; // c\n```\nmore",
        "text\n\nlet x = 1; // c\n\nmore",
    ] {
        let document = Document::new(other);
        let element: Element<'_, Action> = live_preview(&document).into();
        let matches = Simulator::with_size(cosmic::iced::Settings::default(), SIZE, element)
            .snapshot(&cosmic::Theme::dark())
            .expect("the editor renders")
            .matches_image(&rust_image)
            .expect("the snapshot is compared");
        assert!(!matches, "{other:?} looks the same as a Rust block");
    }
}

#[test]
fn tab_shift_tab_and_ctrl_enter_run_the_list_commands() {
    let document = Document::new("- a\n- b");
    assert_eq!(
        actions(
            &document,
            [
                press(Key::Named(keyboard::key::Named::Tab), Modifiers::empty()),
                press(Key::Named(keyboard::key::Named::Tab), Modifiers::SHIFT),
                press(Key::Named(keyboard::key::Named::Enter), Modifiers::CTRL),
            ]
        ),
        [
            Action::Indent,
            Action::Outdent,
            Action::ToggleTask { line: 0 }
        ]
    );
}

#[test]
fn ctrl_with_a_letter_or_a_digit_runs_the_formatting_commands() {
    let document = Document::new("some text");
    let ctrl = |key: &str| press(letter(key), Modifiers::CTRL);
    assert_eq!(
        actions(
            &document,
            [
                ctrl("b"),
                ctrl("i"),
                ctrl("e"),
                ctrl("k"),
                ctrl("1"),
                ctrl("6")
            ]
        ),
        [
            Action::Format(Formatting::Markup(Markup::Strong)),
            Action::Format(Formatting::Markup(Markup::Emphasis)),
            Action::Format(Formatting::Markup(Markup::Code)),
            Action::Format(Formatting::Link),
            Action::Format(Formatting::Heading(HeadingLevel::ALL[0])),
            Action::Format(Formatting::Heading(HeadingLevel::ALL[5])),
        ]
    );
}

#[test]
fn a_click_on_a_drawn_checkbox_ticks_its_task_and_leaves_the_caret() {
    // Line 1 is away from the caret, so it shows its checkbox at the
    // start of the text area.
    let document = Document::new("first\n- [ ] task");
    assert_eq!(
        click_with(&document, Point::new(24.0, row(1)), Modifiers::empty()),
        [Published::Edit(Action::ToggleTask { line: 1 })]
    );
    assert!(matches!(
        click_with(&document, Point::new(200.0, row(1)), Modifiers::empty())[..],
        [Published::Edit(Action::MoveTo { .. })]
    ));
    // On the caret's line the checkbox shows as source, `[ ]`, and a click
    // places the caret.
    assert!(matches!(
        click_with(
            &Document::new("- [ ] task"),
            Point::new(24.0, row(0)),
            Modifiers::empty()
        )[..],
        [Published::Edit(Action::MoveTo { .. })]
    ));
}

#[test]
fn the_pointer_is_a_hand_over_a_drawn_checkbox() {
    let document = Document::new("first\n- [x] task");
    assert_eq!(
        pointer_over(&document, Point::new(24.0, row(1)), Modifiers::empty()),
        mouse::Interaction::Pointer
    );
    assert_eq!(
        pointer_over(&document, Point::new(200.0, row(1)), Modifiers::empty()),
        mouse::Interaction::Text
    );
}

#[test]
fn checkboxes_and_bullets_draw_their_marks() {
    let open = render(&Document::new("first\n- [ ] task"), "task-open");
    for other in ["first\n- [x] task", "first\n  task", "first\n- task"] {
        let document = Document::new(other);
        let element: Element<'_, Action> = live_preview(&document).into();
        let matches = Simulator::with_size(cosmic::iced::Settings::default(), SIZE, element)
            .snapshot(&cosmic::Theme::dark())
            .expect("the editor renders")
            .matches_image(&open)
            .expect("the snapshot is compared");
        assert!(!matches, "{other:?} looks the same as an open task");
    }
}

/// A 200 by 100 white image, as the app hands decoded images in.
fn white_image() -> EmbedImage {
    EmbedImage {
        handle: image::Handle::from_rgba(200, 100, vec![255_u8; 200 * 100 * 4]),
        width: 200,
        height: 100,
    }
}

/// An editable editor over `document` showing every embed as `view`.
fn editor_showing<'a>(document: &'a Document, view: &'a EmbedView) -> Editor<'a> {
    let element: Element<'_, Action> = live_preview(document)
        .on_action(|action| action)
        .embeds(move |_| view.clone())
        .into();
    Simulator::with_size(cosmic::iced::Settings::default(), SIZE, element)
}

#[test]
fn an_image_shows_under_its_line_and_a_click_on_it_lands_on_that_line() {
    // Line 1 renders away from the caret: only its image, 100 px tall from
    // y = 40, so y = 90 is on the image, where plain text would have been
    // below the last line.
    let document = Document::new("start\n![[a.png]]\nafter");
    let image = EmbedView::Image(white_image());
    for (view, expected) in [
        (&image, moved_to(1, 10, false)),
        (&EmbedView::Pending, moved_to(2, 5, false)),
    ] {
        let mut ui = editor_showing(&document, view);
        ui.point_at(Point::new(700.0, 90.0));
        ui.simulate(simulator::click());
        assert_eq!(
            ui.into_messages().collect::<Vec<_>>(),
            [expected],
            "{view:?}"
        );
    }
    // Under the image is the next line.
    let mut ui = editor_showing(&document, &image);
    ui.point_at(Point::new(700.0, 152.0));
    ui.simulate(simulator::click());
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        [moved_to(2, 5, false)]
    );
}

#[test]
fn an_embedded_note_shows_under_its_line_and_is_drawn() {
    // Line 1 renders away from the caret: only the embedded note, three
    // lines of it from y = 40. A click on it lands on its own line, as on
    // an image, and the line after it starts under the three lines.
    let document = Document::new("start\n![[guide]]\nafter");
    let note = EmbedView::Note(std::sync::Arc::from(
        "# Guide\n- [ ] a task\n> [!tip] a callout",
    ));
    let mut ui = editor_showing(&document, &note);
    ui.point_at(Point::new(700.0, 90.0));
    ui.simulate(simulator::click());
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        [moved_to(1, 10, false)]
    );
    // With no embed there, the same point is below the note's last line.
    let mut ui = editor_showing(&document, &EmbedView::Pending);
    ui.point_at(Point::new(700.0, 90.0));
    ui.simulate(simulator::click());
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        [moved_to(2, 5, false)]
    );

    // Its text and its bar are drawn: the picture differs from the one
    // with nothing embedded.
    let directory = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("live_preview");
    let path = directory.join("no-embedded-note");
    if let Ok(entries) = std::fs::read_dir(&directory) {
        for entry in entries.flatten() {
            if entry
                .file_name()
                .to_string_lossy()
                .starts_with("no-embedded-note")
            {
                std::fs::remove_file(entry.path()).expect("stale snapshot removable");
            }
        }
    }
    assert!(
        editor_showing(&document, &EmbedView::Pending)
            .snapshot(&cosmic::Theme::dark())
            .expect("the editor renders")
            .matches_image(&path)
            .expect("the snapshot is written")
    );
    assert!(
        !editor_showing(&document, &note)
            .snapshot(&cosmic::Theme::dark())
            .expect("the editor renders")
            .matches_image(&path)
            .expect("the snapshot is compared"),
        "an embedded note leaves its mark on the picture"
    );
}

#[test]
fn a_shown_image_is_drawn_and_a_pending_one_is_not() {
    let document = Document::new("start\n![[a.png]]");
    let directory = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("live_preview");
    let path = directory.join("pending-image");
    if let Ok(entries) = std::fs::read_dir(&directory) {
        for entry in entries.flatten() {
            if entry
                .file_name()
                .to_string_lossy()
                .starts_with("pending-image")
            {
                std::fs::remove_file(entry.path()).expect("stale snapshot removable");
            }
        }
    }
    let pending = EmbedView::Pending;
    assert!(
        editor_showing(&document, &pending)
            .snapshot(&cosmic::Theme::dark())
            .expect("the editor renders")
            .matches_image(&path)
            .expect("the snapshot is written")
    );
    let image = EmbedView::Image(white_image());
    let matches = editor_showing(&document, &image)
        .snapshot(&cosmic::Theme::dark())
        .expect("the editor renders")
        .matches_image(&path)
        .expect("the snapshot is compared");
    assert!(!matches, "a shown image changes what is drawn");
}

/// The left button pressed and released at `point`; returns what the
/// editor over `document` published.
fn click_at(document: &Document, point: Point) -> Vec<Action> {
    let mut ui = editor(document);
    ui.point_at(point);
    ui.simulate(simulator::click());
    ui.into_messages().collect()
}

/// A point in the margin left of the text, level with the first row of
/// a heading on the note's first line.
const FIRST_LINES_ARROW: Point = Point::new(8.0, 28.0);

#[test]
fn a_click_on_a_headings_arrow_folds_its_section() {
    let document = Document::new("# One\nalpha\n# Two\nbeta");
    assert_eq!(
        click_at(&document, FIRST_LINES_ARROW),
        [Action::ToggleFold { line: 0 }]
    );
    // The same click on a folded heading asks to show it again.
    let mut folded = document.clone();
    folded.perform(Action::ToggleFold { line: 0 });
    assert_eq!(
        click_at(&folded, FIRST_LINES_ARROW),
        [Action::ToggleFold { line: 0 }]
    );
    // Right of the margin the click is in the text.
    assert_eq!(
        click_at(&document, Point::new(17.0, 28.0)),
        [moved_to(0, 0, false)]
    );
}

#[test]
fn the_margin_beside_other_lines_places_the_caret() {
    // A line of text, and a heading with nothing under it.
    for note in ["alpha\n# One\nbeta", "# One"] {
        let document = Document::new(note);
        assert_eq!(
            click_at(&document, FIRST_LINES_ARROW),
            [moved_to(0, 0, false)],
            "in {note:?}"
        );
    }
}

#[test]
fn a_read_only_editor_folds_nothing() {
    let document = Document::new("# One\nalpha");
    let element: Element<'_, Action> = live_preview(&document).into();
    let mut ui = Simulator::with_size(cosmic::iced::Settings::default(), SIZE, element);
    ui.point_at(FIRST_LINES_ARROW);
    ui.simulate(simulator::click());
    assert_eq!(ui.into_messages().count(), 0);
}

#[test]
fn the_pointer_is_a_hand_over_a_fold_arrow() {
    let document = Document::new("# One\nalpha\nbeta");
    assert_eq!(
        pointer_over(&document, FIRST_LINES_ARROW, Modifiers::empty()),
        mouse::Interaction::Pointer
    );
    assert_eq!(
        pointer_over(&document, Point::new(100.0, 28.0), Modifiers::empty()),
        mouse::Interaction::Text
    );
    let plain = Document::new("alpha\nbeta");
    assert_eq!(
        pointer_over(&plain, FIRST_LINES_ARROW, Modifiers::empty()),
        mouse::Interaction::Text
    );
}

#[test]
fn up_and_down_step_over_a_folded_section() {
    let mut document = Document::new("# One\nalpha\nbeta\n# Two\nend");
    document.perform(Action::ToggleFold { line: 0 });
    // A rendered heading's first shown byte comes after its `# `.
    assert_eq!(
        actions(&document, [press(Named::ArrowDown, Modifiers::empty())]),
        [moved_to(3, 2, false)]
    );
    document.perform(moved_to(3, 0, false));
    assert_eq!(
        actions(&document, [press(Named::ArrowUp, Modifiers::empty())]),
        [moved_to(0, 2, false)]
    );
    // The folded lines are still there.
    assert_eq!(document.text(), "# One\nalpha\nbeta\n# Two\nend");
}

#[test]
fn a_section_folded_to_the_notes_end_takes_clicks_below_it_on_its_heading() {
    let mut document = Document::new("intro\n# One\nalpha\nbeta");
    document.perform(Action::ToggleFold { line: 1 });
    assert_eq!(
        click_at(&document, Point::new(700.0, 500.0)),
        [moved_to(1, 5, false)]
    );
    assert_eq!(
        actions(
            &document,
            [
                press(Named::ArrowDown, Modifiers::empty()),
                press(Named::PageDown, Modifiers::empty())
            ]
        )
        .first(),
        Some(&moved_to(1, 2, false)),
        "down from the intro reaches the heading, and nothing lies below it"
    );
}

#[test]
fn the_fold_shortcut_folds_the_section_the_caret_is_in() {
    let fold_key = || press(letter("["), Modifiers::CTRL | Modifiers::SHIFT);
    let mut document = Document::new("intro\n# One\nalpha\nbeta");
    assert_eq!(
        actions(&document, [fold_key()]),
        [],
        "above the first heading there is nothing to fold"
    );
    document.perform(moved_to(3, 2, false));
    assert_eq!(
        actions(&document, [fold_key()]),
        [Action::ToggleFold { line: 1 }]
    );
    document.perform(Action::ToggleFold { line: 1 });
    assert_eq!(document.head(), Position::new(1, 5));
    assert_eq!(
        actions(&document, [fold_key()]),
        [Action::ToggleFold { line: 1 }],
        "on the folded heading the same key shows the section"
    );
}

#[test]
fn a_folded_section_is_not_drawn_and_its_heading_is_marked() {
    let open = Document::new("# One\nalpha\nbeta\n# Two\nend");
    let open_image = render(&open, "fold-open");
    let renders_like = |document: &Document, image: &std::path::Path| {
        let element: Element<'_, Action> = live_preview(document).into();
        Simulator::with_size(cosmic::iced::Settings::default(), SIZE, element)
            .snapshot(&cosmic::Theme::dark())
            .expect("the editor renders")
            .matches_image(image)
            .expect("the snapshot is compared")
    };
    assert!(renders_like(&open, &open_image));
    let mut folded = open.clone();
    folded.perform(Action::ToggleFold { line: 0 });
    assert!(!renders_like(&folded, &open_image));
    let folded_image = render(&folded, "fold-folded");
    // The same headings with nothing between them draw no folded mark.
    let bare = Document::new("# One\n# Two\nend");
    assert!(!renders_like(&bare, &folded_image));
    // A heading with nothing under it has no arrow; an empty line under
    // it is a section, and brings one.
    let no_arrow = render(&Document::new("# One"), "fold-no-arrow");
    assert!(!renders_like(&Document::new("# One\n"), &no_arrow));
}

#[test]
fn folding_around_the_top_of_the_view_leaves_the_heading_there() {
    let body = "line\n".repeat(120);
    let mut window = Window::new(Document::new(&format!("# One\n{body}# Two\nend")));
    wheel(&mut window, -20.0);
    assert!(window.first_shown().line > 20, "scrolled into the section");
    window.document.perform(Action::ToggleFold { line: 0 });
    assert_eq!(window.first_shown().line, 0);
    // Scrolling down stops with the last shown line in view.
    wheel(&mut window, -200.0);
    assert_eq!(window.first_shown().line, 122);
    wheel(&mut window, 200.0);
    assert_eq!(window.first_shown().line, 0);
}

#[test]
fn scrolling_stops_at_the_heading_of_a_section_folded_to_the_end() {
    let body = "line\n".repeat(120);
    let mut window = Window::new(Document::new(&format!("intro\n# One\n{body}end")));
    window.document.perform(Action::ToggleFold { line: 1 });
    wheel(&mut window, -200.0);
    assert_eq!(window.first_shown().line, 1);
}

#[test]
fn a_line_the_app_asks_for_comes_to_the_top_once() {
    let body = "line\n".repeat(200);
    let mut window = Window::new(Document::new(&body));
    assert_eq!(window.first_shown().line, 0);
    window.reveal = Some(Reveal::new(&window.document, 120));
    assert_eq!(window.first_shown().line, 120);
    // The request stays with the app; the user scrolls away from it.
    wheel(&mut window, 10.0);
    let scrolled_to = window.first_shown().line;
    assert!(scrolled_to < 120, "the wheel moved the view up");
    assert_eq!(window.first_shown().line, scrolled_to);
    // The same line asked for again is a new request.
    window.reveal = Some(Reveal::new(&window.document, 120));
    assert_eq!(window.first_shown().line, 120);
}

#[test]
fn a_request_for_another_document_moves_nothing() {
    let body = "line\n".repeat(200);
    let other = Document::new(&body);
    let mut window = Window::new(Document::new(&body));
    window.reveal = Some(Reveal::new(&other, 120));
    assert_eq!(window.first_shown().line, 0);
    // Opened in the editor, that document shows the line asked for.
    window.document = other;
    assert_eq!(window.first_shown().line, 120);
}

#[test]
fn a_line_asked_for_gives_the_editor_the_keyboard() {
    let mut window = Window::new(Document::new("one\ntwo"));
    // A click elsewhere, as on the outline's row, takes the focus away.
    window.events(
        Point::new(SIZE.width + 50.0, SIZE.height + 50.0),
        simulator::click(),
    );
    assert_eq!(window.input_method(), InputMethod::Disabled);
    window.reveal = Some(Reveal::new(&window.document, 1));
    assert!(matches!(window.input_method(), InputMethod::Enabled { .. }));
}

#[test]
fn a_folded_line_asked_for_shows_the_heading_it_is_under() {
    let body = "line\n".repeat(120);
    let mut window = Window::new(Document::new(&format!(
        "intro\n{body}# One\n{body}# Two\nend"
    )));
    window.document.perform(Action::ToggleFold { line: 121 });
    window.reveal = Some(Reveal::new(&window.document, 180));
    assert_eq!(window.first_shown().line, 121);
}

/// A note with a table on lines 2 to 4, under a line of text and a blank
/// line.
const TABLE: &str = "intro\n\n| Name | Age |\n|---|---|\n| Asha | 31 |\n\nafter";

/// The vertical middles of the first rows of a grid whose header is on
/// line `line` under plain lines: the header, and the two rows under it.
/// A header takes its row of text, 4 pixels above and below it and a rule
/// on each side; a row under it takes one rule less.
fn grid_rows(line: u16) -> [f32; 3] {
    let top = 16.0 + 24.0 * f32::from(line);
    [top + 17.0, top + 34.0 + 16.0, top + 34.0 + 33.0 + 16.0]
}

/// Where a click at `point` puts the caret.
fn clicked(document: &Document, point: Point) -> Position {
    let mut ui = editor(document);
    ui.point_at(point);
    ui.simulate(simulator::click());
    match ui.into_messages().next() {
        Some(Action::MoveTo { position, .. }) => position,
        other => panic!("a click moves the caret, got {other:?}"),
    }
}

/// `document` with the caret moved to `line` and `byte`.
fn with_caret(mut document: Document, line: usize, byte: usize) -> Document {
    document.perform(Action::MoveTo {
        position: Position::new(line, byte),
        select: false,
    });
    document
}

#[test]
fn a_click_in_a_cell_of_a_grid_lands_in_that_cells_text() {
    let document = Document::new(TABLE);
    let [header, body, _] = grid_rows(2);
    // The first cell's text starts past the grid's rule and the cell's
    // padding; the last cell's ends before its closing pipe.
    assert_eq!(
        clicked(&document, Point::new(28.0, header)),
        Position::new(2, 2)
    );
    assert_eq!(
        clicked(&document, Point::new(700.0, header)),
        Position::new(2, 12)
    );
    assert_eq!(
        clicked(&document, Point::new(17.0, body)),
        Position::new(4, 2)
    );
    assert_eq!(
        clicked(&document, Point::new(700.0, body)),
        Position::new(4, 11)
    );
    // The `|---|` row takes no room: under the last row come the blank
    // line and the text after the table.
    let after = 16.0 + 48.0 + 34.0 + 33.0 + 24.0 + 12.0;
    assert_eq!(
        clicked(&document, Point::new(700.0, after)),
        Position::new(6, 5)
    );
}

#[test]
fn a_grid_stays_drawn_with_the_caret_in_a_cell() {
    let [header, ..] = grid_rows(2);
    let mut window = Window::new(with_caret(Document::new(TABLE), 4, 3));
    // Clicks land as in a grid: the header's first cell, past its pipe.
    assert_eq!(
        clicked_in(&mut window, Point::new(28.0, header)),
        Position::new(2, 2)
    );
    // The caret is drawn in its cell: in the row under the header, past
    // the grid's rule, the cell's padding and one letter.
    let caret = window.caret();
    assert!(
        (caret.y - (16.0 + 48.0 + 34.0 + 4.0)).abs() < 0.5,
        "{caret:?}"
    );
    assert!(
        caret.x > 16.0 + 11.0 + 4.0 && caret.x < 16.0 + 11.0 + 20.0,
        "{caret:?}"
    );
    // A selection inside one cell keeps the grid too.
    window.document.perform(Action::MoveTo {
        position: Position::new(4, 6),
        select: true,
    });
    assert_eq!(
        clicked_in(&mut window, Point::new(28.0, header)),
        Position::new(2, 2)
    );
}

#[test]
fn a_table_shows_its_source_while_a_selection_reaches_beyond_it() {
    // As source every row is a line of text, the `|---|` row too, and a
    // click at a line's start lands before its first pipe.
    let mut document = with_caret(Document::new(TABLE), 4, 3);
    document.perform(Action::MoveTo {
        position: Position::new(6, 2),
        select: true,
    });
    assert_eq!(
        clicked(&document, Point::new(17.0, row(2))),
        Position::new(2, 0)
    );
    assert_eq!(
        clicked(&document, Point::new(700.0, row(3))),
        Position::new(3, 9)
    );
    // A selection that reaches the table's first row from above does the
    // same for all of its rows.
    let mut document = Document::new(TABLE);
    document.perform(Action::MoveTo {
        position: Position::new(2, 1),
        select: true,
    });
    assert_eq!(
        clicked(&document, Point::new(700.0, row(4))),
        Position::new(4, 13)
    );
    // So does a caret an edit left on the `|---|` row, where a table
    // typed by hand is finished.
    let mut typed = Document::new("| a | b |\n\nafter");
    typed.perform(Action::MoveTo {
        position: Position::new(1, 0),
        select: false,
    });
    typed.perform(Action::Insert("|-|-".into()));
    assert_eq!(
        clicked(&typed, Point::new(700.0, row(0))),
        Position::new(0, 9)
    );
}

#[test]
fn whole_cells_selected_stay_a_grid_and_are_shaded() {
    let caret = with_caret(Document::new(TABLE), 4, 3);
    let mut cells = caret.clone();
    cells.perform(Action::MoveTo {
        position: Position::new(2, 9),
        select: true,
    });
    // Still a grid: a click at a row's left lands in its first cell's
    // text, past the pipe a line of source would start with.
    let [header, body, _] = grid_rows(2);
    assert_eq!(
        clicked(&cells, Point::new(17.0, header)),
        Position::new(2, 2)
    );
    assert_eq!(clicked(&cells, Point::new(17.0, body)), Position::new(4, 2));
    // The cells taken are shaded, so the picture differs from the caret's.
    let caret_image = render(&caret, "cells-caret");
    let element: Element<'_, Action> = live_preview(&cells).into();
    let matches = Simulator::with_size(cosmic::iced::Settings::default(), SIZE, element)
        .snapshot(&cosmic::Theme::dark())
        .expect("the editor renders")
        .matches_image(&caret_image)
        .expect("the snapshot is compared");
    assert!(!matches, "selected cells look different from a caret");
    // Shift+Down from a cell draws the selection into the row below.
    let header_cell = with_caret(Document::new(TABLE), 2, 9);
    assert_eq!(
        actions(&header_cell, [press(Named::ArrowDown, Modifiers::SHIFT)]),
        [moved_to(4, 9, true)]
    );
}

/// A table of 24 columns under a line of text, far wider than the test
/// window: the header on line 2, one row on line 4.
fn wide_table() -> Document {
    let row = |name: &str| {
        let cells: Vec<String> = (0..24).map(|column| format!("{name}{column}")).collect();
        format!("| {} |", cells.join(" | "))
    };
    let rule = format!("|{}", "---|".repeat(24));
    Document::new(&format!(
        "intro\n\n{}\n{rule}\n{}\n\nafter",
        row("h"),
        row("c")
    ))
}

/// A turn of the wheel with the pointer at `point`: `x` lines sideways
/// and `y` lines up or down.
fn wheel_at(window: &mut Window, point: Point, x: f32, y: f32) {
    window.events(
        point,
        [Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Lines { x, y },
        })],
    );
}

#[test]
fn a_wide_table_scrolls_sideways_under_the_pointer() {
    let mut window = Window::new(wide_table());
    let [_, body, _] = grid_rows(2);
    let over_table = Point::new(400.0, body);
    let at_start = clicked_in(&mut window, over_table);
    assert_eq!(at_start.line, 4);

    // A sideways turn brings cells further along under the same point.
    wheel_at(&mut window, over_table, -2.0, 0.0);
    let scrolled = clicked_in(&mut window, over_table);
    assert_eq!(scrolled.line, 4);
    assert!(
        scrolled.byte > at_start.byte,
        "{at_start:?} then {scrolled:?}"
    );
    wheel_at(&mut window, over_table, 2.0, 0.0);
    assert_eq!(clicked_in(&mut window, over_table), at_start);

    // Away from the table a sideways turn does nothing.
    wheel_at(&mut window, Point::new(400.0, row(0)), -2.0, 0.0);
    assert_eq!(clicked_in(&mut window, over_table), at_start);

    // With Shift held, the wheel's own direction goes sideways over the
    // table, and the note stays where it is.
    let shift = |modifiers| Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers));
    window.events(over_table, [shift(Modifiers::SHIFT)]);
    wheel_at(&mut window, over_table, 0.0, -2.0);
    window.events(over_table, [shift(Modifiers::empty())]);
    assert_eq!(clicked_in(&mut window, over_table), scrolled);
    assert_eq!(window.first_shown(), Position::new(0, 0));

    // It stops at the table's last column, and comes back to its first.
    wheel_at(&mut window, over_table, -1000.0, 0.0);
    let at_end = clicked_in(&mut window, Point::new(770.0, body));
    let last_cell = window.document.line(4).rfind("c23").expect("the last cell");
    assert!(at_end.byte >= last_cell, "{at_end:?}");
    wheel_at(&mut window, over_table, 1000.0, 0.0);
    assert_eq!(clicked_in(&mut window, over_table), at_start);
}

#[test]
fn a_wide_tables_scroll_bar_is_dragged_and_clicked() {
    let mut window = Window::new(wide_table());
    let [_, body, _] = grid_rows(2);
    let over_table = Point::new(400.0, body);
    let at_start = clicked_in(&mut window, over_table);
    // The bar is the strip under the table's last row, 17 pixels under
    // the middle of that row.
    let bar = body + 22.0;
    let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
    let moved = |x: f32| {
        Event::Mouse(mouse::Event::CursorMoved {
            position: Point::new(x, bar),
        })
    };

    // A press on the thumb moves no caret, and the thumb follows the
    // pointer while it is held.
    let grabbed = Point::new(40.0, bar);
    assert_eq!(window.events(grabbed, [press.clone()]), []);
    assert_eq!(window.events(Point::new(140.0, bar), [moved(140.0)]), []);
    let dragged = clicked_at_rest(&mut window, over_table, &release);
    assert!(
        dragged.byte > at_start.byte,
        "{at_start:?} then {dragged:?}"
    );
    // Let go, the pointer moves without the table.
    window.events(Point::new(300.0, bar), [moved(300.0)]);
    assert_eq!(clicked_in(&mut window, over_table), dragged);

    // Dragged back past the bar's start, the table is at its first column.
    window.events(Point::new(140.0, bar), [press.clone()]);
    window.events(Point::new(-200.0, bar), [moved(-200.0)]);
    assert_eq!(clicked_at_rest(&mut window, over_table, &release), at_start);

    // A press beside the thumb brings the thumb there: at the bar's end,
    // the table's last column.
    assert_eq!(window.events(Point::new(780.0, bar), [press]), []);
    window.events(Point::new(780.0, bar), [release]);
    let at_end = clicked_in(&mut window, Point::new(770.0, body));
    let last_cell = window.document.line(4).rfind("c23").expect("the last cell");
    assert!(at_end.byte >= last_cell, "{at_end:?}");
}

/// Lets go of the mouse button in `window`, then tells where a click at
/// `point` puts the caret.
fn clicked_at_rest(window: &mut Window, point: Point, release: &Event) -> Position {
    window.events(point, [release.clone()]);
    clicked_in(window, point)
}

#[test]
fn a_table_that_fits_does_not_scroll_sideways() {
    let mut window = Window::new(Document::new(TABLE));
    let [_, body, _] = grid_rows(2);
    let over_table = Point::new(60.0, body);
    let before = clicked_in(&mut window, over_table);
    wheel_at(&mut window, over_table, -5.0, 0.0);
    assert_eq!(clicked_in(&mut window, over_table), before);
}

#[test]
fn a_caret_in_a_cell_out_of_view_scrolls_its_table_to_show_it() {
    let mut window = Window::new(with_caret(wide_table(), 4, 2));
    window.events(Point::ORIGIN, []);
    let at_first = window.caret();
    let in_view = |caret: cosmic::iced::Rectangle| caret.x >= 16.0 && caret.x <= SIZE.width - 16.0;
    assert!(in_view(at_first), "{at_first:?}");

    // The last cell is far right of the view.
    let last_cell = window.document.line(4).rfind("c23").expect("the last cell");
    window.document.perform(moved_to(4, last_cell + 3, false));
    let at_last = window.caret();
    assert!(in_view(at_last), "{at_last:?}");
    assert!(at_last.x > at_first.x);
    // The header scrolled with its row: a click on it at the same place
    // lands in the same column.
    let [header, _, _] = grid_rows(2);
    let clicked = clicked_in(&mut window, Point::new(at_last.x - 4.0, header));
    assert_eq!(clicked.line, 2);
    let last_header = window
        .document
        .line(2)
        .rfind("h23")
        .expect("the last header");
    assert!(clicked.byte >= last_header, "{clicked:?}");

    // Back in the first cell, the table is back where it started.
    window.document.perform(moved_to(4, 2, false));
    let back = window.caret();
    assert!(
        (back.x - at_first.x).abs() < 0.5,
        "{at_first:?} then {back:?}"
    );
}

#[test]
fn a_wide_table_scrolled_sideways_draws_other_cells() {
    let wide = wide_table();
    let start_image = render(&wide, "wide-table");
    let [_, body, _] = grid_rows(2);
    let element: Element<'_, Action> = live_preview(&wide).into();
    let mut ui = Simulator::with_size(cosmic::iced::Settings::default(), SIZE, element);
    ui.point_at(Point::new(400.0, body));
    ui.simulate([Event::Mouse(mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Lines { x: -8.0, y: 0.0 },
    })]);
    let scrolled = ui
        .snapshot(&cosmic::Theme::dark())
        .expect("the editor renders");
    let scrolled_image = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("live_preview")
        .join("wide-table-scrolled");
    assert!(
        !scrolled
            .matches_image(&start_image)
            .expect("the snapshot is compared"),
        "a table scrolled sideways shows other cells"
    );
    // Kept for looking at: the scrolled table, cut off at both sides.
    let _ = std::fs::remove_file(scrolled_image.with_file_name("wide-table-scrolled-wgpu.png"));
    scrolled
        .matches_image(&scrolled_image)
        .expect("the snapshot is written");
}

#[test]
fn up_and_down_step_through_a_grid_row_by_row() {
    let above = with_caret(Document::new(TABLE), 1, 0);
    assert_eq!(
        actions(&above, [press(Named::ArrowDown, Modifiers::empty())]),
        [moved_to(2, 2, false)]
    );
    let below = with_caret(Document::new(TABLE), 5, 0);
    assert_eq!(
        actions(&below, [press(Named::ArrowUp, Modifiers::empty())]),
        [moved_to(4, 2, false)]
    );
    // Inside the grid the `|---|` row, which shows nothing, is passed
    // over, and the caret keeps to its column.
    let header = with_caret(Document::new(TABLE), 2, 9);
    assert_eq!(
        actions(&header, [press(Named::ArrowDown, Modifiers::empty())]),
        [moved_to(4, 9, false)]
    );
    let body = with_caret(Document::new(TABLE), 4, 9);
    assert_eq!(
        actions(&body, [press(Named::ArrowUp, Modifiers::empty())]),
        [moved_to(2, 9, false)]
    );
    assert_eq!(
        actions(&body, [press(Named::ArrowDown, Modifiers::empty())]),
        [moved_to(5, 0, false)]
    );
    // A table with no row under its `|---|` row is entered at its header.
    let bare = with_caret(Document::new("| a |\n|---|\n\nx"), 2, 0);
    assert_eq!(
        actions(&bare, [press(Named::ArrowUp, Modifiers::empty())]),
        [moved_to(0, 2, false)]
    );
}

#[test]
fn up_and_down_move_through_a_wrapped_cell_before_leaving_its_row() {
    let long = "word ".repeat(60);
    let note = format!("| a | b |\n|---|---|\n| {long}| x |\n| y | z |");
    let top = with_caret(Document::new(&note), 2, 2);
    let down = actions(&top, [press(Named::ArrowDown, Modifiers::empty())]);
    let [Action::MoveTo { position, .. }] = down[..] else {
        panic!("Down moves the caret, got {down:?}");
    };
    assert_eq!(position.line, 2, "the next row of the same cell");
    assert!(position.byte > 2 && position.byte < 2 + long.len());
    // From the short cell beside it, the same key leaves the row.
    let beside = with_caret(Document::new(&note), 2, 2 + long.len() + 2);
    assert_eq!(
        actions(&beside, [press(Named::ArrowDown, Modifiers::empty())]),
        [moved_to(3, 6, false)]
    );
    assert_eq!(
        actions(&beside, [press(Named::ArrowUp, Modifiers::empty())]),
        [moved_to(0, 6, false)]
    );
}

#[test]
fn the_cell_in_use_shows_its_source_and_its_column_makes_room() {
    let link = "[shown](https://example.com/a/long/address)";
    let note = format!("intro\n\n| A | B |\n|---|---|\n| {link} | c |\n\nafter");
    // The end of the second cell's one letter.
    let second = Position::new(4, 2 + link.len() + 4);
    let [_, body, _] = grid_rows(2);
    let mut window = Window::new(Document::new(&note));
    // Rendered, the first cell shows one word: this point is in the
    // second column.
    let point = Point::new(200.0, body);
    assert_eq!(clicked_in(&mut window, point), second);
    // With the caret in the first cell the whole link shows, and the
    // same point is inside it.
    window.document.perform(Action::MoveTo {
        position: Position::new(4, 4),
        select: false,
    });
    let inside = clicked_in(&mut window, point);
    assert_eq!(inside.line, 4);
    assert!((3..2 + link.len()).contains(&inside.byte), "{inside:?}");
    // The caret gone to the other cell, the column is narrow again.
    window.document.perform(Action::MoveTo {
        position: second,
        select: false,
    });
    assert_eq!(clicked_in(&mut window, point), second);
}

#[test]
fn text_typed_in_a_cell_shows_there_spaces_at_its_end_too() {
    let mut window = Window::new(with_caret(Document::new(TABLE), 4, 6));
    let start = window.caret();
    window.document.perform(Action::Insert("!".into()));
    let typed = window.caret();
    assert!(typed.x > start.x, "{start:?} then {typed:?}");
    assert!((typed.y - start.y).abs() < 0.5, "the grid is still drawn");
    // A space at the text's end moves the caret, though no text follows.
    window.document.perform(Action::Insert(" ".into()));
    let spaced = window.caret();
    assert!(spaced.x > typed.x, "{typed:?} then {spaced:?}");
    assert!((spaced.y - start.y).abs() < 0.5);
    assert_eq!(window.document.line(4), "| Asha!  | 31 |");
}

/// Every sixth pixel across the editor at height `y` where a click follows
/// a link, with the place the link leads from. One window takes every
/// click, so the note is laid out once.
fn link_hits(document: &Document, y: f32) -> Vec<(f32, Position)> {
    let mut renderer = headless_renderer();
    let mut cache = user_interface::Cache::default();
    let click: Vec<Event> = simulator::click().collect();
    let mut hits = Vec::new();
    for x in (0..130_u16).map(|step| 16.0 + 6.0 * f32::from(step)) {
        let element: Element<'_, Published> = live_preview(document)
            .on_action(Published::Edit)
            .on_follow(Published::Follow)
            .into();
        let mut ui = UserInterface::build(element, SIZE, cache, &mut renderer);
        let mut published = Vec::new();
        ui.update(
            &click,
            mouse::Cursor::Available(Point::new(x, y)),
            &mut renderer,
            &mut clipboard::Null,
            &mut published,
        );
        cache = ui.into_cache();
        if let [Published::Follow(position)] = published[..] {
            hits.push((x, position));
        }
    }
    hits
}

#[test]
fn links_in_cells_are_followed_and_columns_line_up_across_rows() {
    let document = Document::new(
        "intro\n\n| A | B |\n|---|---|\n| a much longer cell | [[One]] |\n| x | [[Two]] |",
    );
    let [_, first, second] = grid_rows(2);
    let in_first = link_hits(&document, first);
    let in_second = link_hits(&document, second);
    assert!(!in_first.is_empty() && !in_second.is_empty());
    assert!(
        in_first
            .iter()
            .all(|(_, link)| *link == Position::new(4, 25))
    );
    assert!(
        in_second
            .iter()
            .all(|(_, link)| *link == Position::new(5, 8))
    );
    // Both links start their column, which the longer first cell of the
    // row above pushed right for both rows.
    assert_eq!(in_first[0].0, in_second[0].0);
    assert!(in_first[0].0 > 150.0);
}

#[test]
fn a_columns_alignment_places_the_text_in_its_cells() {
    let first_hit = |rule: &str| {
        let document = Document::new(&format!(
            "intro\n\n| A | B |\n|---|{rule}|\n| a | a cell far wider than its link |\n| x | [[Two]] |"
        ));
        link_hits(&document, grid_rows(2)[2])[0].0
    };
    let (plain, left, centre, right) = (
        first_hit("---"),
        first_hit(":--"),
        first_hit(":-:"),
        first_hit("--:"),
    );
    assert_eq!(plain, left);
    assert!(left < centre && centre < right);
}

#[test]
fn the_pointer_is_a_hand_over_a_link_in_a_cell() {
    let document = Document::new("intro\n\n| A |\n|---|\n| [[One]] |");
    let over = Point::new(30.0, grid_rows(2)[1]);
    let mut renderer = headless_renderer();
    let element: Element<'_, Published> = live_preview(&document)
        .on_action(Published::Edit)
        .on_follow(Published::Follow)
        .into();
    let mut ui = UserInterface::build(
        element,
        SIZE,
        user_interface::Cache::default(),
        &mut renderer,
    );
    let (state, _) = ui.update(
        &[Event::Mouse(mouse::Event::CursorMoved { position: over })],
        mouse::Cursor::Available(over),
        &mut renderer,
        &mut clipboard::Null,
        &mut Vec::new(),
    );
    assert!(matches!(
        state,
        user_interface::State::Updated {
            mouse_interaction: mouse::Interaction::Pointer,
            ..
        }
    ));
}

/// Where a click at `point` in `window` puts the caret, the caret staying
/// where it is.
fn clicked_in(window: &mut Window, point: Point) -> Position {
    match window.events(point, simulator::click()).first() {
        Some(Action::MoveTo { position, .. }) => *position,
        other => panic!("a click moves the caret, got {other:?}"),
    }
}

#[test]
fn a_grid_is_kept_through_other_edits_and_follows_its_tables_text() {
    let mut window = Window::new(Document::new(
        "intro\n\n| A | B |\n|---|---|\n| a | b |\n\nafter",
    ));
    let [header, body, _] = grid_rows(2);
    // The second column starts right after the narrow first one.
    let second = Point::new(120.0, body);
    assert_eq!(clicked_in(&mut window, second), Position::new(4, 7));
    // Text typed elsewhere leaves the table as it was.
    window.document.perform(Action::Insert("more ".into()));
    assert_eq!(clicked_in(&mut window, second), Position::new(4, 7));
    // Another program widens the first column: the same point is now in
    // it, and the header's cells follow.
    window.document.perform(Action::Reread(
        "more intro\n\n| A wider first column | B |\n|---|---|\n| a | b |\n\nafter".into(),
    ));
    assert_eq!(clicked_in(&mut window, second), Position::new(4, 3));
    assert_eq!(
        clicked_in(&mut window, Point::new(700.0, header)),
        Position::new(2, 26)
    );
}

#[test]
fn a_grid_draws_its_rules_and_what_its_cells_hold() {
    let note = "intro\n\n| Name | `code` |\n|---|--:|\n| [[Asha]] | ~~31~~ |\n\nafter";
    let grid = render(&Document::new(note), "table-grid");
    // The same table with the caret in it draws as text.
    let source = with_caret(Document::new(note), 4, 0);
    let element: Element<'_, Action> = live_preview(&source).into();
    let matches = Simulator::with_size(cosmic::iced::Settings::default(), SIZE, element)
        .snapshot(&cosmic::Theme::dark())
        .expect("the editor renders")
        .matches_image(&grid)
        .expect("the snapshot is compared");
    assert!(!matches, "a grid looks different from its source");
}

#[test]
fn a_link_dragged_under_a_table_that_ends_the_note_is_marked_there() {
    // The note ends on a table's `|---|` row, which takes no room in the
    // grid: a link dragged below the table lands at that row's start.
    let document = Document::new("intro\n\n| a |\n|---|");
    let mut ui = taking_a_link(&document);
    let below = Point::new(40.0, 400.0);
    ui.point_at(below);
    ui.simulate([Event::Mouse(mouse::Event::CursorMoved { position: below })]);
    ui.snapshot(&cosmic::Theme::dark())
        .expect("the editor renders with the mark");
    release_at(&mut ui, below);
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        [Dragged::Dropped(Position::new(3, 0))]
    );
}

/// The actions a right press at `point` publishes.
fn right_pressed(document: &Document, point: Point) -> Vec<Action> {
    let mut ui = editor(document);
    ui.point_at(point);
    ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
        mouse::Button::Right,
    ))]);
    ui.into_messages().collect()
}

#[test]
fn a_right_press_moves_the_caret_there_unless_it_lands_on_the_selection() {
    let mut document = Document::new("hello\nworld");
    assert_eq!(
        right_pressed(&document, Point::new(700.0, row(1))),
        [moved_to(1, 5, false)]
    );
    // The whole first line selected: a press on it leaves it selected, for
    // a menu to act on, and a press elsewhere moves the caret.
    document.perform(moved_to(0, 5, true));
    assert_eq!(right_pressed(&document, Point::new(17.0, row(0))), []);
    assert_eq!(
        right_pressed(&document, Point::new(700.0, row(1))),
        [moved_to(1, 5, false)]
    );
}

#[test]
fn a_right_press_in_a_grid_puts_the_caret_in_the_pressed_cell() {
    let [header, body, _] = grid_rows(2);
    let document = Document::new(TABLE);
    assert_eq!(
        right_pressed(&document, Point::new(28.0, header)),
        [moved_to(2, 2, false)]
    );
    match right_pressed(&document, Point::new(28.0, body)).as_slice() {
        [
            Action::MoveTo {
                position,
                select: false,
            },
        ] => assert_eq!(position.line, 4),
        other => panic!("a right press moves the caret, got {other:?}"),
    }
}

#[test]
fn table_shortcuts_publish_their_changes() {
    let document = with_caret(Document::new(TABLE), 4, 3);
    let named = |key: Named| Key::Named(key);
    let alt_shift = Modifiers::ALT | Modifiers::SHIFT;
    assert_eq!(
        actions(
            &document,
            [
                press(named(Named::Enter), Modifiers::ALT),
                press(named(Named::Enter), alt_shift),
                press(named(Named::ArrowUp), Modifiers::ALT),
                press(named(Named::ArrowDown), Modifiers::ALT),
                press(named(Named::Backspace), alt_shift),
                press(named(Named::ArrowLeft), alt_shift),
                press(named(Named::ArrowRight), alt_shift),
            ]
        ),
        [
            RowChange::InsertBelow,
            RowChange::InsertAbove,
            RowChange::MoveUp,
            RowChange::MoveDown,
            RowChange::Delete,
        ]
        .map(|change| Action::ChangeTable(TableChange::Row(change)))
        .into_iter()
        .chain(
            [ColumnChange::MoveLeft, ColumnChange::MoveRight]
                .map(|change| Action::ChangeTable(TableChange::Column(change)))
        )
        .collect::<Vec<_>>()
    );
}

/// Whether `document` with `marks` shaded looks like the picture at
/// `plain`.
fn looks_like(document: &Document, marks: &[Mark], plain: &std::path::Path) -> bool {
    let element: Element<'_, Action> = live_preview(document).marks(marks).into();
    Simulator::with_size(cosmic::iced::Settings::default(), SIZE, element)
        .snapshot(&cosmic::Theme::dark())
        .expect("the editor renders")
        .matches_image(plain)
        .expect("the snapshot is compared")
}

#[test]
fn marked_text_is_shaded_in_a_line_and_in_a_tables_cell() {
    // The caret's line shows its source, so the marks go on other lines.
    let document =
        Document::new("start\nsome **bold** text\n\n| a | b |\n|---|---|\n| one | two |\n\nend");
    let plain = render(&document, "without-marks");
    assert!(looks_like(&document, &[], &plain));
    let in_a_line = [Mark {
        line: 1,
        bytes: 7..11,
    }];
    assert!(
        !looks_like(&document, &in_a_line, &plain),
        "a marked word is shaded"
    );
    let in_a_cell = [Mark {
        line: 5,
        bytes: 8..11,
    }];
    assert!(
        !looks_like(&document, &in_a_cell, &plain),
        "a marked cell's text is shaded"
    );
}

#[test]
fn a_mark_with_nothing_to_show_shades_nothing() {
    let document = Document::new("start\nsome **bold** text\nend");
    let plain = render(&document, "marks-out-of-reach");
    // Hidden syntax alone, an empty run, a run past the line's end and a
    // line the note lacks.
    let marks = [
        Mark {
            line: 1,
            bytes: 5..7,
        },
        Mark {
            line: 1,
            bytes: 9..9,
        },
        Mark {
            line: 2,
            bytes: 40..50,
        },
        Mark {
            line: 9,
            bytes: 0..3,
        },
    ];
    assert!(looks_like(&document, &marks, &plain));
}
