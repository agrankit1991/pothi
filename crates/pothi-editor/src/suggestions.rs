// SPDX-License-Identifier: MIT OR Apache-2.0

//! A list of suggestions under the caret, such as the notes to link while
//! `[[` is typed (D38). The app supplies the items as data; the editor shows
//! them, keeps the selection, and reports a pick or a dismissal, so typing
//! carries on in the note while the list narrows.

use cosmic::iced::advanced::layout::{self, Layout};
use cosmic::iced::advanced::renderer::{self, Renderer as _};
use cosmic::iced::advanced::text::{self, Renderer as _};
use cosmic::iced::advanced::{Clipboard, Shell, mouse, overlay};
use cosmic::iced::{
    Border, Color, Event, Pixels, Point, Rectangle, Shadow, Size, Vector, alignment, keyboard,
};
use std::hash::{DefaultHasher, Hash, Hasher};

/// The space between the caret and the list, and between the list and the
/// window's edge.
const GAP: f32 = 4.0;
/// The list's inner padding around its rows.
const PADDING: f32 = 4.0;
/// Space above and below a row's text.
const ROW_PADDING: f32 = 4.0;
/// Space before and after a row's text.
const TEXT_INSET: f32 = 8.0;
/// The widest the list grows.
const MAX_WIDTH: f32 = 420.0;
/// The share of a row's width its label may take before the detail.
const LABEL_SHARE: f32 = 0.6;

/// One suggestion the editor offers.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Suggestion {
    /// What the row shows and the user picks by, such as a note's name.
    pub label: String,
    /// A dimmed hint after the label, such as the note's folder.
    pub detail: Option<String>,
}

/// What the user did with the suggestions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuggestionEvent {
    /// Picked the suggestion at this place in the list (Enter, Tab or a
    /// click).
    Picked(usize),
    /// Asked the list to go away (Escape).
    Dismissed,
}

/// What a key press does while suggestions show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reaction {
    /// The key is not the list's: the editor handles it.
    Ignored,
    /// The selection moved.
    Moved,
    /// The user picked or dismissed: report it.
    Report(SuggestionEvent),
}

/// The list's state between frames: which row is selected, for which items.
#[derive(Debug, Default)]
pub(crate) struct ListState {
    selected: usize,
    /// A hash of the items the selection belongs to; other items start the
    /// selection at the first row again.
    items: u64,
}

impl ListState {
    /// Starts the selection over when `items` differ from the last ones.
    pub(crate) fn sync(&mut self, items: &[Suggestion]) {
        let mut hasher = DefaultHasher::new();
        items.hash(&mut hasher);
        let key = hasher.finish();
        if key != self.items {
            self.items = key;
            self.selected = 0;
        }
    }

    /// The selected row among `count`.
    pub(crate) fn selected(&self, count: usize) -> usize {
        self.selected.min(count.saturating_sub(1))
    }

    /// What `key` does to a list of `count` items: Down and Up move the
    /// selection round the list, Enter and Tab pick, Escape dismisses. Keys
    /// held with Ctrl or Alt, and every other key, are the editor's.
    pub(crate) fn press(
        &mut self,
        key: &keyboard::Key,
        modifiers: keyboard::Modifiers,
        count: usize,
    ) -> Reaction {
        use keyboard::key::Named;
        if count == 0 || modifiers.command() || modifiers.alt() {
            return Reaction::Ignored;
        }
        let current = self.selected(count);
        match key {
            keyboard::Key::Named(Named::ArrowDown) => {
                self.selected = (current + 1) % count;
                Reaction::Moved
            }
            keyboard::Key::Named(Named::ArrowUp) => {
                self.selected = current.checked_sub(1).unwrap_or(count - 1);
                Reaction::Moved
            }
            keyboard::Key::Named(Named::Enter | Named::Tab) => {
                Reaction::Report(SuggestionEvent::Picked(current))
            }
            keyboard::Key::Named(Named::Escape) => Reaction::Report(SuggestionEvent::Dismissed),
            _ => Reaction::Ignored,
        }
    }
}

/// The list as an overlay over the window, anchored at the caret.
pub(crate) struct Popup<'a, Message> {
    pub(crate) items: &'a [Suggestion],
    pub(crate) state: &'a mut ListState,
    pub(crate) on_event: &'a dyn Fn(SuggestionEvent) -> Message,
    /// The caret's rectangle in window coordinates.
    pub(crate) caret: Rectangle,
    /// The text size of the editor's body text.
    pub(crate) text_size: f32,
}

impl<Message> Popup<'_, Message> {
    fn row_height(&self) -> f32 {
        self.text_size * crate::widget::LINE_HEIGHT + 2.0 * ROW_PADDING
    }

    /// The rows' rectangles inside the list at `bounds`.
    fn rows(&self, bounds: Rectangle) -> impl Iterator<Item = Rectangle> + use<'_, Message> {
        let height = self.row_height();
        let mut top = bounds.y + PADDING;
        let width = bounds.width - 2.0 * PADDING;
        self.items.iter().map(move |_| {
            let row = Rectangle::new(
                Point::new(bounds.x + PADDING, top),
                Size::new(width, height),
            );
            top += height;
            row
        })
    }

    /// The row under `point`, if any.
    fn row_at(&self, bounds: Rectangle, point: Point) -> Option<usize> {
        self.rows(bounds).position(|row| row.contains(point))
    }
}

impl<Message> overlay::Overlay<Message, cosmic::Theme, cosmic::Renderer> for Popup<'_, Message> {
    fn layout(&mut self, _renderer: &cosmic::Renderer, bounds: Size) -> layout::Node {
        let rows: f32 = self.items.iter().map(|_| self.row_height()).sum();
        let size = Size::new(
            MAX_WIDTH.min(bounds.width - 2.0 * GAP).max(1.0),
            rows + 2.0 * PADDING,
        );
        layout::Node::new(size).move_to(placement(self.caret, size, bounds))
    }

    fn draw(
        &self,
        renderer: &mut cosmic::Renderer,
        theme: &cosmic::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
    ) {
        let palette = theme.cosmic();
        let text_color = Color::from(palette.on_bg_component_color());
        let bounds = layout.bounds();
        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border: Border {
                    radius: 8.0.into(),
                    width: 1.0,
                    color: Color::from(palette.bg_divider()),
                },
                shadow: Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, 0.25),
                    offset: Vector::new(0.0, 2.0),
                    blur_radius: 8.0,
                },
                ..renderer::Quad::default()
            },
            Color::from(palette.bg_component_color()),
        );
        let selected = self.state.selected(self.items.len());
        for (index, (item, row)) in self.items.iter().zip(self.rows(bounds)).enumerate() {
            if index == selected {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: row,
                        border: Border {
                            radius: 4.0.into(),
                            ..Border::default()
                        },
                        ..renderer::Quad::default()
                    },
                    Color {
                        a: 0.25,
                        ..Color::from(palette.accent_color())
                    },
                );
            }
            let inner = row.width - 2.0 * TEXT_INSET;
            let label_width = if item.detail.is_some() {
                inner * LABEL_SHARE
            } else {
                inner
            };
            renderer.fill_text(
                self.text(item.label.clone(), label_width, text::Alignment::Left),
                Point::new(row.x + TEXT_INSET, row.center_y()),
                text_color,
                row,
            );
            if let Some(detail) = &item.detail {
                renderer.fill_text(
                    self.text(
                        detail.clone(),
                        inner - label_width - TEXT_INSET,
                        text::Alignment::Right,
                    ),
                    Point::new(row.x + row.width - TEXT_INSET, row.center_y()),
                    Color {
                        a: 0.6,
                        ..text_color
                    },
                    row,
                );
            }
        }
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &cosmic::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        let bounds = layout.bounds();
        let Some(point) = cursor.position_over(bounds) else {
            return;
        };
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let Some(row) = self.row_at(bounds, point)
                    && row != self.state.selected(self.items.len())
                {
                    self.state.selected = row;
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(row) = self.row_at(bounds, point) {
                    shell.publish((self.on_event)(SuggestionEvent::Picked(row)));
                }
                // A press on the list never reaches the note under it.
                shell.capture_event();
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &cosmic::Renderer,
    ) -> mouse::Interaction {
        let bounds = layout.bounds();
        match cursor.position_over(bounds) {
            Some(point) if self.row_at(bounds, point).is_some() => mouse::Interaction::Pointer,
            Some(_) => mouse::Interaction::Idle,
            None => mouse::Interaction::None,
        }
    }
}

impl<Message> Popup<'_, Message> {
    /// A row's text: one line, cut with an ellipsis when it is too wide.
    fn text(
        &self,
        content: String,
        width: f32,
        align_x: text::Alignment,
    ) -> text::Text<String, cosmic::iced::Font> {
        text::Text {
            content,
            bounds: Size::new(width.max(1.0), self.text_size * crate::widget::LINE_HEIGHT),
            size: Pixels(self.text_size),
            line_height: text::LineHeight::Relative(crate::widget::LINE_HEIGHT),
            font: cosmic::font::default(),
            align_x,
            align_y: alignment::Vertical::Center,
            shaping: text::Shaping::Advanced,
            wrapping: text::Wrapping::None,
            ellipsize: text::Ellipsize::End(text::EllipsizeHeightLimit::Lines(1)),
        }
    }
}

/// Where a list of `size` goes for a caret at `caret` in a window of
/// `window`: below the caret, or above it when there is no room below; and
/// starting at the caret's left edge, kept inside the window.
pub(crate) fn placement(caret: Rectangle, size: Size, window: Size) -> Point {
    let below = caret.y + caret.height + GAP;
    let y = if below + size.height <= window.height - GAP {
        below
    } else {
        (caret.y - GAP - size.height).max(GAP)
    };
    let x = caret.x.min(window.width - GAP - size.width).max(GAP);
    Point::new(x, y)
}

#[cfg(test)]
mod tests;
