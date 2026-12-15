// SPDX-License-Identifier: MIT OR Apache-2.0

//! How images and embeds show in the editor (D55). The editor knows nothing
//! of files: the app reads and decodes each embed's image, or reads the
//! note an embed names (D95), and hands back an [`EmbedView`], and this
//! module sizes and shapes what shows under the embed's line.

use crate::widget::LINE_HEIGHT;
use cosmic::iced::advanced::image;
use cosmic::iced::advanced::text::{self, Paragraph as _};
use cosmic::iced::{Pixels, Size, alignment};
use std::sync::Arc;

/// The paragraph type of libcosmic's renderer.
type Paragraph = <cosmic::Renderer as text::Renderer>::Paragraph;

/// Space between a line's text and the embeds under it, and between two
/// embeds, in pixels.
pub(crate) const EMBED_GAP: f32 = 4.0;

/// How far an embedded note's text is set in from the line's left, in
/// pixels: room for the bar that marks it as another note's text.
pub(crate) const NOTE_INDENT: f32 = 14.0;

/// The width of the bar beside an embedded note's text, in pixels.
pub(crate) const NOTE_BAR_WIDTH: f32 = 3.0;

/// How one embed shows under its line, as the app decides it.
#[derive(Debug, Clone)]
pub enum EmbedView {
    /// The decoded image, drawn at its own width or the width the embed asks
    /// for, and never wider than the editor's text.
    Image(EmbedImage),
    /// A line of dimmed text in the image's place, saying why it isn't
    /// shown (not found, outside the vault, too large...).
    Notice(String),
    /// The text of the note the embed names, or of the section it names
    /// (D95), shown under the line as the editor shows a note away from
    /// the caret, beside a bar. The app cuts a long one short.
    Note(Arc<str>),
    /// Nothing yet: the image or note is still being read. It takes no
    /// room.
    Pending,
}

/// A decoded image to show in a note.
#[derive(Debug, Clone)]
pub struct EmbedImage {
    /// The pixels, as the renderer takes them.
    pub handle: image::Handle,
    /// The image's width in pixels.
    pub width: u32,
    /// The image's height in pixels.
    pub height: u32,
}

/// What an embed shows, for telling whether a laid-out line still shows
/// the same. An image compares by its handle's id, never by its pixels.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum EmbedKey {
    Image {
        id: image::Id,
        width: u32,
        height: u32,
        asked: Option<u32>,
    },
    Notice(String),
    Note(Arc<str>),
    Pending,
}

impl EmbedKey {
    /// The key of `view`, shown at the `asked` width.
    pub(crate) fn of(view: &EmbedView, asked: Option<u32>) -> Self {
        match view {
            EmbedView::Image(image) => Self::Image {
                id: image.handle.id(),
                width: image.width,
                height: image.height,
                asked,
            },
            EmbedView::Notice(text) => Self::Notice(text.clone()),
            EmbedView::Note(text) => Self::Note(Arc::clone(text)),
            EmbedView::Pending => Self::Pending,
        }
    }
}

/// One embed laid out under its line.
pub(crate) struct LaidEmbed {
    /// Its top, from the top of its line.
    pub(crate) top: f32,
    /// Its size: the image's, scaled, or the notice's text.
    pub(crate) size: Size,
    /// What is drawn there.
    pub(crate) shown: Shown,
}

/// What a laid-out embed draws.
pub(crate) enum Shown {
    /// The image, filling the embed's size.
    Image(image::Handle),
    /// The notice's text, in the syntax colour.
    Notice(Paragraph),
    /// An embedded note's lines, each with its top from the embed's own
    /// top, set in by [`NOTE_INDENT`] beside a bar.
    Note(Vec<(f32, Paragraph)>),
}

/// Lays out `views` (each with the width its embed asks for) under a line
/// whose text takes `text_height`, in `room` pixels of width with text of
/// `text_size`. Returns the embeds and the line's whole height. A pending
/// embed takes no room. `shape_note` shapes an embedded note's text into
/// one paragraph per line of it, at the width it is given: the widget's,
/// so an embedded note reads as the note around it does.
pub(crate) fn lay_out(
    views: &[(EmbedView, Option<u32>)],
    text_height: f32,
    room: f32,
    text_size: f32,
    shape_note: &dyn Fn(&str, f32) -> Vec<Paragraph>,
) -> (Vec<LaidEmbed>, f32) {
    let mut bottom = text_height;
    let mut laid = Vec::new();
    for (view, asked) in views {
        let (size, shown) = match view {
            EmbedView::Image(image) => (
                image_size(image, *asked, room),
                Shown::Image(image.handle.clone()),
            ),
            EmbedView::Notice(text) => {
                let paragraph = shape_notice(text, text_size, room);
                (paragraph.min_bounds(), Shown::Notice(paragraph))
            }
            EmbedView::Note(text) => {
                let mut height = 0.0;
                let rows = shape_note(text, (room - NOTE_INDENT).max(1.0))
                    .into_iter()
                    .map(|paragraph| {
                        let top = height;
                        height += paragraph.min_bounds().height;
                        (top, paragraph)
                    })
                    .collect();
                (Size::new(room, height), Shown::Note(rows))
            }
            EmbedView::Pending => continue,
        };
        let top = if bottom > 0.0 {
            bottom + EMBED_GAP
        } else {
            0.0
        };
        bottom = top + size.height;
        laid.push(LaidEmbed { top, size, shown });
    }
    (laid, bottom)
}

/// The size an image shows at: the `asked` width, else its own, but never
/// wider than `room`, with its height in proportion; at least a pixel each
/// way, in whole pixels.
#[expect(
    clippy::cast_precision_loss,
    reason = "image sides are far below 2^24, where f32 stays exact"
)]
pub(crate) fn image_size(image: &EmbedImage, asked: Option<u32>, room: f32) -> Size {
    let natural = image.width.max(1) as f32;
    let width = asked
        .map_or(natural, |asked| asked as f32)
        .min(room)
        .max(1.0)
        .round();
    let height = (width * image.height.max(1) as f32 / natural)
        .round()
        .max(1.0);
    Size::new(width, height)
}

/// Shapes a notice's text to wrap within `width`.
fn shape_notice(text: &str, text_size: f32, width: f32) -> Paragraph {
    Paragraph::with_text(text::Text {
        content: text,
        bounds: Size::new(width, f32::INFINITY),
        size: Pixels(text_size),
        line_height: text::LineHeight::Relative(LINE_HEIGHT),
        font: cosmic::font::default(),
        align_x: text::Alignment::Default,
        align_y: alignment::Vertical::Top,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::WordOrGlyph,
        ellipsize: text::Ellipsize::None,
    })
}

#[cfg(test)]
mod tests;
