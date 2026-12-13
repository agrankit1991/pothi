// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pothi's code highlighting (D50): which languages Pothi can highlight,
//! and the kind of each piece of a code block's text (keyword, string,
//! comment...). Kinds carry no colours, so the editor colours them from the
//! desktop's theme and follows it between dark and light.
//!
//! The languages are the definitions the `bat` tool ships, read by
//! `syntect` in pure Rust.

mod code_highlights;
mod language;
mod token_kind;

pub use code_highlights::{CodeBlock, CodeHighlights, Token};
pub use language::Language;
pub use token_kind::TokenKind;
