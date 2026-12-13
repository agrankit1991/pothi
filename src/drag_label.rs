// SPDX-License-Identifier: MIT OR Apache-2.0

//! The name of a file being dragged, shown beside the pointer so the drag
//! can be seen under way (D57). Pothi tracks its drags itself (D45), so the
//! desktop draws nothing for them. The widget takes no room in the view:
//! its label is an overlay, which may sit anywhere in the window.

use cosmic::iced::advanced::layout::{self, Layout};
use cosmic::iced::advanced::renderer::{self, Renderer as _};
use cosmic::iced::advanced::text::{self, Paragraph as _, Renderer as _};
use cosmic::iced::advanced::widget::{Tree, Widget};
use cosmic::iced::advanced::{mouse, overlay};
use cosmic::iced::{
    Border, Color, Length, Pixels, Point, Rectangle, Shadow, Size, Vector, alignment,
};
use cosmic::{Element, Renderer, Theme};

type Paragraph = <Renderer as text::Renderer>::Paragraph;

/// How far right of and below the pointer the label's corner sits, so the
/// pointer's tip stays on what it is over.
const OFFSET: Vector = Vector::new(14.0, 18.0);
/// The label's text size.
const TEXT_SIZE: f32 = 14.0;
/// The label's line height, relative to its text size.
const LINE_HEIGHT: f32 = 1.4;
/// Space before and after the text.
const INSET_X: f32 = 10.0;
/// Space above and below the text.
const INSET_Y: f32 = 4.0;
/// The widest the text shows; a longer name ends in an ellipsis.
const MAX_TEXT_WIDTH: f32 = 280.0;

/// Shows `text` beside the pointer at `pointer`, given in the window's
/// coordinates. Put it anywhere in the view while a drag is under way: it
/// takes no room there and leaves every pointer event to the widgets under
/// the label.
pub(crate) fn drag_label(text: impl Into<String>, pointer: Point) -> DragLabel {
    DragLabel {
        text: text.into(),
        pointer,
    }
}

/// The widget [`drag_label`] builds.
pub(crate) struct DragLabel {
    text: String,
    pointer: Point,
}

impl<Message> Widget<Message, Theme, Renderer> for DragLabel {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        _limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(Size::ZERO)
    }

    fn draw(
        &self,
        _tree: &Tree,
        _renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        // Everything shown is in the overlay.
    }

    fn overlay<'b>(
        &'b mut self,
        _tree: &'b mut Tree,
        _layout: Layout<'b>,
        _renderer: &Renderer,
        _viewport: &Rectangle,
        _translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        Some(overlay::Element::new(Box::new(Shown {
            text: &self.text,
            pointer: self.pointer,
        })))
    }
}

impl<'a, Message: 'a> From<DragLabel> for Element<'a, Message> {
    fn from(label: DragLabel) -> Self {
        Element::new(label)
    }
}

/// The label as an overlay over the window. It answers no pointer
/// question, so the widgets under it keep the pointer.
struct Shown<'a> {
    text: &'a str,
    pointer: Point,
}

/// The label's text, laid out on one line at most `MAX_TEXT_WIDTH` wide.
fn one_line<C>(content: C) -> text::Text<C, cosmic::iced::Font> {
    text::Text {
        content,
        bounds: Size::new(MAX_TEXT_WIDTH, TEXT_SIZE * LINE_HEIGHT),
        size: Pixels(TEXT_SIZE),
        line_height: text::LineHeight::Relative(LINE_HEIGHT),
        font: cosmic::font::default(),
        align_x: text::Alignment::Left,
        align_y: alignment::Vertical::Center,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::None,
        ellipsize: text::Ellipsize::End(text::EllipsizeHeightLimit::Lines(1)),
    }
}

/// Where the corner of a label of size `label` goes for a pointer at
/// `pointer`: [`OFFSET`] away from it, pulled back so the label stays
/// inside a window of size `window`.
fn place(pointer: Point, label: Size, window: Size) -> Point {
    Point::new(
        (pointer.x + OFFSET.x)
            .min(window.width - label.width)
            .max(0.0),
        (pointer.y + OFFSET.y)
            .min(window.height - label.height)
            .max(0.0),
    )
}

impl<Message> overlay::Overlay<Message, Theme, Renderer> for Shown<'_> {
    fn layout(&mut self, _renderer: &Renderer, bounds: Size) -> layout::Node {
        let text = Paragraph::with_text(one_line(self.text)).min_bounds();
        let size = Size::new(
            text.width.min(MAX_TEXT_WIDTH) + 2.0 * INSET_X,
            TEXT_SIZE * LINE_HEIGHT + 2.0 * INSET_Y,
        );
        layout::Node::new(size).move_to(place(self.pointer, size, bounds))
    }

    fn draw(
        &self,
        renderer: &mut Renderer,
        theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
    ) {
        let palette = theme.cosmic();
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
        renderer.fill_text(
            one_line(self.text.to_owned()),
            Point::new(bounds.x + INSET_X, bounds.center_y()),
            Color::from(palette.on_bg_component_color()),
            bounds,
        );
    }
}

#[cfg(test)]
mod tests;
