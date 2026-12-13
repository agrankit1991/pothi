// SPDX-License-Identifier: MIT OR Apache-2.0

//! The highlights of a note's code blocks, kept between edits so an edit
//! re-reads only the lines it changed.

use crate::language::{Language, SYNTAXES};
use crate::token_kind::{KINDS_HIGHLIGHTER, TokenKind};
use std::ops::Range;
use syntect::highlighting::{HighlightState, RangedHighlightIterator};
use syntect::parsing::{ParseState, ScopeStack};

/// Bytes of code highlighted per note, counted from the note's first code
/// line; code past them shows plain. It caps the reading a huge or hostile
/// note costs: about 0.2 s for 64 KiB of dense Rust (about 1,150 lines;
/// `cargo bench -p pothi-editor --bench styling`), paid on opening the note
/// and on an edit that changes how everything after it reads, such as
/// closing a comment near the top. Typing elsewhere re-reads a line or two.
pub(crate) const NOTE_BUDGET: usize = 64 * 1024;

/// The longest line highlighted, in bytes. Reading cost grows with line
/// length, and a longer line (minified code, data) ends highlighting for
/// the rest of its block, since the lines after it depend on how it reads.
pub(crate) const LONGEST_LINE: usize = 4 * 1024;

/// One fenced code block as the note holds it, for highlighting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodeBlock<'a> {
    /// The fence's info string (`rust` in ```` ```rust ````), which names
    /// the language.
    pub info: &'a str,
    /// The block's lines, fences left out and without line breaks.
    pub lines: &'a [&'a str],
}

/// A piece of one code line and its kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    /// Byte range within the line.
    pub range: Range<usize>,
    /// What the piece is.
    pub kind: TokenKind,
}

/// The highlights of every code block in a note, kept from one edit to
/// the next. [`CodeHighlights::update`] re-reads a line only when its text
/// or the state its block was in before it changed, so typing in a block
/// usually re-reads one line.
#[derive(Debug, Clone, Default)]
pub struct CodeHighlights {
    blocks: Vec<BlockHighlight>,
}

impl CodeHighlights {
    /// Brings the highlights up to date with `blocks`, the note's code
    /// blocks in order. A block keeps what was read for the block at the
    /// same position when it names the same language; within it, a line is
    /// matched with the old line at the same distance from the block's
    /// start or end, so a line typed or deleted in the middle leaves the
    /// lines after it reusable.
    pub fn update(&mut self, blocks: &[CodeBlock<'_>]) {
        let mut old = std::mem::take(&mut self.blocks).into_iter();
        let mut budget = NOTE_BUDGET;
        for block in blocks {
            let language = Language::find(block.info);
            let reused = old
                .next()
                .filter(|previous| previous.language == language)
                .map_or_else(Vec::new, |previous| previous.lines);
            self.blocks.push(BlockHighlight {
                language,
                lines: read_lines(language, block.lines, reused, &mut budget),
            });
        }
    }

    /// The highlighted pieces of line `line` of code block `block`, plain
    /// pieces left out, in order; empty for a block or line the last update
    /// didn't hold, or code past the budget.
    #[must_use]
    pub fn tokens(&self, block: usize, line: usize) -> &[Token] {
        self.blocks
            .get(block)
            .and_then(|block| block.lines.get(line))
            .map_or(&[], |line| &line.tokens)
    }

    /// The language block `block` is highlighted as, if Pothi knows it.
    #[must_use]
    pub fn language(&self, block: usize) -> Option<Language> {
        self.blocks.get(block).and_then(|block| block.language)
    }
}

/// What was read for one code block.
#[derive(Debug, Clone)]
struct BlockHighlight {
    language: Option<Language>,
    lines: Vec<LineHighlight>,
}

/// What was read for one line of a block.
#[derive(Debug, Clone)]
struct LineHighlight {
    text: String,
    /// The block's state before the line; `None` once highlighting ended.
    before: Option<States>,
    /// The block's state after the line; `None` once highlighting ended.
    after: Option<States>,
    tokens: Vec<Token>,
}

/// Where reading a block stands between two lines.
#[derive(Debug, Clone, PartialEq, Eq)]
struct States {
    parse: ParseState,
    highlight: HighlightState,
}

/// Reads `lines` of a block in `language`, reusing a line from `reused`
/// (the block as last read) when the line at the same distance from the
/// start or end has the same text and begins in the same state.
fn read_lines(
    language: Option<Language>,
    lines: &[&str],
    reused: Vec<LineHighlight>,
    budget: &mut usize,
) -> Vec<LineHighlight> {
    let old_len = reused.len();
    let mut reused: Vec<Option<LineHighlight>> = reused.into_iter().map(Some).collect();
    let mut state = language.map(|language| States {
        parse: ParseState::new(language.syntax()),
        highlight: HighlightState::new(&KINDS_HIGHLIGHTER, ScopeStack::new()),
    });
    let mut read = Vec::with_capacity(lines.len());
    for (index, text) in lines.iter().enumerate() {
        let cost = text.len() + 1;
        if *budget < cost {
            *budget = 0;
            state = None;
        } else {
            *budget -= cost;
        }
        let from_end = lines.len() - index;
        let candidates = [Some(index), old_len.checked_sub(from_end)];
        let previous = candidates.into_iter().flatten().find_map(|at| {
            let slot = reused.get_mut(at)?;
            let fits = slot
                .as_ref()
                .is_some_and(|line| line.text == *text && line.before == state);
            if fits { slot.take() } else { None }
        });
        let line = previous.unwrap_or_else(|| read_line(text, state.clone()));
        state.clone_from(&line.after);
        read.push(line);
    }
    read
}

/// Reads one line starting in `before`. Reading ends, for this line and
/// the rest of its block, when there is no state to start from, the line
/// is longer than [`LONGEST_LINE`], or the definition fails on it.
fn read_line(text: &str, before: Option<States>) -> LineHighlight {
    let ended = |tokens| LineHighlight {
        text: text.to_owned(),
        before: before.clone(),
        after: None,
        tokens,
    };
    let Some(mut states) = before.clone() else {
        return ended(Vec::new());
    };
    if text.len() > LONGEST_LINE {
        return ended(Vec::new());
    }
    // The bundled definitions read lines with their line breaks.
    let line = format!("{text}\n");
    let Ok(ops) = states.parse.parse_line(&line, &SYNTAXES) else {
        return ended(Vec::new());
    };
    let mut tokens: Vec<Token> = Vec::new();
    for (style, _, range) in
        RangedHighlightIterator::new(&mut states.highlight, &ops, &line, &KINDS_HIGHLIGHTER)
    {
        let kind = TokenKind::of(style);
        let range = range.start..range.end.min(text.len());
        if kind == TokenKind::Plain || range.is_empty() {
            continue;
        }
        match tokens.last_mut() {
            Some(last) if last.kind == kind && last.range.end == range.start => {
                last.range.end = range.end;
            }
            _ => tokens.push(Token { range, kind }),
        }
    }
    LineHighlight {
        text: text.to_owned(),
        before,
        after: Some(states),
        tokens,
    }
}

#[cfg(test)]
mod tests;
