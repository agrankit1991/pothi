// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pothi's markdown dialect: the one definition of how Pothi reads a note,
//! so the editor's styling and the index agree on what is a heading, a link
//! or a tag.
//!
//! The dialect is standard markdown plus strikethrough (`~~struck~~`) and
//! Obsidian's wikilinks (`[[Note]]`, `[[Note|label]]`, `![[Note]]`), parsed
//! by pulldown-cmark. The parser is re-exported as [`pulldown_cmark`], so every
//! crate reads the events with the same version.

mod dialect;

pub use dialect::parse;
pub use pulldown_cmark;
