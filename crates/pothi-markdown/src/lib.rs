// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pothi's markdown dialect: the one definition of how Pothi reads a note,
//! so the editor's styling and the index agree on what is a heading, a link
//! or a tag.
//!
//! The dialect is standard markdown plus strikethrough (`~~struck~~`),
//! footnotes (`[^1]`, D106) and Obsidian's wikilinks (`[[Note]]`,
//! `[[Note|label]]`, `![[Note]]`), parsed by pulldown-cmark. The parser is re-exported as [`pulldown_cmark`], so every
//! crate reads the events with the same version.
//!
//! [`outline()`] collects what a note holds for the rest of the vault: its
//! headings, its links to other notes and files, and its `#tags`, a syntax
//! the parser does not know that is recognised here.

mod dialect;
mod embed;
mod footnote;
mod frontmatter;
mod outline;
mod tag;
mod web_link;
mod written_target;

pub use dialect::{Events, parse};
pub use embed::{Embed, EmbedSource, embed};
pub use footnote::{FootnoteMark, Footnotes, footnote_definition_mark, footnotes};
pub use frontmatter::{Frontmatter, frontmatter};
pub use outline::{Heading, Link, LinkForm, Outline, Task, outline};
pub use pulldown_cmark;
pub use web_link::{WebAddress, WebLink, web_links};
pub use written_target::{Spelling, WrittenTarget, spell};
