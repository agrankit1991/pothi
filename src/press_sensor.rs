// SPDX-License-Identifier: MIT OR Apache-2.0

//! A wrapper that reports every press on its content, including presses
//! the content handles itself. The quick switcher uses it to tell a click
//! inside it from a click outside (D48): libcosmic's dialog layer swallows
//! presses outside a dialog, and a mouse area reports only presses its
//! content leaves alone, so neither can say where a click on the search
//! field landed.

use cosmic::iced::advanced::clipboard::{self, Clipboard};
use cosmic::iced::advanced::layout::{self, Layout};
use cosmic::iced::advanced::widget::{Operation, Tree, Widget};
use cosmic::iced::advanced::{Shell, mouse, overlay, renderer};
use cosmic::iced::{Event, Length, Rectangle, Size, Vector, touch};
use cosmic::{Element, Renderer, Theme};

/// Publishes a message for each press on its content, before the content
/// handles the press. Everything else passes straight through: the content
/// lays out, draws and behaves exactly as it would on its own.
pub(crate) struct PressSensor<'a, Message> {
    content: Element<'a, Message>,
    on_press: Message,
}

/// Wraps `content` so that a press of any mouse button, or a touch, on it
/// publishes `on_press` ahead of whatever the content does with the press.
pub(crate) fn press_sensor<'a, Message>(
    content: impl Into<Element<'a, Message>>,
    on_press: Message,
) -> PressSensor<'a, Message> {
    PressSensor {
        content: content.into(),
        on_press,
    }
}

impl<Message: Clone> Widget<Message, Theme, Renderer> for PressSensor<'_, Message> {
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_mut(&mut self.content));
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let is_press = matches!(
            event,
            Event::Mouse(mouse::Event::ButtonPressed(_))
                | Event::Touch(touch::Event::FingerPressed { .. })
        );
        if is_press && cursor.is_over(layout.bounds()) {
            shell.publish(self.on_press.clone());
        }
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }

    fn a11y_nodes(
        &self,
        layout: Layout<'_>,
        tree: &Tree,
        cursor: mouse::Cursor,
    ) -> iced_accessibility::A11yTree {
        self.content
            .as_widget()
            .a11y_nodes(layout, &tree.children[0], cursor)
    }

    fn drag_destinations(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        rectangles: &mut clipboard::DndDestinationRectangles,
    ) {
        self.content
            .as_widget()
            .drag_destinations(&tree.children[0], layout, renderer, rectangles);
    }
}

impl<'a, Message: Clone + 'a> From<PressSensor<'a, Message>> for Element<'a, Message> {
    fn from(sensor: PressSensor<'a, Message>) -> Self {
        Element::new(sensor)
    }
}

#[cfg(test)]
mod tests;
