// SPDX-License-Identifier: MIT OR Apache-2.0

//! The live-preview widget: draws a [`Document`] and turns input into
//! [`Action`]s.
//!
//! Each source line is laid out as its own paragraph. That keeps every
//! hit-test and caret lookup inside one known line (the toolkit's hit-test
//! reports only a byte offset), and lets the widget lay out just the lines in
//! view. Scrolling is anchored to a line for the same reason: measuring starts
//! at the first line in view.

use crate::display::{DisplayLine, LineView, TASK_BOX};
use crate::document::{Action, Document, DocumentId, Fold, Motion, Position, note_lines};
use crate::embed_view::{self, EmbedKey, EmbedView, LaidEmbed, Shown};
use crate::mark::{self, Mark};
use crate::markdown::{
    Callout, CellAlignment, CodeLine, ListMarker, RowKind, Table, TablePart, TableRow, TaskBox,
    TextStyle, style_lines,
};
use crate::reveal::Reveal;
use crate::shortcuts::{CommandStep, EditorCommand, Shortcut, Shortcuts};
use crate::suggestions::{ListState, Popup, Reaction, Suggestion, SuggestionEvent};
use crate::table_grid::{Grid, Spacing};
use cosmic::iced::advanced::Shell;
use cosmic::iced::advanced::clipboard::{self, Clipboard};
use cosmic::iced::advanced::image::{self, Renderer as _};
use cosmic::iced::advanced::input_method::{self, InputMethod};
use cosmic::iced::advanced::layout::{self, Layout};
use cosmic::iced::advanced::mouse;
use cosmic::iced::advanced::overlay;
use cosmic::iced::advanced::renderer::{self, Renderer as _};
use cosmic::iced::advanced::svg::{self, Renderer as _};
use cosmic::iced::advanced::text::{self, Paragraph as _, Renderer as _};
use cosmic::iced::advanced::widget::operation::Focusable;
use cosmic::iced::advanced::widget::{Id, Operation, Widget, tree};
use cosmic::iced::widget::text_editor::{Binding, KeyPress, Motion as KeyMotion, Status};
use cosmic::iced::{
    Color, Event, Font, Length, Padding, Pixels, Point, Rectangle, Size, Vector, alignment, font,
    keyboard, window,
};
use pothi_highlight::{CodeHighlights, TokenKind};
use pothi_keymap::Chord;
use pothi_markdown::Embed;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::ops::Range;

/// The paragraph type of libcosmic's renderer.
type Paragraph = <cosmic::Renderer as text::Renderer>::Paragraph;

/// How the app says each embed shows (D55).
type EmbedViewFn<'a> = dyn Fn(&Embed) -> EmbedView + 'a;

/// Line height as a multiple of the font size.
pub(crate) const LINE_HEIGHT: f32 = 1.5;
/// Width of the caret in pixels.
const CARET_WIDTH: f32 = 1.5;
/// Width of the mark showing where a dragged link would land.
const DROP_MARK_WIDTH: f32 = 2.0;
/// Lines kept laid out beyond the view, above and below, before being dropped.
const KEEP_BEYOND_VIEW: usize = 200;
/// How many lines to measure downwards when bringing the caret into view;
/// past this, measuring runs upwards from the caret.
const MAX_WALK: usize = 400;
/// How tall the strip under a table wider than the view is, which holds
/// the table's scroll bar, in pixels (D71).
const SCROLL_BAR_HEIGHT: f32 = 10.0;
/// How tall the scroll bar's thumb is within its strip.
const SCROLL_THUMB_HEIGHT: f32 = 6.0;

/// Rows scrolled per wheel step.
const WHEEL_ROWS: f32 = 3.0;

/// Shorthand for [`LivePreview::new`], following the iced convention of
/// lowercase widget constructors in `view` code.
#[must_use]
pub fn live_preview<Message>(document: &Document) -> LivePreview<'_, Message> {
    LivePreview::new(document)
}

/// Pothi's markdown editing surface: rendered markdown for reading, and the
/// source exactly where the user is editing, in one view.
///
/// Lines touched by the caret or the selection show their source with the
/// syntax dimmed; every other line shows rendered markdown. The widget fills
/// the space it is given and scrolls itself, so its parent gives it a bounded
/// height: place it directly in a layout, outside any scrollable.
///
/// Edits flow one way (Command pattern): the widget publishes [`Action`]s
/// through [`on_action`](Self::on_action), and the application applies them
/// with [`Document::perform`]. With no `on_action` set the editor is
/// read-only. It starts focused, so typing works from the first key press;
/// one shown beside the note being written is told so
/// ([`without_keyboard`](Self::without_keyboard)) and leaves the keys alone.
/// While something over it holds the keyboard, such as a dialog, the app
/// marks it [`covered`](Self::covered).
///
/// Links are followed as in Obsidian, through
/// [`on_follow`](Self::on_follow): a click on a link in a rendered line, or a
/// Ctrl+click on a link in any line.
///
/// Images and embeds show under the line they are written on, as the app
/// hands them in through [`embeds`](Self::embeds) (D55).
pub struct LivePreview<'a, Message> {
    document: &'a Document,
    embed_view: Option<Box<EmbedViewFn<'a>>>,
    on_action: Option<Box<dyn Fn(Action) -> Message + 'a>>,
    on_follow: Option<Box<dyn Fn(Position) -> Message + 'a>>,
    on_link_drop: Option<Box<dyn Fn(Position) -> Message + 'a>>,
    suggestions: &'a [Suggestion],
    on_suggestion: Option<Box<dyn Fn(SuggestionEvent) -> Message + 'a>>,
    shortcuts: Option<&'a Shortcuts>,
    reveal: Option<Reveal>,
    marks: &'a [Mark],
    id: Option<Id>,
    is_covered: bool,
    has_keyboard: bool,
    text_size: f32,
    padding: Padding,
}

impl<'a, Message> LivePreview<'a, Message> {
    /// Starts a read-only editor with 16 px text and 16 px padding; chain
    /// [`on_action`](Self::on_action) to make it editable.
    #[must_use]
    pub fn new(document: &'a Document) -> Self {
        Self {
            document,
            embed_view: None,
            on_action: None,
            on_follow: None,
            on_link_drop: None,
            suggestions: &[],
            on_suggestion: None,
            shortcuts: None,
            reveal: None,
            marks: &[],
            id: None,
            is_covered: false,
            has_keyboard: true,
            text_size: 16.0,
            padding: Padding::from(16.0),
        }
    }

    /// Shows the note's images and embeds (D55): `embed_view` says how each
    /// shows, an image the app decoded or a notice in its place. Without
    /// it, embeds take no room and only their syntax shows, at the caret.
    #[must_use]
    pub fn embeds(mut self, embed_view: impl Fn(&Embed) -> EmbedView + 'a) -> Self {
        self.embed_view = Some(Box::new(embed_view));
        self
    }

    /// Makes the editor editable: `on_action` turns each requested change
    /// into the message the application handles.
    #[must_use]
    pub fn on_action(mut self, on_action: impl Fn(Action) -> Message + 'a) -> Self {
        self.on_action = Some(Box::new(on_action));
        self
    }

    /// Makes links followable: `on_follow` turns a click on a link into the
    /// message the application handles. The position given lies inside the
    /// link, at the start of its shown text, for the application to find the
    /// link in the document. Without it, a click on a link places the caret.
    #[must_use]
    pub fn on_follow(mut self, on_follow: impl Fn(Position) -> Message + 'a) -> Self {
        self.on_follow = Some(Box::new(on_follow));
        self
    }

    /// Takes a link the app is dragging from its file tree (D45), tracked
    /// inside the app because the desktop's drag and drop stalls on some
    /// compositors. While set, a mark follows the pointer over the editor
    /// to show where the link would land, and releasing the left button
    /// over the editor publishes `on_link_drop` with the position under the
    /// pointer and focuses the editor. A release elsewhere publishes
    /// nothing: the app ends the drag itself. The app sets it only while a
    /// drag is under way.
    #[must_use]
    pub fn on_link_drop(mut self, on_link_drop: impl Fn(Position) -> Message + 'a) -> Self {
        self.on_link_drop = Some(Box::new(on_link_drop));
        self
    }

    /// Scales the whole editor: body text uses this size and headings scale
    /// from it.
    #[must_use]
    pub fn text_size(mut self, size: impl Into<Pixels>) -> Self {
        self.text_size = size.into().0;
        self
    }

    /// Gives the text breathing room inside the widget's edges.
    #[must_use]
    pub fn padding(mut self, padding: impl Into<Padding>) -> Self {
        self.padding = padding.into();
        self
    }

    /// Brings the line `reveal` names to the top of the view and gives the
    /// editor the keyboard, once per request: the app keeps handing over
    /// the same request, and the user scrolls away from the line freely. A
    /// line folded away shows as the heading it is folded under.
    #[must_use]
    pub fn reveal(mut self, reveal: Option<Reveal>) -> Self {
        self.reveal = reveal;
        self
    }

    /// Shades `marks` behind the note's text, under the selection: what
    /// the app's search found, say. They come in the order of their
    /// lines; a mark on a line that does not show, or past a line's end,
    /// shades nothing there.
    #[must_use]
    pub fn marks(mut self, marks: &'a [Mark]) -> Self {
        self.marks = marks;
        self
    }

    /// Names the editor, so the app can hand it the keyboard with the
    /// toolkit's focus operation: after a choice in a menu bar, say, whose
    /// press took the focus away. The same operation takes the focus from
    /// every other widget.
    #[must_use]
    pub fn id(mut self, id: Id) -> Self {
        self.id = Some(id);
        self
    }

    /// Marks the editor as covered by something that holds the keyboard,
    /// such as a dialog. Mouse input never reaches a covered editor (the
    /// dialog layer blocks it), but keys a dialog's own widgets pass on
    /// would. A covered editor takes no keys and asks for no input method,
    /// so they reach the dialog and the app, and it keeps its focus, so
    /// typing goes back to the note once the dialog closes.
    #[must_use]
    pub fn covered(mut self, is_covered: bool) -> Self {
        self.is_covered = is_covered;
        self
    }

    /// Shows the document where the keyboard belongs to another editor,
    /// as a note beside the one being written does. Such an editor draws
    /// no caret, takes no keys and asks for no input method, whatever its
    /// focus, so a key edits one note only. A press in it is published as
    /// ever, which is how the app hears that the user turned to it.
    #[must_use]
    pub fn without_keyboard(mut self) -> Self {
        self.has_keyboard = false;
        self
    }

    /// Whether keys and the input method are this editor's to take.
    fn takes_keys(&self, state: &State) -> bool {
        self.has_keyboard && state.is_focused && !self.is_covered
    }

    /// Takes shortcuts from `shortcuts` (D43): a chord bound to an editor
    /// command runs it; a chord bound to another command is left to the
    /// app. Without shortcuts the editor runs no commands from the
    /// keyboard. Plain keys (typing, arrows, Enter) work either way.
    #[must_use]
    pub fn shortcuts(mut self, shortcuts: &'a Shortcuts) -> Self {
        self.shortcuts = Some(shortcuts);
        self
    }

    /// Shows `items` in a list under the caret, such as notes to link while
    /// a link is typed. While the list shows, Down and Up move its selection,
    /// Enter, Tab or a click picks, and Escape dismisses, each reported
    /// through `on_event`; every other key edits the note as usual, so the
    /// app narrows the items as the user types. No items, or a covered or
    /// unfocused editor, show no list.
    #[must_use]
    pub fn suggestions(
        mut self,
        items: &'a [Suggestion],
        on_event: impl Fn(SuggestionEvent) -> Message + 'a,
    ) -> Self {
        self.suggestions = items;
        self.on_suggestion = Some(Box::new(on_event));
        self
    }

    /// Whether the suggestion list shows, and so takes its keys.
    fn shows_suggestions(&self, state: &State) -> bool {
        !self.suggestions.is_empty() && self.on_suggestion.is_some() && self.takes_keys(state)
    }

    /// Shades what of line `index`, laid out as `laid` with its top-left
    /// corner at `origin`, the selection holds: the cells it takes whole
    /// in a grid (D71), or its text with a mark for a selected line break.
    fn draw_selection(
        &self,
        renderer: &mut cosmic::Renderer,
        look: &Look,
        laid: &LaidOutLine,
        index: usize,
        origin: Point,
    ) {
        let at = |rect: Rectangle| {
            Rectangle::new(
                Point::new(origin.x + rect.x, origin.y + rect.y),
                rect.size(),
            )
        };
        if let Some(cells) = self.document.selected_cells() {
            let Some(row) = &laid.row else { return };
            for (column, placed) in row.grid.columns().iter().enumerate() {
                if cells.holds(index, column) {
                    let (left, width) = row.grid.cell_span(*placed);
                    let corner = Point::new(left - row.scroll, 0.0);
                    let cell = Rectangle::new(corner, Size::new(width, row.height));
                    fill(renderer, at(cell), look.selection);
                }
            }
            return;
        }
        let Some((start, end)) = self.document.selection() else {
            return;
        };
        if !(start.line..=end.line).contains(&index) {
            return;
        }
        for piece in &laid.pieces {
            let from = if index == start.line {
                piece.shown_at(start.byte)
            } else {
                0
            };
            let to = if index == end.line {
                piece.shown_at(end.byte)
            } else {
                piece.display.text().len()
            };
            for rect in piece.paragraph.highlight(
                0,
                (from, text::Affinity::After),
                (to, text::Affinity::Before),
            ) {
                fill(renderer, at(piece.placed(rect)), look.selection);
            }
        }
        if index < end.line {
            // Show that the line break is selected too.
            let line_end = self.document.line(index).len();
            let (corner, height) = caret_in_line(laid, line_end, look);
            let marker = Rectangle::new(corner, Size::new(look.text_size * 0.4, height));
            fill(renderer, at(marker), look.selection);
        }
    }

    /// Shades the marks the app made on line `index`, laid out as `laid`
    /// with its top-left corner at `origin`.
    fn draw_marks(
        &self,
        renderer: &mut cosmic::Renderer,
        look: &Look,
        laid: &LaidOutLine,
        index: usize,
        origin: Point,
    ) {
        for mark in mark::on_line(self.marks, index) {
            for piece in &laid.pieces {
                let from = piece.shown_at(mark.bytes.start);
                let to = piece.shown_at(mark.bytes.end);
                if from >= to {
                    continue;
                }
                for rect in piece.paragraph.highlight(
                    0,
                    (from, text::Affinity::After),
                    (to, text::Affinity::Before),
                ) {
                    let placed = piece.placed(rect);
                    let corner = Point::new(origin.x + placed.x, origin.y + placed.y);
                    fill(renderer, Rectangle::new(corner, placed.size()), look.mark);
                }
            }
        }
    }

    /// Draws line `index`, laid out as `laid`, with its top-left corner at
    /// `origin`: what shows behind its text, the app's marks, the
    /// selection, the text and its lines, the caret, its embeds, and the
    /// signs of a fold and of a link dragged over it.
    fn draw_line(
        &self,
        renderer: &mut cosmic::Renderer,
        frame: &Frame,
        laid: &LaidOutLine,
        index: usize,
        origin: Point,
    ) {
        let look = &frame.look;
        let at = |rect: Rectangle| {
            Rectangle::new(
                Point::new(origin.x + rect.x, origin.y + rect.y),
                rect.size(),
            )
        };
        self.draw_code_backgrounds(renderer, look, laid, index, frame.text_area, origin);
        self.draw_marks(renderer, look, laid, index, origin);
        self.draw_selection(renderer, look, laid, index, origin);
        for piece in &laid.pieces {
            renderer.fill_paragraph(
                &piece.paragraph,
                origin + (piece.corner - Point::ORIGIN),
                frame.text_color,
                frame.text_area,
            );
        }
        draw_text_lines(renderer, laid, origin, look, frame.text_color);
        if let Some(head) = frame.caret.filter(|head| head.line == index) {
            let (corner, height) = caret_in_line(laid, head.byte, look);
            fill(
                renderer,
                at(Rectangle::new(corner, Size::new(CARET_WIDTH, height))),
                look.caret,
            );
        }
        draw_embeds(
            renderer,
            &laid.embeds,
            origin,
            look.syntax,
            frame.text_color,
            frame.text_area,
        );
        if let Some(fold) = self.document.fold_at(index) {
            let line_end = self.document.line(index).len();
            draw_fold(renderer, fold, laid, line_end, origin, frame);
        }
        if let Some(target) = frame.drop_target.filter(|target| target.line == index) {
            let (corner, height) = caret_in_line(laid, target.byte, look);
            fill(
                renderer,
                at(Rectangle::new(corner, Size::new(DROP_MARK_WIDTH, height))),
                look.link,
            );
        }
    }

    /// Draws what line `index`, laid out as `laid` with its top-left corner
    /// at `origin`, shows behind its text: the box of the code block it
    /// belongs to, the grid of its table (D71), a task's checkbox (D51),
    /// and the background of its inline code.
    fn draw_code_backgrounds(
        &self,
        renderer: &mut cosmic::Renderer,
        look: &Look,
        laid: &LaidOutLine,
        index: usize,
        text_area: Rectangle,
        origin: Point,
    ) {
        if let Some(code_line) = self.document.code_line(index) {
            fill_rounded(
                renderer,
                code_box(text_area, &self.padding, origin.y, laid.height),
                look.code_background,
                code_corners(code_line),
            );
        }
        if let Some(row) = &laid.row {
            draw_grid_row(renderer, row, origin, text_area.width, look);
        }
        let at = |rect: Rectangle| {
            Rectangle::new(
                Point::new(origin.x + rect.x, origin.y + rect.y),
                rect.size(),
            )
        };
        if let Some((piece, span, task)) = task_box_of(laid)
            && let Some(rect) = piece.paragraph.span_bounds(span).first()
        {
            draw_task_box(renderer, look, at(piece.placed(*rect)), task);
        }
        for piece in &laid.pieces {
            for (span, run) in piece.display.runs().iter().enumerate() {
                if run.style.code && !run.style.markup {
                    for rect in piece.paragraph.span_bounds(span) {
                        fill(renderer, at(piece.placed(rect)), look.code_background);
                    }
                }
            }
        }
    }

    /// Publishes an action, if the editor is editable.
    fn publish(&self, shell: &mut Shell<'_, Message>, action: Action) {
        if let Some(on_action) = &self.on_action {
            shell.publish(on_action(action));
        }
    }

    /// Decides whether a line shows its source: it does when the caret or the
    /// selection touches it. A table is one unit (D71): its rows show
    /// their source when the caret or the selection touches any of them,
    /// unless it lies within one cell or takes whole cells, which the
    /// grid shows.
    fn view_of(&self, line: usize) -> LineView {
        let head = self.document.head();
        let (start, end) = self.document.selection().unwrap_or((head, head));
        let (first, last) = match self.document.table_row(line) {
            Some(_) if self.document.is_in_grid() => return LineView::Rendered,
            Some((_, table)) => (table.first_line, table.last_line),
            None => (line, line),
        };
        if start.line <= last && end.line >= first {
            LineView::Source
        } else {
            LineView::Rendered
        }
    }

    /// The table row line `index` draws as in its table's grid (D71): its
    /// own, while the table shows as a grid.
    fn grid_row(&self, index: usize) -> Option<(&TableRow, &Table)> {
        self.document
            .table_row(index)
            .filter(|_| self.view_of(index) == LineView::Rendered)
    }

    /// What each embed of line `index` shows, with the width it asks for.
    fn embed_views(&self, index: usize) -> Vec<(EmbedView, Option<u32>)> {
        self.document
            .line_embeds(index)
            .iter()
            .map(|embed| {
                let view = self
                    .embed_view
                    .as_ref()
                    .map_or(EmbedView::Pending, |view| view(embed));
                (view, embed.width)
            })
            .collect()
    }

    /// The grid of the table numbered `index` among the note's tables
    /// (D71), worked out from the text of its rows and kept while that
    /// text stays the same. Rows past the first [`MEASURED_ROWS`] take the
    /// widths the measured ones gave.
    fn grid_of(&self, state: &mut State, index: usize, table: &Table, look: &Look) -> Grid {
        let revision = self.document.revision();
        let measured = table.first_line..=table.last_line.min(table.first_line + MEASURED_ROWS);
        // The cell in use shows its source, which is wider than what it
        // renders as when it holds markup; its column makes room for it.
        let revealed = self.document.cell_in_use().and_then(|cell| {
            let styles = &self.document.line_styles(cell.line)[cell.text.clone()];
            (measured.contains(&cell.line) && styles.iter().any(|style| style.markup))
                .then_some((cell.line, cell.column))
        });
        let key = match state.grids.get_mut(&index) {
            Some(kept) if kept.revision == revision && kept.revealed == revealed => {
                return kept.grid.clone();
            }
            kept => {
                let mut hasher = std::hash::DefaultHasher::new();
                revealed.hash(&mut hasher);
                for line in measured.clone() {
                    self.document.line(line).hash(&mut hasher);
                    self.document.line_styles(line).hash(&mut hasher);
                }
                let key = hasher.finish();
                if let Some(kept) = kept.filter(|kept| kept.key == key) {
                    kept.revision = revision;
                    kept.revealed = revealed;
                    return kept.grid.clone();
                }
                key
            }
        };
        let mut natural = vec![0.0_f32; table.columns.len()];
        for line in measured {
            let Some((row, _)) = self.document.table_row(line) else {
                continue;
            };
            for (width, (_, display)) in natural.iter_mut().zip(self.cell_displays(line, row)) {
                let needed = shape(&display, look, state.text_width).min_bounds().width;
                *width = width.max(needed.ceil());
            }
        }
        let grid = Grid::new(&natural, state.text_width, look.table_spacing());
        state.grids.insert(
            index,
            KeptGrid {
                revision,
                revealed,
                key,
                grid: grid.clone(),
            },
        );
        grid
    }

    /// What each cell of `row`, the table row on line `index`, shows, with
    /// the bytes of the line it shows: its text rendered, and for the
    /// cell in use its source, up to a caret in the spaces after it.
    fn cell_displays(&self, index: usize, row: &TableRow) -> Vec<(Range<usize>, DisplayLine)> {
        let line = self.document.line(index);
        let styles = self.document.line_styles(index);
        let in_use = self
            .document
            .cell_in_use()
            .filter(|cell| cell.line == index);
        let caret = self.document.head().byte.max(self.document.anchor().byte);
        row.cells
            .iter()
            .enumerate()
            .map(|(column, cell)| match &in_use {
                Some(used) if used.column == column => {
                    let shown = cell.start..cell.end.max(caret.min(used.reach));
                    let display = DisplayLine::new(
                        &line[shown.clone()],
                        &styles[shown.clone()],
                        LineView::Source,
                    );
                    (shown, display)
                }
                _ => (
                    cell.clone(),
                    DisplayLine::new(
                        &line[cell.clone()],
                        &styles[cell.clone()],
                        LineView::Rendered,
                    ),
                ),
            })
            .collect()
    }

    /// Lays out line `index` as `row` of `table`'s grid (D71): each cell's
    /// text in its column, the `|---|` row as nothing at all.
    fn lay_out_row(
        &self,
        state: &mut State,
        index: usize,
        (row, table): (&TableRow, &Table),
        look: &Look,
    ) {
        let grid = self.grid_of(state, row.table, table, look);
        let scroll = state.table_scrolls.get(&row.table).copied();
        let scroll = scroll
            .unwrap_or_default()
            .clamp(0.0, grid.reach(state.text_width));
        let ends_table = index == table.last_line;
        let displays = self.cell_displays(index, row);
        let views = self.embed_views(index);
        let embed_keys: Vec<EmbedKey> = views
            .iter()
            .map(|(view, asked)| EmbedKey::of(view, *asked))
            .collect();
        let is_same_row = |laid: &GridRow| {
            laid.kind == row.kind && laid.grid == grid && laid.ends_table == ends_table
        };
        if let Some(laid) = &mut state.lines[index]
            && laid.embed_keys == embed_keys
            && laid.row.as_ref().is_some_and(is_same_row)
            && laid.pieces.len() == displays.len()
            && laid
                .pieces
                .iter()
                .zip(&displays)
                .all(|(piece, (shown, display))| {
                    piece.display == *display && piece.source == *shown
                })
        {
            // Scrolling sideways moves the row's text without shaping it
            // again.
            laid.scroll_to(scroll);
            return;
        }
        let spacing = look.table_spacing();
        let top = match row.kind {
            RowKind::Header => spacing.rule + look.cell_pad_y(),
            RowKind::Body | RowKind::Rule => look.cell_pad_y(),
        };
        let pieces: Vec<TextPiece> = displays
            .into_iter()
            .zip(grid.columns().iter().zip(&table.columns))
            .map(|((shown, display), (column, alignment))| {
                let paragraph = shape(&display, look, column.width);
                let spare = (column.width - paragraph.min_bounds().width).max(0.0);
                let shift = match alignment {
                    CellAlignment::Default | CellAlignment::Left => 0.0,
                    CellAlignment::Center => spare / 2.0,
                    CellAlignment::Right => spare,
                };
                TextPiece {
                    source: shown,
                    display,
                    paragraph,
                    corner: Point::new(column.left + shift - scroll, top),
                }
            })
            .collect();
        let row_height = if row.kind == RowKind::Rule {
            0.0
        } else {
            let tallest = pieces
                .iter()
                .map(|piece| piece.paragraph.min_bounds().height)
                .fold(look.row_height(), f32::max);
            top + tallest + look.cell_pad_y() + spacing.rule
        };
        let row = GridRow {
            grid,
            kind: row.kind,
            height: row_height,
            table: row.table,
            scroll,
            ends_table,
        };
        let text_height = row_height + row.bar_height(state.text_width);
        let (embeds, height) = embed_view::lay_out(
            &views,
            text_height,
            state.text_width,
            look.text_size,
            &|text, width| shape_note(text, look, width),
        );
        state.lines[index] = Some(LaidOutLine {
            pieces,
            row: Some(row),
            text_height,
            embed_keys,
            embeds,
            height,
        });
    }

    /// Makes sure line `index` is laid out for its current text and view,
    /// reusing the cached layout while its inputs are unchanged.
    fn lay_out(&self, state: &mut State, index: usize) {
        let Some(look) = state.look else { return };
        if state.lines.len() != self.document.line_count() {
            state.lines.resize_with(self.document.line_count(), || None);
        }
        if let Some(row) = self.grid_row(index) {
            self.lay_out_row(state, index, row, &look);
            return;
        }
        let display = DisplayLine::new(
            self.document.line(index),
            self.document.line_styles(index),
            self.view_of(index),
        );
        let views = self.embed_views(index);
        let embed_keys: Vec<EmbedKey> = views
            .iter()
            .map(|(view, asked)| EmbedKey::of(view, *asked))
            .collect();
        if matches!(&state.lines[index], Some(laid)
            if laid.embed_keys == embed_keys
                && laid.whole().is_some_and(|piece| piece.display == display))
        {
            return;
        }
        let paragraph = shape(&display, &look, state.text_width);
        // A rendered line that is only embeds shows them in its place.
        let shows_embeds = views
            .iter()
            .any(|(view, _)| !matches!(view, EmbedView::Pending));
        let text_height = if shows_embeds && display.text().is_empty() {
            0.0
        } else {
            paragraph.min_bounds().height.max(look.row_height())
        };
        let (embeds, height) = embed_view::lay_out(
            &views,
            text_height,
            state.text_width,
            look.text_size,
            &|text, width| shape_note(text, &look, width),
        );
        state.lines[index] = Some(LaidOutLine {
            pieces: vec![TextPiece {
                source: 0..self.document.line(index).len(),
                display,
                paragraph,
                corner: Point::ORIGIN,
            }],
            row: None,
            text_height,
            embed_keys,
            embeds,
            height,
        });
    }

    /// Returns the height of line `index`, laying it out if needed.
    fn height(&self, state: &mut State, index: usize) -> f32 {
        if self.document.is_hidden(index) {
            return 0.0;
        }
        self.lay_out(state, index);
        state.lines[index].as_ref().map_or(0.0, |laid| laid.height)
    }

    /// Lays out every line in view and returns the index one past the last.
    fn lay_out_visible(&self, state: &mut State) -> usize {
        let mut top = -state.top.offset;
        let mut index = Some(state.top.line);
        while let Some(line) = index.filter(|_| top < state.view_height) {
            top += self.height(state, line);
            index = self.document.next_shown_line(line);
        }
        index.unwrap_or(self.document.line_count())
    }

    /// Scrolls so the caret's row is in view, moving as little as possible.
    /// It works by row, not by line, so a line taller than the view keeps
    /// the caret in view wherever it is in that line.
    fn bring_caret_into_view(&self, state: &mut State) {
        let Some(look) = state.look else { return };
        let head = self.document.head();
        self.lay_out(state, head.line);
        bring_cell_into_view(state, head, &look);
        let (row_top, row_bottom) =
            state.lines[head.line]
                .as_ref()
                .map_or((0.0, look.row_height()), |laid| {
                    let (corner, height) = caret_in_line(laid, head.byte, &look);
                    (corner.y, (corner.y + height).min(laid.height))
                });
        if head.line < state.top.line || (head.line == state.top.line && row_top < state.top.offset)
        {
            state.top = ScrollTop {
                line: head.line,
                offset: row_top,
            };
            return;
        }
        if head.line - state.top.line <= MAX_WALK {
            let mut above = -state.top.offset;
            for index in state.top.line..head.line {
                above += self.height(state, index);
            }
            if above + row_bottom <= state.view_height {
                return;
            }
        }
        self.align_bottom(state, head.line, row_bottom);
    }

    /// Scrolls so the point `bottom` pixels down line `index` sits at the
    /// bottom of the view.
    fn align_bottom(&self, state: &mut State, index: usize, bottom: f32) {
        let mut top_line = index;
        let mut total = bottom;
        while total < state.view_height {
            let Some(previous) = self.document.previous_shown_line(top_line) else {
                break;
            };
            top_line = previous;
            total += self.height(state, top_line);
        }
        state.top = ScrollTop {
            line: top_line,
            offset: (total - state.view_height).max(0.0),
        };
    }

    /// Scrolls by `pixels` (positive moves the text up), keeping at least one
    /// row of the last line with text in view, so the view never ends up
    /// on the blank lines a note closes with. A view the caret took into
    /// those lines goes no further down and comes up as any other.
    fn scroll_by(&self, state: &mut State, pixels: f32) {
        let Some(look) = state.look else { return };
        let mut top = state.top;
        top.offset += pixels;
        while top.offset < 0.0 {
            let Some(previous) = self.document.previous_shown_line(top.line) else {
                break;
            };
            top.line = previous;
            top.offset += self.height(state, top.line);
        }
        top.offset = top.offset.max(0.0);
        loop {
            let height = self.height(state, top.line);
            match self.document.next_shown_line(top.line) {
                Some(next) if top.offset >= height => {
                    top.offset -= height;
                    top.line = next;
                }
                _ => break,
            }
        }
        if pixels > 0.0 {
            let last = self.last_line_with_text();
            let end = ScrollTop {
                line: last,
                offset: (self.height(state, last) - look.row_height()).max(0.0),
            };
            if top.is_below(end) {
                top = if state.top.is_below(end) {
                    state.top
                } else {
                    end
                };
            }
        }
        state.top = top;
    }

    /// The last shown line that holds more than spaces, or the first line
    /// of a note that holds none.
    fn last_line_with_text(&self) -> usize {
        let mut line = self.document.last_shown_line();
        while self.document.line(line).trim().is_empty() {
            let Some(previous) = self.document.previous_shown_line(line) else {
                break;
            };
            line = previous;
        }
        line
    }

    /// Scrolls for a turn of the wheel with the pointer at `pointer`,
    /// given relative to the text area's corner: the note up or down, and
    /// a table too wide for the view sideways while the pointer is over
    /// it (D71), by a sideways turn or by any turn with Shift held.
    fn on_wheel(&self, state: &mut State, delta: mouse::ScrollDelta, pointer: Option<Point>) {
        let row = state
            .look
            .map_or(self.text_size * LINE_HEIGHT, |look| look.row_height());
        let (across, down) = match delta {
            mouse::ScrollDelta::Lines { x, y } => (-x * WHEEL_ROWS * row, -y * WHEEL_ROWS * row),
            mouse::ScrollDelta::Pixels { x, y } => (-x, -y),
        };
        let wide_table = pointer
            .and_then(|point| laid_line_at(state, self.document, point))
            .and_then(|(index, _)| state.lines[index].as_ref()?.row.as_ref())
            .map(|row| (row.table, row.scroll, row.grid.reach(state.text_width)))
            .filter(|(_, _, reach)| *reach > 0.0);
        let (across, down) = match wide_table {
            Some(_) if state.modifiers.shift() => (across + down, 0.0),
            _ => (across, down),
        };
        if let Some((table, scroll, reach)) = wide_table {
            state
                .table_scrolls
                .insert(table, (scroll + across).clamp(0.0, reach));
        }
        self.scroll_by(state, down);
        self.lay_out_visible(state);
    }

    /// Finds the document position under `point`, given relative to the text
    /// area's top-left corner. Points below the text map into the last line.
    fn position_at(&self, state: &mut State, point: Point) -> Position {
        let (index, local) = self.line_at(state, point);
        position_in_line(state, index, local)
    }

    /// Finds the line under `point`, given relative to the text area's
    /// top-left corner, and the point relative to that line's top-left
    /// corner. Points below the text map into the last line.
    fn line_at(&self, state: &mut State, point: Point) -> (usize, Point) {
        let last = self.document.last_shown_line();
        let mut top = -state.top.offset;
        let mut index = state.top.line;
        loop {
            let height = self.height(state, index);
            if point.y < top + height || index >= last {
                // A line under a pixel tall (a tiny text size) still clamps.
                let local = Point::new(
                    point.x.max(0.0),
                    (point.y - top).clamp(0.0, (height - 1.0).max(0.0)),
                );
                return (index, local);
            }
            top += height;
            index = self.document.next_shown_line(index).unwrap_or(last);
        }
    }

    /// Computes where moving the caret `steps` rows up or down lands, keeping
    /// the caret's horizontal position across moves.
    fn vertical_target(&self, state: &mut State, down: bool, steps: usize) -> Option<Position> {
        let look = state.look?;
        let head = self.document.head();
        self.lay_out(state, head.line);
        let x = match state.goal_x {
            Some((position, x)) if position == head => x,
            _ => {
                caret_in_line(state.lines[head.line].as_ref()?, head.byte, &look)
                    .0
                    .x
            }
        };
        let mut position = head;
        for _ in 0..steps {
            position = self.row_step(state, position, down, x, &look);
        }
        state.goal_x = Some((position, x));
        Some(position)
    }

    /// Moves one visual row up or down from `from`, to horizontal position `x`.
    fn row_step(
        &self,
        state: &mut State,
        from: Position,
        down: bool,
        x: f32,
        look: &Look,
    ) -> Position {
        self.lay_out(state, from.line);
        let Some(laid) = state.lines[from.line].as_ref() else {
            return from;
        };
        let (corner, row) = caret_in_line(laid, from.byte, look);
        // The rows to step through are those of the caret's own piece: a
        // cell's text, which may be shorter than its row of the grid.
        let (text_top, text_bottom) = laid.piece_of(from.byte).map_or((0.0, 0.0), |piece| {
            let top = piece.corner.y;
            (top, top + piece.paragraph.min_bounds().height)
        });

        if down {
            let below = corner.y + row + 1.0;
            if below < text_bottom - 1.0 {
                position_in_line(state, from.line, Point::new(x, below))
            } else if let Some(next) = self.line_with_text(state, from.line, true) {
                position_in_line(state, next, Point::new(x, 1.0))
            } else {
                Position::new(from.line, self.document.line(from.line).len())
            }
        } else if corner.y - text_top > 1.0 {
            position_in_line(state, from.line, Point::new(x, corner.y - 1.0))
        } else if let Some(previous) = self.line_with_text(state, from.line, false) {
            let above = state.lines[previous]
                .as_ref()
                .map_or(0.0, |laid| laid.text_height);
            position_in_line(state, previous, Point::new(x, above - 1.0))
        } else {
            Position::default()
        }
    }

    /// The nearest shown line under `from` (`down`) or above it that has
    /// text for a caret, laid out: a grid's `|---|` row, which shows
    /// nothing, is passed over.
    fn line_with_text(&self, state: &mut State, from: usize, down: bool) -> Option<usize> {
        let mut line = from;
        loop {
            line = if down {
                self.document.next_shown_line(line)?
            } else {
                self.document.previous_shown_line(line)?
            };
            self.lay_out(state, line);
            if state.lines[line]
                .as_ref()
                .is_some_and(|laid| !laid.pieces.is_empty())
            {
                return Some(line);
            }
        }
    }

    /// Applies one key binding from the standard text-editor key map.
    fn apply_binding(
        &self,
        binding: Binding<Message>,
        state: &mut State,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        match binding {
            Binding::Unfocus => state.is_focused = false,
            Binding::Copy => {
                if let Some(text) = self.document.selected_text() {
                    clipboard.write(clipboard::Kind::Standard, text);
                }
            }
            Binding::Cut => {
                if let Some(text) = self.document.selected_text() {
                    clipboard.write(clipboard::Kind::Standard, text);
                    self.publish(shell, Action::Backspace);
                }
            }
            Binding::Paste => {
                if let Some(text) = clipboard.read(clipboard::Kind::Standard) {
                    self.publish(shell, Action::Insert(text));
                }
            }
            Binding::Move(motion) => self.apply_motion(motion, false, state, shell),
            Binding::Select(motion) => self.apply_motion(motion, true, state, shell),
            Binding::SelectWord => self.publish(shell, Action::SelectWord),
            Binding::SelectLine => self.publish(shell, Action::SelectLine),
            Binding::SelectAll => self.publish(shell, Action::SelectAll),
            Binding::Insert(character) => {
                self.publish(shell, Action::Insert(character.to_string()));
            }
            Binding::Enter => self.publish(shell, Action::Enter),
            Binding::Backspace => self.publish(shell, Action::Backspace),
            Binding::Delete => self.publish(shell, Action::Delete),
            Binding::Sequence(bindings) => {
                for binding in bindings {
                    self.apply_binding(binding, state, clipboard, shell);
                }
            }
            Binding::Custom(message) => shell.publish(message),
        }
    }

    /// Carries out an editor command a shortcut ran: what the document
    /// performs as an action, the clipboard as the key map's own bindings
    /// would.
    fn run(
        &self,
        command: EditorCommand,
        state: &mut State,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        let binding = match command.step(self.document) {
            CommandStep::Perform(action) => return self.publish(shell, action),
            CommandStep::Copy { cut: true } => Binding::Cut,
            CommandStep::Copy { cut: false } => Binding::Copy,
            CommandStep::Paste => Binding::Paste,
            CommandStep::Nothing => return,
        };
        self.apply_binding(binding, state, clipboard, shell);
    }

    /// Turns a key-map motion into an action: text-only motions go to the
    /// document, vertical ones are resolved against the layout here.
    fn apply_motion(
        &self,
        motion: KeyMotion,
        select: bool,
        state: &mut State,
        shell: &mut Shell<'_, Message>,
    ) {
        let text_motion = match motion {
            KeyMotion::Left => Motion::Left,
            KeyMotion::Right => Motion::Right,
            KeyMotion::WordLeft => Motion::WordLeft,
            KeyMotion::WordRight => Motion::WordRight,
            KeyMotion::Home => Motion::LineStart,
            KeyMotion::End => Motion::LineEnd,
            KeyMotion::DocumentStart => Motion::DocumentStart,
            KeyMotion::DocumentEnd => Motion::DocumentEnd,
            KeyMotion::Up | KeyMotion::Down | KeyMotion::PageUp | KeyMotion::PageDown => {
                let page = state
                    .look
                    .map_or(1, |look| rows_per_page(state.view_height, &look));
                let (down, steps) = match motion {
                    KeyMotion::Up => (false, 1),
                    KeyMotion::Down => (true, 1),
                    KeyMotion::PageUp => (false, page),
                    _ => (true, page),
                };
                if let Some(position) = self.vertical_target(state, down, steps) {
                    self.publish(shell, Action::MoveTo { position, select });
                }
                return;
            }
        };
        self.publish(
            shell,
            Action::Move {
                motion: text_motion,
                select,
            },
        );
    }

    /// Returns the caret's rectangle in window coordinates, when its line is
    /// in view and laid out.
    fn caret_rectangle(&self, state: &State, text_origin: Point) -> Option<Rectangle> {
        let look = state.look?;
        let head = self.document.head();
        if head.line < state.top.line {
            return None;
        }
        let mut top = text_origin.y - state.top.offset;
        for index in state.top.line..head.line {
            top += state.lines.get(index)?.as_ref()?.height;
        }
        let laid = state.lines.get(head.line)?.as_ref()?;
        let (corner, height) = caret_in_line(laid, head.byte, &look);
        Some(Rectangle::new(
            Point::new(text_origin.x + corner.x, top + corner.y),
            Size::new(CARET_WIDTH, height),
        ))
    }

    /// Describes where the input method should place its window, and what
    /// it is composing.
    fn input_method<'b>(&self, state: &'b State, text_origin: Point) -> InputMethod<&'b str> {
        if !self.takes_keys(state) {
            return InputMethod::Disabled;
        }
        let row = state
            .look
            .map_or(self.text_size * LINE_HEIGHT, |look| look.row_height());
        let cursor = self
            .caret_rectangle(state, text_origin)
            .unwrap_or_else(|| Rectangle::new(text_origin, Size::new(CARET_WIDTH, row)));
        InputMethod::Enabled {
            cursor,
            purpose: input_method::Purpose::Normal,
            preedit: state.preedit.as_ref().map(input_method::Preedit::as_ref),
        }
    }

    /// Returns the top-left corner of the text area.
    fn text_origin(&self, bounds: Rectangle) -> Point {
        Point::new(bounds.x + self.padding.left, bounds.y + self.padding.top)
    }

    /// Handles a right press at `point` (window coordinates), which is
    /// where the app opens a menu for the editor: the caret goes there, so
    /// the menu acts on what was pressed, unless the press is on the
    /// selection, which stays for the menu to act on.
    fn on_right_press(
        &self,
        state: &mut State,
        point: Point,
        origin: Point,
        shell: &mut Shell<'_, Message>,
    ) {
        state.is_focused = true;
        state.is_dragging = false;
        let position = self.position_at(state, point - (origin - Point::ORIGIN));
        if !self.document.selection_holds(position) {
            self.publish(
                shell,
                Action::MoveTo {
                    position,
                    select: false,
                },
            );
        }
    }

    /// Handles a left click at `point` (window coordinates): ticks a task
    /// whose drawn checkbox it lands on (D51), follows a link when the
    /// editor follows links and the click calls for it, otherwise
    /// places the caret, or selects a word or line on a double or triple
    /// click.
    fn on_left_press(
        &self,
        state: &mut State,
        point: Point,
        origin: Point,
        shell: &mut Shell<'_, Message>,
    ) {
        state.is_focused = true;
        let click = mouse::Click::new(point, mouse::Button::Left, state.last_click);
        state.last_click = Some(click);
        if let Some(line) = self.fold_arrow_under(state, point - (origin - Point::ORIGIN)) {
            state.is_dragging = false;
            self.publish(shell, Action::ToggleFold { line });
            shell.capture_event();
            return;
        }
        if self.grab_scroll_bar(state, point - (origin - Point::ORIGIN)) {
            state.is_dragging = false;
            shell.request_redraw();
            shell.capture_event();
            return;
        }
        let (index, local) = self.line_at(state, point - (origin - Point::ORIGIN));
        if self.on_action.is_some()
            && click.kind() == mouse::click::Kind::Single
            && task_box_under(state, index, local)
        {
            state.is_dragging = false;
            self.publish(shell, Action::ToggleTask { line: index });
            shell.capture_event();
            return;
        }
        if let Some(on_follow) = &self.on_follow
            && click.kind() == mouse::click::Kind::Single
            && let Some(link) = self.followable_link(state, index, local)
        {
            state.is_dragging = false;
            shell.publish(on_follow(link));
            shell.capture_event();
            return;
        }
        let position = position_in_line(state, index, local);
        let (select, then) = match click.kind() {
            mouse::click::Kind::Single => (state.modifiers.shift(), None),
            mouse::click::Kind::Double => (false, Some(Action::SelectWord)),
            mouse::click::Kind::Triple => (false, Some(Action::SelectLine)),
        };
        // Only a single click starts a drag selection.
        state.is_dragging = then.is_none();
        self.publish(shell, Action::MoveTo { position, select });
        if let Some(action) = then {
            self.publish(shell, action);
        }
        shell.capture_event();
    }

    /// Takes hold of the scroll bar of a wide table under `point`, given
    /// relative to the text area's corner (D71), and tells whether one is
    /// there. A press on the thumb holds it where it was pressed; a press
    /// beside it brings the thumb's middle under the pointer.
    fn grab_scroll_bar(&self, state: &mut State, point: Point) -> bool {
        let Some((table, scroll)) = scroll_bar_under(state, self.document, point) else {
            return false;
        };
        let Some(kept) = state.grids.get(&table) else {
            return false;
        };
        let (left, width) = kept.grid.thumb(scroll, state.text_width);
        let grab = if (left..=left + width).contains(&point.x) {
            point.x - left
        } else {
            width / 2.0
        };
        state.bar_drag = Some(BarDrag { table, grab });
        self.drag_scroll_bar(state, point.x);
        true
    }

    /// Scrolls the table whose scroll bar the pointer holds, the pointer
    /// `x` pixels from the text area's left edge.
    fn drag_scroll_bar(&self, state: &mut State, x: f32) {
        let Some(drag) = state.bar_drag else { return };
        let Some(kept) = state.grids.get(&drag.table) else {
            return;
        };
        let scroll = kept
            .grid
            .scrolled_with_thumb_at(x - drag.grab, state.text_width);
        state.table_scrolls.insert(drag.table, scroll);
        self.lay_out_visible(state);
    }

    /// The line of the heading whose fold arrow is under `point`, given
    /// relative to the text area's corner (D58): the arrow sits in the
    /// margin left of the heading's first row, and the whole margin beside
    /// that row takes the click. `None` in a read-only editor. The click
    /// handler and the pointer's shape both ask this.
    fn fold_arrow_under(&self, state: &State, point: Point) -> Option<usize> {
        self.on_action.as_ref()?;
        let look = state.look?;
        let (index, local) = laid_line_at(state, self.document, point)?;
        self.document.fold_at(index)?;
        let laid = state.lines.get(index)?.as_ref()?;
        let (corner, height) = caret_in_line(laid, 0, &look);
        let beside_first_row = (corner.y..corner.y + height).contains(&local.y);
        (beside_first_row && (-self.padding.left..0.0).contains(&local.x)).then_some(index)
    }

    /// The link a click at `local` in line `index` follows (D33): one under
    /// the pointer in a rendered line, or in any line while Ctrl is held.
    /// `None` when the editor follows no links. The click handler and the
    /// pointer's shape both ask this, so the pointer turns to a hand exactly
    /// where a click would follow.
    fn followable_link(&self, state: &State, index: usize, local: Point) -> Option<Position> {
        if self.on_follow.is_none()
            || !(self.view_of(index) == LineView::Rendered || state.modifiers.command())
        {
            return None;
        }
        link_under(state, index, local)
    }

    /// Follows a link the app is dragging (D45): a move over the editor
    /// marks where it would land, and a release over the editor publishes
    /// the drop and focuses the editor. Returns whether the event belonged
    /// to the drag, so the editor's own handling skips it.
    fn follow_link_drag(
        &self,
        state: &mut State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
        shell: &mut Shell<'_, Message>,
    ) -> bool {
        let Some(on_link_drop) = &self.on_link_drop else {
            // A drag the app ended while the pointer was away leaves no mark.
            state.drop_target = None;
            return false;
        };
        let origin = self.text_origin(bounds);
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                state.drop_target = cursor
                    .position_over(bounds)
                    .map(|point| self.position_at(state, point - (origin - Point::ORIGIN)));
                shell.request_redraw();
                true
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                state.drop_target = None;
                state.is_dragging = false;
                if let Some(point) = cursor.position_over(bounds) {
                    let position = self.position_at(state, point - (origin - Point::ORIGIN));
                    state.is_focused = true;
                    shell.publish(on_link_drop(position));
                    shell.capture_event();
                }
                shell.request_redraw();
                true
            }
            _ => false,
        }
    }

    /// Handles a key press. A shortcut chord (Ctrl, Alt or Super held, a
    /// function key, or Tab) runs the editor command it is bound to, is left to the
    /// app when another command has it, and otherwise types its text where
    /// the keyboard layout types with those keys held. Other presses go
    /// through the standard text-editor key map.
    fn on_key_press(
        &self,
        state: &mut State,
        press: KeyPress,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        let typed: Option<String> = press.text.as_deref().map(|text| {
            text.chars()
                .filter(|character| !character.is_control())
                .collect()
        });
        if let Some(chord) = Chord::of_press(&press.key, press.physical_key, press.modifiers)
            .filter(Chord::is_shortcut)
        {
            match self.shortcuts.and_then(|shortcuts| shortcuts.get(&chord)) {
                Some(Shortcut::Editor(command)) => {
                    self.run(command, state, clipboard, shell);
                    shell.capture_event();
                }
                Some(Shortcut::Elsewhere) => {}
                None => {
                    if let Some(text) = typed.filter(|text| !text.is_empty())
                        && types_with(press.modifiers)
                    {
                        self.publish(shell, Action::Insert(text));
                        shell.capture_event();
                    }
                }
            }
        } else if let Some(binding) = Binding::from_key_press(press) {
            match (binding, typed) {
                // The key map keeps only the first character, but one press
                // can type several, as a dead key does before a letter it
                // doesn't combine with.
                (Binding::Insert(_), Some(text)) if text.chars().nth(1).is_some() => {
                    self.publish(shell, Action::Insert(text));
                }
                (binding, _) => self.apply_binding(binding, state, clipboard, shell),
            }
            shell.capture_event();
        }
    }

    /// Tracks input-method composition and inserts committed text.
    fn on_input_method(
        &self,
        state: &mut State,
        event: &input_method::Event,
        shell: &mut Shell<'_, Message>,
    ) {
        match event {
            input_method::Event::Opened => state.preedit = Some(input_method::Preedit::new()),
            input_method::Event::Preedit(content, selection) => {
                state.preedit = Some(input_method::Preedit {
                    content: content.clone(),
                    selection: selection.clone(),
                    text_size: Some(Pixels(self.text_size)),
                });
            }
            input_method::Event::Commit(text) => self.publish(shell, Action::Insert(text.clone())),
            input_method::Event::Closed => state.preedit = None,
        }
        shell.request_redraw();
        shell.capture_event();
    }
}

impl<Message> Widget<Message, cosmic::Theme, cosmic::Renderer> for LivePreview<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            is_focused: true,
            ..State::default()
        })
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn operate(
        &mut self,
        tree: &mut tree::Tree,
        layout: Layout<'_>,
        _renderer: &cosmic::Renderer,
        operation: &mut dyn Operation,
    ) {
        let state = tree.state.downcast_mut::<State>();
        operation.focusable(self.id.as_ref(), layout.bounds(), state);
    }

    fn layout(
        &mut self,
        tree: &mut tree::Tree,
        _renderer: &cosmic::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = limits.max();
        let state = tree.state.downcast_mut::<State>();
        // Another document starts at its top, with nothing carried over from
        // the last one but focus and the held modifier keys.
        if state.document != Some(self.document.id()) {
            *state = State {
                is_focused: state.is_focused,
                modifiers: state.modifiers,
                document: Some(self.document.id()),
                ..State::default()
            };
        }

        let text_width = (size.width - self.padding.x()).max(1.0);
        let look = Look::from_theme(&cosmic::theme::active(), self.text_size);
        // Sub-pixel width changes don't change wrapping enough to re-shape.
        if (state.text_width - text_width).abs() >= 0.5 || state.look != Some(look) {
            state.lines.clear();
            state.grids.clear();
            state.text_width = text_width;
            state.look = Some(look);
        }
        state.view_height = (size.height - self.padding.y()).max(1.0);
        state.lines.resize_with(self.document.line_count(), || None);
        state.top.line = state.top.line.min(self.document.line_count() - 1);

        let now = (self.document.revision(), self.document.head());
        if state.seen != Some(now) {
            if state.seen.is_some() {
                self.bring_caret_into_view(state);
            }
            state.seen = Some(now);
        }
        if let Some(reveal) = self.reveal
            && state.revealed != Some(reveal.ticket())
            && let Some(line) = reveal.line_in(self.document)
        {
            state.revealed = Some(reveal.ticket());
            state.top = ScrollTop { line, offset: 0.0 };
            state.is_focused = true;
        }
        // A section folded around the top of the view leaves its heading
        // there.
        if self.document.is_hidden(state.top.line) {
            state.top = ScrollTop {
                line: self
                    .document
                    .previous_shown_line(state.top.line)
                    .unwrap_or_default(),
                offset: 0.0,
            };
        }

        let end = self.lay_out_visible(state);
        state.drop_far_lines(state.top.line, end);
        layout::Node::new(size)
    }

    fn update(
        &mut self,
        tree: &mut tree::Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &cosmic::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        let origin = self.text_origin(bounds);

        if self.follow_link_drag(state, event, bounds, cursor, shell) {
            return;
        }

        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(point) = cursor.position_over(bounds) {
                    self.on_left_press(state, point, origin, shell);
                } else {
                    state.is_focused = false;
                    state.is_dragging = false;
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                if let Some(point) = cursor.position_over(bounds) {
                    self.on_right_press(state, point, origin, shell);
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) if state.bar_drag.is_some() => {
                self.drag_scroll_bar(state, position.x - origin.x);
                shell.request_redraw();
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) if state.is_dragging => {
                let position = self.position_at(state, *position - (origin - Point::ORIGIN));
                self.publish(
                    shell,
                    Action::MoveTo {
                        position,
                        select: true,
                    },
                );
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                state.is_dragging = false;
                state.bar_drag = None;
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(bounds) => {
                let pointer = cursor
                    .position()
                    .map(|point| point - (origin - Point::ORIGIN));
                self.on_wheel(state, *delta, pointer);
                shell.request_redraw();
                shell.capture_event();
            }
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                state.modifiers = *modifiers;
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                modified_key,
                physical_key,
                modifiers,
                text,
                ..
            }) if self.takes_keys(state) => {
                if self.shows_suggestions(state) {
                    state.suggestions.sync(self.suggestions);
                    match state
                        .suggestions
                        .press(key, *modifiers, self.suggestions.len())
                    {
                        Reaction::Ignored => {}
                        Reaction::Moved => {
                            shell.request_redraw();
                            shell.capture_event();
                            return;
                        }
                        Reaction::Report(event) => {
                            if let Some(on_suggestion) = &self.on_suggestion {
                                shell.publish(on_suggestion(event));
                            }
                            shell.capture_event();
                            return;
                        }
                    }
                }
                let press = KeyPress {
                    key: key.clone(),
                    modified_key: modified_key.clone(),
                    physical_key: *physical_key,
                    modifiers: *modifiers,
                    text: text.clone(),
                    status: Status::Focused {
                        is_hovered: cursor.is_over(bounds),
                    },
                };
                self.on_key_press(state, press, clipboard, shell);
            }
            Event::InputMethod(event) if self.takes_keys(state) => {
                self.on_input_method(state, event, shell);
            }
            Event::Window(window::Event::RedrawRequested(_)) => {
                shell.request_input_method(&self.input_method(state, origin));
            }
            _ => {}
        }
    }

    fn draw(
        &self,
        tree: &tree::Tree,
        renderer: &mut cosmic::Renderer,
        _theme: &cosmic::Theme,
        defaults: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let Some(look) = state.look else { return };
        let bounds = layout.bounds();
        let text_area = bounds.shrink(self.padding);
        let head = self.document.head();
        let selects_cells = self.document.selected_cells().is_some();
        let is_composing = state
            .preedit
            .as_ref()
            .is_some_and(|p| !p.content.is_empty());
        // A drag cancelled by a key leaves the target behind until the next
        // event reaches the editor, so only a drag under way draws it.
        let drop_target = self.on_link_drop.as_ref().and(state.drop_target);

        let frame = Frame {
            look,
            text_area,
            bounds,
            text_color: defaults.text_color,
            caret: (self.has_keyboard && state.is_focused && !is_composing && !selects_cells)
                .then_some(head),
            drop_target,
        };
        renderer.with_layer(bounds, |renderer| {
            let mut top = text_area.y - state.top.offset;
            let mut index = state.top.line;
            while top < bounds.y + bounds.height {
                let Some(Some(laid)) = state.lines.get(index) else {
                    break;
                };
                let origin = Point::new(text_area.x, top);
                // A grid wider than the view is cut off at the view's
                // sides, wherever it is scrolled to.
                let is_wide = laid
                    .row
                    .as_ref()
                    .is_some_and(|row| row.grid.reach(text_area.width) > 0.0);
                if is_wide {
                    let row = Rectangle::new(origin, Size::new(text_area.width, laid.height));
                    if let Some(clip) = row.intersection(&bounds) {
                        renderer.with_layer(clip, |renderer| {
                            self.draw_line(renderer, &frame, laid, index, origin);
                        });
                    }
                } else {
                    self.draw_line(renderer, &frame, laid, index, origin);
                }
                top += laid.height;
                let Some(next) = self.document.next_shown_line(index) else {
                    break;
                };
                index = next;
            }
        });
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut tree::Tree,
        layout: Layout<'b>,
        _renderer: &cosmic::Renderer,
        _viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, cosmic::Theme, cosmic::Renderer>> {
        let state = tree.state.downcast_mut::<State>();
        if !self.shows_suggestions(state) {
            return None;
        }
        let on_event = self.on_suggestion.as_deref()?;
        let caret = self.caret_rectangle(state, self.text_origin(layout.bounds()) + translation)?;
        state.suggestions.sync(self.suggestions);
        Some(overlay::Element::new(Box::new(Popup {
            items: self.suggestions,
            state: &mut state.suggestions,
            on_event,
            caret,
            text_size: self.text_size,
        })))
    }

    fn mouse_interaction(
        &self,
        tree: &tree::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &cosmic::Renderer,
    ) -> mouse::Interaction {
        let bounds = layout.bounds();
        let Some(point) = cursor.position_over(bounds) else {
            return mouse::Interaction::default();
        };
        if self.on_link_drop.is_some() {
            return mouse::Interaction::Copy;
        }
        let state = tree.state.downcast_ref::<State>();
        let origin = self.text_origin(bounds);
        let in_text = point - (origin - Point::ORIGIN);
        if self.fold_arrow_under(state, in_text).is_some() {
            return mouse::Interaction::Pointer;
        }
        // A scroll bar is no text: the plain pointer shows over it.
        if state.bar_drag.is_some() || scroll_bar_under(state, self.document, in_text).is_some() {
            return mouse::Interaction::default();
        }
        let under = laid_line_at(state, self.document, in_text);
        let over_link = under
            .and_then(|(index, local)| self.followable_link(state, index, local))
            .is_some();
        let over_task_box = self.on_action.is_some()
            && under.is_some_and(|(index, local)| task_box_under(state, index, local));
        if over_link || over_task_box {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::Text
        }
    }
}

impl<'a, Message: 'a> From<LivePreview<'a, Message>> for cosmic::Element<'a, Message> {
    fn from(widget: LivePreview<'a, Message>) -> Self {
        Self::new(widget)
    }
}

impl Focusable for State {
    fn is_focused(&self) -> bool {
        self.is_focused
    }

    fn focus(&mut self) {
        self.is_focused = true;
    }

    fn unfocus(&mut self) {
        self.is_focused = false;
    }
}

/// The widget's persistent state between frames.
#[derive(Default)]
struct State {
    /// The document this state belongs to.
    document: Option<DocumentId>,
    is_focused: bool,
    /// Laid-out lines by line index; `None` marks a line outside the
    /// laid-out window.
    lines: Vec<Option<LaidOutLine>>,
    /// The grids of the tables laid out, by each table's number among the
    /// note's tables (D71).
    grids: HashMap<usize, KeptGrid>,
    /// How far each table wider than the view is scrolled sideways, in
    /// pixels, by the table's number among the note's tables (D71).
    table_scrolls: HashMap<usize, f32>,
    /// Width the lines were laid out for.
    text_width: f32,
    /// Height of the text area.
    view_height: f32,
    /// Theme colours and sizes the lines were laid out with.
    look: Option<Look>,
    top: ScrollTop,
    /// Document revision and caret at the last layout, to notice changes.
    seen: Option<(u64, Position)>,
    /// The ticket of the last request to show a line that was answered.
    revealed: Option<u64>,
    /// Where the last vertical move landed and the horizontal position it
    /// keeps; reused only while the caret is still there.
    goal_x: Option<(Position, f32)>,
    last_click: Option<mouse::Click>,
    is_dragging: bool,
    modifiers: keyboard::Modifiers,
    /// Text the input method is composing, shown by the toolkit.
    preedit: Option<input_method::Preedit>,
    /// The suggestion list's selection.
    suggestions: ListState,
    /// Where a link dragged over the editor would land (D45).
    drop_target: Option<Position>,
    /// The scroll bar of a wide table the pointer drags, while it does.
    bar_drag: Option<BarDrag>,
}

impl State {
    /// Drops laid-out lines far from the visible range `first..end`, so memory
    /// stays bounded on long notes.
    fn drop_far_lines(&mut self, first: usize, end: usize) {
        let keep = first.saturating_sub(KEEP_BEYOND_VIEW)..end.saturating_add(KEEP_BEYOND_VIEW);
        for (index, line) in self.lines.iter_mut().enumerate() {
            if !keep.contains(&index) {
                *line = None;
            }
        }
    }
}

/// Whether a press with `modifiers` held types its text when no shortcut
/// has it: with Alt (Option on macOS types accented letters) and with
/// Ctrl+Alt (as Windows reports the right Alt key on many layouts), never
/// with Ctrl alone or Super.
fn types_with(modifiers: keyboard::Modifiers) -> bool {
    !modifiers.logo() && (!modifiers.control() || modifiers.alt())
}

/// The scroll position, anchored to the line at the top of the view.
#[derive(Debug, Clone, Copy, Default)]
struct ScrollTop {
    /// Index of the line at the top of the view.
    line: usize,
    /// How many pixels of that line are above the view.
    offset: f32,
}

impl ScrollTop {
    /// Whether this position shows the note from further down than `other`.
    fn is_below(self, other: Self) -> bool {
        self.line > other.line || (self.line == other.line && self.offset > other.offset)
    }
}

/// How many rows of a table are measured for its columns' widths (D71), so
/// a table of any length costs a bounded amount of shaping.
const MEASURED_ROWS: usize = 100;

/// A table's grid as last worked out, kept while its rows' text is the
/// same.
struct KeptGrid {
    /// The document's revision the grid was last checked against.
    revision: u64,
    /// The cell whose source the grid was measured with, as line and
    /// column, when the cell in use holds markup.
    revealed: Option<(usize, usize)>,
    /// What the grid was measured from: a hash of its measured rows' text
    /// and styles.
    key: u64,
    grid: Grid,
}

/// A piece of a line's text shaped on its own: the whole line, or one cell
/// of a table row (D71). Kept with the display form it was shaped from.
struct TextPiece {
    /// The piece's bytes in its line.
    source: Range<usize>,
    display: DisplayLine,
    paragraph: Paragraph,
    /// The piece's top-left corner within its line.
    corner: Point,
}

impl TextPiece {
    /// The shown byte, within the piece, of the line's source byte `byte`;
    /// a byte outside the piece counts as the piece's nearer end.
    fn shown_at(&self, byte: usize) -> usize {
        let within = byte.clamp(self.source.start, self.source.end);
        self.display.to_display(within - self.source.start)
    }

    /// The line's source byte that shown byte `shown` of the piece shows.
    fn source_at(&self, shown: usize) -> usize {
        self.source.start + self.display.to_source(shown)
    }

    /// `rect`, given within the piece, as it lies within the line.
    fn placed(&self, rect: Rectangle) -> Rectangle {
        Rectangle::new(
            Point::new(self.corner.x + rect.x, self.corner.y + rect.y),
            rect.size(),
        )
    }

    /// `point`, given within the line, as it lies within the piece.
    fn local(&self, point: Point) -> Point {
        Point::new(point.x - self.corner.x, point.y - self.corner.y)
    }
}

/// What one drawing of the editor holds for every line it draws.
struct Frame {
    look: Look,
    /// Where the text goes: the editor's bounds within its padding.
    text_area: Rectangle,
    /// The editor's bounds.
    bounds: Rectangle,
    text_color: Color,
    /// Where the caret draws, when it does.
    caret: Option<Position>,
    /// Where a link dragged over the editor would land (D45), while one
    /// is.
    drop_target: Option<Position>,
}

/// The grid a line is a row of, when it draws as one (D71).
struct GridRow {
    grid: Grid,
    kind: RowKind,
    /// The row's height in the grid, without what shows under it.
    height: f32,
    /// The table's number among the note's tables.
    table: usize,
    /// How far the grid is scrolled sideways: the row's pieces sit that
    /// far left of where the grid places them.
    scroll: f32,
    /// Whether the row is the table's last, under which a grid wider
    /// than the view has its scroll bar.
    ends_table: bool,
}

impl GridRow {
    /// How tall the strip under the row is in a view `view` pixels wide:
    /// the scroll bar's, under the last row of a grid wider than the
    /// view, and nothing elsewhere.
    fn bar_height(&self, view: f32) -> f32 {
        if self.ends_table && self.grid.reach(view) > 0.0 {
            SCROLL_BAR_HEIGHT
        } else {
            0.0
        }
    }
}

/// A table's scroll bar held by the pointer (D71).
#[derive(Debug, Clone, Copy)]
struct BarDrag {
    /// The table's number among the note's tables.
    table: usize,
    /// How far into the thumb the pointer holds it, in pixels.
    grab: f32,
}

/// A line shaped for drawing.
struct LaidOutLine {
    /// The line's text: one piece for a whole line, one per cell for a row
    /// of a grid, none for a grid's `|---|` row.
    pieces: Vec<TextPiece>,
    /// The grid the line is a row of, when it draws as one.
    row: Option<GridRow>,
    /// The height of the line's text at its top: none for a rendered line
    /// that shows only embeds, the whole row for a row of a grid.
    text_height: f32,
    /// What each of the line's embeds showed when it was laid out.
    embed_keys: Vec<EmbedKey>,
    /// The line's embeds, under its text (D55).
    embeds: Vec<LaidEmbed>,
    /// The whole line's height: its text and its embeds.
    height: f32,
}

impl LaidOutLine {
    /// Moves a grid's row to where its grid scrolled `scroll` pixels
    /// sideways shows it; a line that is no row stays.
    fn scroll_to(&mut self, scroll: f32) {
        if let Some(row) = &mut self.row {
            let moved = row.scroll - scroll;
            for piece in &mut self.pieces {
                piece.corner.x += moved;
            }
            row.scroll = scroll;
        }
    }

    /// The line's one piece, when it is laid out whole.
    fn whole(&self) -> Option<&TextPiece> {
        match self.row {
            Some(_) => None,
            None => self.pieces.first(),
        }
    }

    /// The piece that holds source byte `byte` of the line: the first
    /// whose bytes take it in, ends included; for a byte between pieces
    /// the last that starts before it, else the first.
    fn piece_of(&self, byte: usize) -> Option<&TextPiece> {
        self.pieces
            .iter()
            .find(|piece| piece.source.start <= byte && byte <= piece.source.end)
            .or_else(|| {
                self.pieces
                    .iter()
                    .rev()
                    .find(|piece| piece.source.start <= byte)
            })
            .or(self.pieces.first())
    }

    /// The piece a point `x` pixels from the line's left edge belongs to:
    /// the cell of the column it is in, or the whole line.
    fn piece_at(&self, x: f32) -> Option<&TextPiece> {
        match &self.row {
            Some(row) => self.pieces.get(row.grid.column_at(x + row.scroll)?),
            None => self.pieces.first(),
        }
    }
}

/// The colours and text size baked into laid-out lines, from the theme.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Look {
    text_size: f32,
    syntax: Color,
    link: Color,
    code_background: Color,
    /// Colours for the kinds of highlighted code (D50).
    code: CodeColours,
    selection: Color,
    /// Text the app marks, such as what a search found.
    mark: Color,
    caret: Color,
    /// A task's checkbox (D51): the outline of an open one, and the fill
    /// and tick of a done one.
    task_border: Color,
    task_fill: Color,
    task_tick: Color,
    /// The rules of a table's grid (D71).
    table_rule: Color,
}

impl Look {
    /// The colour of a callout's bar and kind word (D90), from the
    /// colours highlighted code already takes from the theme; `None` for
    /// text of no callout and for a callout of a kind without a colour
    /// of its own, which read as a plain quote does.
    fn callout(&self, callout: Callout) -> Option<Color> {
        match callout {
            Callout::None | Callout::Other => None,
            Callout::Info => Some(self.link),
            Callout::Success => Some(self.code.inserted),
            Callout::Warning => Some(self.code.number),
            Callout::Danger => Some(self.code.deleted),
        }
    }
}

/// The colour of each kind of highlighted code, from the COSMIC palette's
/// accent colours (D50): the dark theme's are light and the light theme's
/// dark, so code reads in both and follows the user's theme.
#[derive(Debug, Clone, Copy, PartialEq)]
struct CodeColours {
    comment: Color,
    string: Color,
    escape: Color,
    number: Color,
    keyword: Color,
    operator: Color,
    type_name: Color,
    function: Color,
    macro_name: Color,
    tag: Color,
    inserted: Color,
    deleted: Color,
}

impl CodeColours {
    /// The colour for code of `kind`; `None` keeps the text colour.
    fn of(&self, kind: TokenKind) -> Option<Color> {
        Some(match kind {
            TokenKind::Plain => return None,
            TokenKind::Comment => self.comment,
            TokenKind::String => self.string,
            TokenKind::Escape => self.escape,
            TokenKind::Operator => self.operator,
            TokenKind::Number | TokenKind::Constant | TokenKind::Attribute => self.number,
            TokenKind::Keyword => self.keyword,
            TokenKind::Type => self.type_name,
            TokenKind::Function | TokenKind::Heading => self.function,
            TokenKind::Macro => self.macro_name,
            TokenKind::Tag => self.tag,
            TokenKind::Deleted => self.deleted,
            TokenKind::Inserted => self.inserted,
        })
    }
}

impl Look {
    /// Derives the look from a COSMIC theme.
    fn from_theme(theme: &cosmic::Theme, text_size: f32) -> Self {
        let palette = theme.cosmic();
        let text = Color::from(palette.on_bg_color());
        let accent = Color::from(palette.accent_color());
        let colours = &palette.palette;
        let syntax = Color { a: 0.45, ..text };
        Self {
            text_size,
            syntax,
            link: Color::from(palette.accent_text_color()),
            code_background: Color { a: 0.08, ..text },
            code: CodeColours {
                comment: Color { a: 0.6, ..text },
                string: Color::from(colours.accent_green),
                escape: Color::from(colours.accent_pink),
                number: Color::from(colours.accent_orange),
                keyword: Color::from(colours.accent_purple),
                operator: Color::from(colours.accent_pink),
                type_name: Color::from(colours.accent_yellow),
                function: Color::from(colours.accent_blue),
                macro_name: Color::from(colours.accent_indigo),
                tag: Color::from(colours.accent_red),
                inserted: Color::from(colours.accent_green),
                deleted: Color::from(colours.accent_red),
            },
            selection: Color { a: 0.3, ..accent },
            mark: Color {
                a: 0.35,
                ..Color::from(colours.accent_yellow)
            },
            caret: text,
            task_border: Color { a: 0.6, ..text },
            task_fill: accent,
            task_tick: Color::from(palette.on_accent_color()),
            table_rule: Color { a: 0.2, ..text },
        }
    }

    /// The sizes of a table's grid (D71), in step with the text size.
    fn table_spacing(&self) -> Spacing {
        Spacing {
            pad: (self.text_size * 0.6).round(),
            rule: 1.0,
            least: (self.text_size * 4.0).round(),
        }
    }

    /// The space above and below a table cell's text.
    fn cell_pad_y(&self) -> f32 {
        (self.text_size * 0.25).round()
    }

    /// Height of one row of body text.
    fn row_height(&self) -> f32 {
        self.text_size * LINE_HEIGHT
    }

    /// Font size for text with `style`.
    fn size_of(&self, style: TextStyle) -> f32 {
        self.text_size * heading_scale(style.heading)
    }
}

/// How much larger than body text a heading of `level` is (0 for body text).
fn heading_scale(level: u8) -> f32 {
    match level {
        1 => 1.8,
        2 => 1.5,
        3 => 1.3,
        4 => 1.15,
        _ => 1.0,
    }
}

/// Shapes the text of an embedded note (D95) into one paragraph per line
/// of it, `width` pixels wide, each as the editor shows a line away from
/// the caret: syntax hidden, headings, lists, quotes and links styled.
/// What the text itself embeds is not shown.
fn shape_note(text: &str, look: &Look, width: f32) -> Vec<Paragraph> {
    let lines: Vec<String> = note_lines(text).map(str::to_owned).collect();
    let styling = style_lines(&lines, &mut CodeHighlights::default());
    lines
        .iter()
        .zip(&styling.bytes)
        .map(|(line, styles)| {
            shape(
                &DisplayLine::new(line, styles, LineView::Rendered),
                look,
                width,
            )
        })
        .collect()
}

/// Shapes a display line into a paragraph `width` pixels wide.
fn shape(display: &DisplayLine, look: &Look, width: f32) -> Paragraph {
    let spans: Vec<text::Span<'_, (), Font>> = display
        .runs()
        .iter()
        .map(|run| span_for(&display.text()[run.range.clone()], run.style, look))
        .collect();
    Paragraph::with_spans(text::Text {
        content: spans.as_slice(),
        bounds: Size::new(width, f32::INFINITY),
        size: Pixels(look.text_size),
        line_height: text::LineHeight::Relative(LINE_HEIGHT),
        font: cosmic::font::default(),
        align_x: text::Alignment::Default,
        align_y: alignment::Vertical::Top,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::WordOrGlyph,
        ellipsize: text::Ellipsize::None,
    })
}

/// Builds the text span for one styled run.
fn span_for<'a>(text: &'a str, style: TextStyle, look: &Look) -> text::Span<'a, (), Font> {
    let mut font = if style.code || style.code_block {
        cosmic::font::mono()
    } else {
        cosmic::font::default()
    };
    if style.strong
        || style.heading > 0
        || style.token == TokenKind::Heading
        || style.table == TablePart::Header
    {
        font.weight = font::Weight::Bold;
    }
    if style.emphasis || style.token == TokenKind::Comment {
        font.style = font::Style::Italic;
    }
    let mut span = text::Span::new(text).font(font);
    if style.heading > 0 {
        span = span.size(look.size_of(style));
    }
    if let Some(colour) = look.callout(style.callout) {
        span = span.color(colour);
    } else if style.markup
        || style.fence_info
        || style.task_done
        || style.quote_marker
        || style.table == TablePart::Rule
        || style.list_marker != ListMarker::None
    {
        span = span.color(look.syntax);
    } else if style.link {
        span = span.color(look.link);
    } else if let Some(colour) = look.code.of(style.token) {
        span = span.color(colour);
    }
    span
}

/// Finds the position under `local`, given relative to line `index`'s top-left
/// corner. Expects the line laid out; an unlaid line resolves to its start.
fn position_in_line(state: &State, index: usize, local: Point) -> Position {
    let Some(laid) = &state.lines[index] else {
        return Position::new(index, 0);
    };
    // Below the text, on the line's embeds, is the end of the line.
    let is_below = local.y >= laid.text_height;
    let piece = if is_below {
        laid.pieces.last()
    } else {
        laid.piece_at(local.x)
    };
    let Some(piece) = piece else {
        return Position::new(index, 0);
    };
    let end = piece.display.text().len();
    let shown = if is_below {
        end
    } else {
        // A cell's text is shorter than its row when the padding or a
        // taller cell beside it makes the row: a point above or below the
        // text counts as on its first or last row.
        let within = piece.local(local);
        let last_row = (piece.paragraph.min_bounds().height - 1.0).max(0.0);
        piece
            .paragraph
            .hit_test(Point::new(within.x, within.y.clamp(0.0, last_row)))
            .map_or(end, text::Hit::cursor)
    };
    Position::new(index, piece.source_at(shown))
}

/// The scroll bar of a wide table under `point`, given relative to the
/// text area's corner (D71): the table's number and how far it is
/// scrolled. The bar is the strip under the table's last row. The press
/// handler and the pointer's shape both ask this.
fn scroll_bar_under(state: &State, document: &Document, point: Point) -> Option<(usize, f32)> {
    let (index, local) = laid_line_at(state, document, point)?;
    let row = state.lines[index].as_ref()?.row.as_ref()?;
    let strip = row.height..row.height + row.bar_height(state.text_width);
    strip.contains(&local.y).then_some((row.table, row.scroll))
}

/// Scrolls the grid that the laid-out line of the caret `head` is a row
/// of sideways (D71), as little as brings the caret's cell into view.
/// Its other rows follow when they are next laid out.
fn bring_cell_into_view(state: &mut State, head: Position, look: &Look) {
    let Some(laid) = state.lines.get_mut(head.line).and_then(Option::as_mut) else {
        return;
    };
    let Some(row) = laid.row.as_ref().filter(|_| !laid.pieces.is_empty()) else {
        return;
    };
    let (corner, _) = caret_in_line(laid, head.byte, look);
    let scroll = row
        .grid
        .scrolled_to_show(corner.x + row.scroll, row.scroll, state.text_width);
    state.table_scrolls.insert(row.table, scroll);
    laid.scroll_to(scroll);
}

/// The laid-out line of `document` under `point` (relative to the text
/// area's corner) and the point within that line; `None` below the last
/// laid-out line or above the view. Lines in view are always laid out, so
/// this reads what is shown without laying anything out; lines folded away
/// are passed over.
fn laid_line_at(state: &State, document: &Document, point: Point) -> Option<(usize, Point)> {
    let mut top = -state.top.offset;
    let mut index = state.top.line;
    loop {
        let laid = state.lines.get(index)?.as_ref()?;
        if point.y < top + laid.height {
            return (point.y >= top).then(|| (index, Point::new(point.x, point.y - top)));
        }
        top += laid.height;
        index = document.next_shown_line(index)?;
    }
}

/// The link under `local`, given relative to line `index`'s top-left
/// corner, as the source position where its shown text starts; `None` when
/// the point is over no link or the line is not laid out. The point is
/// tested against the rectangles each link run covers, so a click beside a
/// link, or on a wrapped row's other end, is not on it.
fn link_under(state: &State, index: usize, local: Point) -> Option<Position> {
    let laid = state.lines.get(index)?.as_ref()?;
    laid.pieces.iter().find_map(|piece| {
        let within = piece.local(local);
        piece
            .display
            .runs()
            .iter()
            .enumerate()
            .find(|(span, run)| {
                run.style.link
                    && piece
                        .paragraph
                        .span_bounds(*span)
                        .iter()
                        .any(|rect| rect.contains(within))
            })
            .map(|(_, run)| Position::new(index, piece.source_at(run.range.start)))
    })
}

/// How many body rows Page Up/Down moves: a view's worth less one row of
/// overlap for context, and at least one.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "both heights are positive, and the quotient is a small row count"
)]
fn rows_per_page(view_height: f32, look: &Look) -> usize {
    ((view_height / look.row_height()).floor() as usize)
        .saturating_sub(1)
        .max(1)
}

/// Returns the caret's top-left corner relative to its line's top-left corner,
/// and the caret's height, for source byte `byte` of a laid-out line.
fn caret_in_line(laid: &LaidOutLine, byte: usize, look: &Look) -> (Point, f32) {
    let Some(piece) = laid.piece_of(byte) else {
        return (Point::ORIGIN, look.row_height());
    };
    let shown = piece.shown_at(byte);
    let corner = piece
        .paragraph
        .cursor_position(0, shown, text::Affinity::Before)
        .unwrap_or(Point::ORIGIN);
    let height = look.size_of(piece.display.style_before(shown)) * LINE_HEIGHT;
    (
        piece.placed(Rectangle::new(corner, Size::ZERO)).position(),
        height,
    )
}

/// Draws a line's `embeds` under its text, the line's top-left corner at
/// `origin`: images scaled to their laid-out size, notices in
/// `notice_colour`, an embedded note's lines in `text_colour` beside a
/// bar in `notice_colour`, all clipped to `text_area`.
fn draw_embeds(
    renderer: &mut cosmic::Renderer,
    embeds: &[LaidEmbed],
    origin: Point,
    notice_colour: Color,
    text_colour: Color,
    text_area: Rectangle,
) {
    for embed in embeds {
        let area = Rectangle::new(Point::new(origin.x, origin.y + embed.top), embed.size);
        match &embed.shown {
            Shown::Image(handle) => renderer.draw_image(
                image::Image::new(handle.clone()).filter_method(image::FilterMethod::Linear),
                area,
                text_area,
            ),
            Shown::Notice(paragraph) => {
                renderer.fill_paragraph(paragraph, area.position(), notice_colour, text_area);
            }
            Shown::Note(rows) => {
                if let Some(bar) = Rectangle::new(
                    area.position(),
                    Size::new(embed_view::NOTE_BAR_WIDTH, area.height),
                )
                .intersection(&text_area)
                {
                    fill(renderer, bar, notice_colour);
                }
                for (top, paragraph) in rows {
                    let corner = Point::new(area.x + embed_view::NOTE_INDENT, area.y + top);
                    renderer.fill_paragraph(paragraph, corner, text_colour, text_area);
                }
            }
        }
    }
}

/// Fills a rectangle with a solid colour.
/// How far a code block's shading reaches past the text on either side,
/// into the editor's padding, so its code doesn't touch the box's edge.
const CODE_BOX_REACH: f32 = 8.0;

/// The corner radius of a code block's shaded box.
const CODE_BOX_RADIUS: f32 = 6.0;

/// The shaded box behind one line of a code block whose top is at `top`:
/// the text area's width plus up to [`CODE_BOX_REACH`] of padding each
/// side.
fn code_box(text_area: Rectangle, padding: &Padding, top: f32, height: f32) -> Rectangle {
    let left = padding.left.min(CODE_BOX_REACH);
    let right = padding.right.min(CODE_BOX_REACH);
    Rectangle::new(
        Point::new(text_area.x - left, top),
        Size::new(text_area.width + left + right, height),
    )
}

/// Rounds a code block's box at its first line's top and its last line's
/// bottom, so the lines draw as one box.
fn code_corners(line: CodeLine) -> cosmic::iced::border::Radius {
    let top = if line.is_first { CODE_BOX_RADIUS } else { 0.0 };
    let bottom = if line.is_last { CODE_BOX_RADIUS } else { 0.0 };
    cosmic::iced::border::Radius {
        top_left: top,
        top_right: top,
        bottom_right: bottom,
        bottom_left: bottom,
    }
}

/// Fills `bounds` with `color`, its corners rounded by `radius`.
/// The run of `laid` that shows a task's checkbox, by its piece and span
/// index, with the task's state; `None` on a line without one or showing
/// its source.
fn task_box_of(laid: &LaidOutLine) -> Option<(&TextPiece, usize, TaskBox)> {
    let piece = laid.whole()?;
    let text = piece.display.text();
    piece
        .display
        .runs()
        .iter()
        .enumerate()
        .find(|(_, run)| {
            run.style.task != TaskBox::None && text[run.range.clone()].starts_with(TASK_BOX)
        })
        .map(|(span, run)| (piece, span, run.style.task))
}

/// Whether `local`, relative to line `index`'s top-left corner, lies on
/// the line's drawn checkbox.
fn task_box_under(state: &State, index: usize, local: Point) -> bool {
    let Some(Some(laid)) = state.lines.get(index) else {
        return false;
    };
    task_box_of(laid).is_some_and(|(piece, span, _)| {
        piece
            .paragraph
            .span_bounds(span)
            .iter()
            .any(|rect| rect.contains(local))
    })
}

/// How much of its em-wide stand-in a checkbox's side takes.
const TASK_BOX_SHARE: f32 = 0.8;

/// Draws a task's checkbox centred in `area`, the stand-in's bounds: an
/// outline while open, and filled with COSMIC's tick when done.
fn draw_task_box(renderer: &mut cosmic::Renderer, look: &Look, area: Rectangle, task: TaskBox) {
    let side = (look.text_size * TASK_BOX_SHARE)
        .min(area.width)
        .min(area.height);
    let bounds = Rectangle::new(
        Point::new(
            area.x + (area.width - side) / 2.0,
            area.y + (area.height - side) / 2.0,
        ),
        Size::new(side, side),
    );
    let done = task == TaskBox::Done;
    renderer.fill_quad(
        renderer::Quad {
            bounds,
            border: cosmic::iced::Border {
                radius: (side * 0.25).into(),
                width: if done { 0.0 } else { 1.5 },
                color: look.task_border,
            },
            ..renderer::Quad::default()
        },
        if done {
            look.task_fill
        } else {
            Color::TRANSPARENT
        },
    );
    if done && let Some(tick) = tick() {
        renderer.draw_svg(
            svg::Svg::new(tick.clone()).color(look.task_tick),
            bounds,
            bounds,
        );
    }
}

/// Draws the lines `fill_paragraph` leaves out of the line `laid` whose
/// corner is at `origin`: under links, and through struck-out text and
/// done tasks.
fn draw_text_lines(
    renderer: &mut cosmic::Renderer,
    laid: &LaidOutLine,
    origin: Point,
    look: &Look,
    text_color: Color,
) {
    for piece in &laid.pieces {
        for (span, run) in piece.display.runs().iter().enumerate() {
            if run.style.markup
                || !(run.style.link || run.style.strikethrough || run.style.task_done)
            {
                continue;
            }
            let (height_share, color) = if run.style.link {
                (0.78, look.link)
            } else if run.style.task_done {
                (0.52, look.syntax)
            } else {
                (0.52, text_color)
            };
            for rect in piece.paragraph.span_bounds(span) {
                let rect = piece.placed(rect);
                let line = Rectangle::new(
                    Point::new(
                        origin.x + rect.x,
                        origin.y + rect.y + rect.height * height_share,
                    ),
                    Size::new(rect.width, 1.0),
                );
                fill(renderer, line, color);
            }
        }
    }
}

/// Draws the part of a table's grid that the row `row` holds, the row's
/// top-left corner at `origin` in a view `view` pixels wide (D71): the
/// rules beside each cell and under the row, and for the header its shade
/// and the rule over it; the `|---|` row has none of these. Under the
/// last row of a grid wider than the view goes the grid's scroll bar.
fn draw_grid_row(
    renderer: &mut cosmic::Renderer,
    row: &GridRow,
    origin: Point,
    view: f32,
    look: &Look,
) {
    let rule = look.table_spacing().rule;
    let width = row.grid.width();
    let height = row.height;
    let corner = Point::new(origin.x - row.scroll, origin.y);
    if row.kind == RowKind::Header {
        let shade = Rectangle::new(corner, Size::new(width, height));
        fill(renderer, shade, look.code_background);
        fill(
            renderer,
            Rectangle::new(corner, Size::new(width, rule)),
            look.table_rule,
        );
    }
    if row.kind != RowKind::Rule {
        for left in row.grid.rules() {
            let beside = Rectangle::new(
                Point::new(corner.x + left, corner.y),
                Size::new(rule, height),
            );
            fill(renderer, beside, look.table_rule);
        }
        let under = Rectangle::new(
            Point::new(corner.x, corner.y + height - rule),
            Size::new(width, rule),
        );
        fill(renderer, under, look.table_rule);
    }
    let strip = row.bar_height(view);
    if strip > 0.0 {
        let (left, thumb_width) = row.grid.thumb(row.scroll, view);
        let top = origin.y + height + (strip - SCROLL_THUMB_HEIGHT) / 2.0;
        let track = Rectangle::new(
            Point::new(origin.x, top),
            Size::new(view, SCROLL_THUMB_HEIGHT),
        );
        let thumb = Rectangle::new(
            Point::new(origin.x + left, top),
            Size::new(thumb_width, SCROLL_THUMB_HEIGHT),
        );
        let round = (SCROLL_THUMB_HEIGHT / 2.0).into();
        fill_rounded(renderer, track, look.code_background, round);
        fill_rounded(renderer, thumb, look.syntax, round);
    }
}

/// Draws what folding adds to a heading's line `laid`, whose corner is at
/// `origin` and whose text ends at byte `line_end` (D58): the arrow, dim
/// while the section shows, and the mark after the text while it is
/// folded.
fn draw_fold(
    renderer: &mut cosmic::Renderer,
    fold: Fold,
    laid: &LaidOutLine,
    line_end: usize,
    origin: Point,
    frame: &Frame,
) {
    let look = &frame.look;
    let row_at = |byte: usize| {
        let (corner, height) = caret_in_line(laid, byte, look);
        Rectangle::new(
            Point::new(origin.x + corner.x, origin.y + corner.y),
            Size::new(0.0, height),
        )
    };
    let colour = match fold {
        Fold::Open => look.syntax,
        Fold::Folded => frame.text_color,
    };
    draw_fold_arrow(renderer, fold, row_at(0), colour, frame.bounds);
    if fold == Fold::Folded {
        draw_fold_mark(renderer, look, row_at(line_end), frame.bounds);
    }
}

/// The side of a fold arrow's square.
const FOLD_ARROW_SIZE: f32 = 12.0;
/// The space between a fold arrow and the text.
const FOLD_ARROW_GAP: f32 = 2.0;

/// An arrow head pointing down, drawn for a heading whose section shows.
const ARROW_DOWN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path d="M4 6l4 4 4-4" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
/// An arrow head pointing right, drawn for a heading whose section is
/// folded.
const ARROW_RIGHT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path d="M6 4l4 4-4 4" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;

/// Draws a heading's fold arrow in the margin left of `row`, the left
/// edge of the heading's first row: pointing down while the section
/// shows, right while it is folded (D58).
fn draw_fold_arrow(
    renderer: &mut cosmic::Renderer,
    fold: Fold,
    row: Rectangle,
    colour: Color,
    clip: Rectangle,
) {
    static DOWN: std::sync::LazyLock<svg::Handle> =
        std::sync::LazyLock::new(|| svg::Handle::from_memory(ARROW_DOWN));
    static RIGHT: std::sync::LazyLock<svg::Handle> =
        std::sync::LazyLock::new(|| svg::Handle::from_memory(ARROW_RIGHT));
    let handle = match fold {
        Fold::Open => &DOWN,
        Fold::Folded => &RIGHT,
    };
    let side = FOLD_ARROW_SIZE.min(row.height);
    let bounds = Rectangle::new(
        Point::new(
            row.x - FOLD_ARROW_GAP - side,
            row.y + (row.height - side) / 2.0,
        ),
        Size::new(side, side),
    );
    // The colour filter paints at full strength whatever the colour's
    // alpha, so a dim colour is drawn through the opacity.
    let icon = svg::Svg::new((*handle).clone())
        .color(Color { a: 1.0, ..colour })
        .opacity(colour.a);
    renderer.draw_svg(icon, bounds, clip);
}

/// Draws the mark that lines are folded away after a heading: three dots
/// after the end of its text, whose last row's end is `row`'s left edge.
fn draw_fold_mark(renderer: &mut cosmic::Renderer, look: &Look, row: Rectangle, clip: Rectangle) {
    renderer.fill_text(
        text::Text {
            content: "\u{2026}".to_owned(),
            bounds: Size::new(look.text_size * 2.0, row.height),
            size: Pixels(look.text_size),
            line_height: text::LineHeight::Relative(LINE_HEIGHT),
            font: cosmic::font::default(),
            align_x: text::Alignment::Left,
            align_y: alignment::Vertical::Center,
            shaping: text::Shaping::Advanced,
            wrapping: text::Wrapping::None,
            ellipsize: text::Ellipsize::None,
        },
        Point::new(row.x + look.text_size * 0.4, row.center_y()),
        look.syntax,
        clip,
    );
}

/// COSMIC's tick icon, the one its own checkboxes draw; `None` when the
/// icon theme lacks it, and a done checkbox shows filled without a tick.
fn tick() -> Option<&'static svg::Handle> {
    static TICK: std::sync::LazyLock<Option<svg::Handle>> = std::sync::LazyLock::new(|| {
        cosmic::widget::icon::from_name("object-select-symbolic")
            .size(16)
            .icon()
            .into_svg_handle()
    });
    TICK.as_ref()
}

fn fill_rounded(
    renderer: &mut cosmic::Renderer,
    bounds: Rectangle,
    color: Color,
    radius: cosmic::iced::border::Radius,
) {
    renderer.fill_quad(
        renderer::Quad {
            bounds,
            border: cosmic::iced::Border {
                radius,
                ..cosmic::iced::Border::default()
            },
            ..renderer::Quad::default()
        },
        color,
    );
}

fn fill(renderer: &mut cosmic::Renderer, bounds: Rectangle, color: Color) {
    renderer.fill_quad(
        renderer::Quad {
            bounds,
            ..renderer::Quad::default()
        },
        color,
    );
}
