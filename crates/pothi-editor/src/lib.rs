// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pothi's live-preview markdown editor.
//!
//! The crate has three layers:
//! - [`Document`] holds the markdown text with its caret and selection, and applies
//!   [`Action`]s to it. It is pure data and logic, so all editing behaviour is
//!   covered by plain unit tests.
//! - Markdown styling (private) gives every byte of the text a style and marks the
//!   bytes that are markdown syntax, which live preview hides.
//! - [`LivePreview`] is the libcosmic widget that shows and edits a [`Document`].
//!   Lines away from the caret are rendered with their syntax hidden; lines touched
//!   by the caret or the selection show their source, with the syntax dimmed.
//!
//! This is spike code; `docs/editor-spike.md` holds the plan and findings.

mod cell_block;
mod display;
mod document;
mod embed_view;
mod folds;
mod history;
mod list_edits;
mod mark;
mod markdown;
mod markup_edits;
mod reveal;
mod shortcuts;
mod suggestions;
mod table_changes;
mod table_edits;
mod table_grid;
mod widget;

pub use document::{Action, Document, DocumentId, Fold, Motion, Position, TextId, note_lines};
pub use embed_view::{EmbedImage, EmbedView};
pub use mark::Mark;
pub use markup_edits::{Formatting, HeadingLevel, Markup};
pub use reveal::Reveal;
pub use shortcuts::{CommandStep, EditorCommand, Shortcuts};
pub use suggestions::{Suggestion, SuggestionEvent};
pub use table_changes::{CellAlignment, ColumnChange, RowChange, TableChange};
pub use widget::{LivePreview, live_preview};
