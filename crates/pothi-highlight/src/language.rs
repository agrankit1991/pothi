// SPDX-License-Identifier: MIT OR Apache-2.0

//! The languages Pothi can highlight, found by the word after a code
//! fence's backticks.

use std::sync::LazyLock;
use syntect::parsing::{SyntaxReference, SyntaxSet};

/// Every bundled language definition, unpacked on first use (about 2 ms;
/// each definition is linked only when a block first uses it).
pub(crate) static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);

/// A language Pothi can highlight, named by a code fence's info string
/// (```` ```rust ````).
#[derive(Debug, Clone, Copy)]
pub struct Language(&'static SyntaxReference);

impl Language {
    /// The language a code fence's info string names, for deciding how its
    /// block is highlighted. The first word counts (`rust,ignore` and
    /// `python {title="x"}` name Rust and Python), matched without regard
    /// to case against each language's name and file extensions (`py`,
    /// `Python`, `ts`, `Dockerfile`), as Obsidian and GitHub read fences.
    /// `None` for an empty info string or a language Pothi doesn't know.
    #[must_use]
    pub fn find(info: &str) -> Option<Self> {
        let word = info
            .trim_start()
            .trim_start_matches(['{', '.'])
            .split(|c: char| c.is_whitespace() || matches!(c, ',' | '{' | '}'))
            .next()
            .unwrap_or_default();
        if word.is_empty() {
            return None;
        }
        SYNTAXES.find_syntax_by_token(word).map(Self)
    }

    /// The language's name as its definition gives it (`Rust`, `Python`),
    /// for showing to the user.
    #[must_use]
    pub fn name(self) -> &'static str {
        &self.0.name
    }

    /// The definition syntect reads the language with.
    pub(crate) fn syntax(self) -> &'static SyntaxReference {
        self.0
    }
}

impl PartialEq for Language {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}

impl Eq for Language {}

#[cfg(test)]
mod tests;
