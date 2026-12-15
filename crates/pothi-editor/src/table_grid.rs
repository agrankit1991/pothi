// SPDX-License-Identifier: MIT OR Apache-2.0
//! The geometry of a table drawn as a grid (D71): how wide each column is
//! and where its text and the rules between columns sit, in pixels from
//! the table's left edge, and how far a grid wider than its view scrolls
//! sideways. Every row of a table shares one grid, so its columns line
//! up.

/// The fixed sizes of a grid, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Spacing {
    /// The space between a cell's text and the rule on either side.
    pub(crate) pad: f32,
    /// How thick a rule between columns is.
    pub(crate) rule: f32,
    /// The least width of a column's text, so an empty column can still
    /// be clicked and a crowded table keeps every column readable.
    pub(crate) least: f32,
}

/// Where one column's text sits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Column {
    /// The text's left edge.
    pub(crate) left: f32,
    /// The width the text has; longer text wraps within it.
    pub(crate) width: f32,
}

/// A table's columns, laid out left to right with a rule before the first,
/// between each two and after the last.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Grid {
    columns: Vec<Column>,
    spacing: Spacing,
}

impl Grid {
    /// Lays out one column per entry of `natural`, the width each
    /// column's widest cell takes on one row, within `available` pixels.
    ///
    /// Columns that fit keep their natural width. When they don't, narrow
    /// columns keep theirs and the wide ones share what is left equally,
    /// their text wrapping. No column gets less than the spacing's least
    /// width, so a table with too many columns is wider than `available`.
    pub(crate) fn new(natural: &[f32], available: f32, spacing: Spacing) -> Self {
        let count = natural.len();
        let per_column = 2.0 * spacing.pad + spacing.rule;
        let mut room = available - spacing.rule - per_column * count_as_f32(count);
        // The narrowest columns are served first: each takes its natural
        // width when that is under an equal share of the room left.
        let mut order: Vec<usize> = (0..count).collect();
        order.sort_by(|a, b| natural[*a].total_cmp(&natural[*b]));
        let mut widths = vec![spacing.least; count];
        for (served, column) in order.into_iter().enumerate() {
            let share = room / count_as_f32(count - served);
            let width = natural[column].min(share).max(spacing.least);
            widths[column] = width;
            room -= width;
        }
        let mut left = spacing.rule + spacing.pad;
        let columns = widths
            .into_iter()
            .map(|width| {
                let column = Column { left, width };
                left += width + per_column;
                column
            })
            .collect();
        Self { columns, spacing }
    }

    /// The columns, left to right.
    pub(crate) fn columns(&self) -> &[Column] {
        &self.columns
    }

    /// Where a cell of `column` starts and how wide it is, between the
    /// rules beside it: its text with the space on either side.
    pub(crate) fn cell_span(&self, column: Column) -> (f32, f32) {
        let pad = self.spacing.pad;
        (column.left - pad, column.width + 2.0 * pad)
    }

    /// The grid's whole width, its outer rules included.
    pub(crate) fn width(&self) -> f32 {
        self.columns.last().map_or(self.spacing.rule, |last| {
            last.left + last.width + self.spacing.pad + self.spacing.rule
        })
    }

    /// How far the grid scrolls sideways in a view `view` pixels wide:
    /// what of its width the view has no room for.
    pub(crate) fn reach(&self, view: f32) -> f32 {
        (self.width() - view).max(0.0)
    }

    /// How far the grid is scrolled sideways once the cell of a caret is
    /// in view, moving as little as possible from `scroll`: the caret is
    /// `x` pixels from the grid's left edge and the view `view` pixels
    /// wide. The whole cell comes into view with the rules beside it; of
    /// a cell wider than the view, the part around the caret.
    pub(crate) fn scrolled_to_show(&self, x: f32, scroll: f32, view: f32) -> f32 {
        let Spacing { pad, rule, .. } = self.spacing;
        let cell = self
            .column_at(x)
            .and_then(|column| self.columns.get(column));
        let (start, end) = match cell.map(|column| self.cell_span(*column)) {
            Some((left, width)) if width + 2.0 * rule <= view => (left - rule, left + width + rule),
            _ => (x - pad, x + pad),
        };
        let shown = if start < scroll {
            start
        } else if end > scroll + view {
            end - view
        } else {
            scroll
        };
        shown.clamp(0.0, self.reach(view))
    }

    /// The thumb of the scroll bar of the grid scrolled `scroll` pixels
    /// sideways in a view `view` pixels wide: where it starts in the view
    /// and how wide it is. It takes as much of the view's width as the
    /// view shows of the grid.
    pub(crate) fn thumb(&self, scroll: f32, view: f32) -> (f32, f32) {
        let share = view / self.width().max(view);
        (scroll * share, view * share)
    }

    /// How far the grid is scrolled sideways when the thumb of its scroll
    /// bar starts `left` pixels into a view `view` pixels wide: what
    /// dragging the thumb there asks for, kept within the grid's reach.
    pub(crate) fn scrolled_with_thumb_at(&self, left: f32, view: f32) -> f32 {
        let scroll = left * self.width().max(view) / view.max(1.0);
        scroll.clamp(0.0, self.reach(view))
    }

    /// The left edge of every rule: one before each column and one after
    /// the last.
    pub(crate) fn rules(&self) -> impl Iterator<Item = f32> + '_ {
        let reach = self.spacing.rule + self.spacing.pad;
        self.columns
            .iter()
            .map(move |column| column.left - reach)
            .chain(std::iter::once(self.width() - self.spacing.rule))
    }

    /// The column a point `x` pixels from the grid's left edge belongs to:
    /// the one whose cell it is in, the first for a point left of the
    /// grid and the last for one right of it. `None` for a grid without
    /// columns.
    pub(crate) fn column_at(&self, x: f32) -> Option<usize> {
        let last = self.columns.len().checked_sub(1)?;
        let end = |column: &Column| column.left + column.width + self.spacing.pad;
        Some(
            self.columns
                .iter()
                .position(|column| x < end(column))
                .unwrap_or(last),
        )
    }
}

/// A count of columns as a number of pixels' factor. A table has at most
/// a few dozen columns, far below where `f32` stops counting exactly.
#[expect(
    clippy::cast_precision_loss,
    reason = "column counts are tiny next to f32's 24 bits of whole numbers"
)]
fn count_as_f32(count: usize) -> f32 {
    count as f32
}

#[cfg(test)]
mod tests;
