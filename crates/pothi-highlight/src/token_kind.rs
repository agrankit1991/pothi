// SPDX-License-Identifier: MIT OR Apache-2.0

//! The kinds of code a highlight tells apart, and which language scopes
//! each kind covers.

use std::str::FromStr as _;
use std::sync::LazyLock;
use syntect::highlighting::{
    Color, Highlighter, ScopeSelectors, Style, StyleModifier, Theme, ThemeItem, ThemeSettings,
};

/// What a piece of code is, for colouring it. A small, fixed set, so the
/// editor can give each kind a colour from the desktop's palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TokenKind {
    /// Code no other kind covers: names, punctuation.
    #[default]
    Plain,
    /// A comment.
    Comment,
    /// A string literal.
    String,
    /// An escape or placeholder inside a string (`\n`, `{}`).
    Escape,
    /// A number literal.
    Number,
    /// A built-in constant (`true`, `None`) or a character literal.
    Constant,
    /// A keyword or declaration word (`if`, `fn`, `let`, `pub`).
    Keyword,
    /// An operator (`=`, `&&`).
    Operator,
    /// A type or class name.
    Type,
    /// A function's name, where it is defined or called.
    Function,
    /// A macro or annotation (`println!`, `@cache`).
    Macro,
    /// A markup tag name (`div`).
    Tag,
    /// A markup attribute name (`class`).
    Attribute,
    /// A heading in markup, or a hunk header in a diff.
    Heading,
    /// A line a diff adds.
    Inserted,
    /// A line a diff removes.
    Deleted,
}

/// Each kind with the scope selectors it covers. syntect picks the most
/// specific selector that matches a piece's scopes, so an escape inside a
/// string is an escape and `keyword.operator` is an operator.
const SELECTORS: [(TokenKind, &str); 15] = [
    (TokenKind::Comment, "comment"),
    (TokenKind::String, "string"),
    (
        TokenKind::Escape,
        "constant.character.escape, constant.other.placeholder",
    ),
    (TokenKind::Number, "constant.numeric"),
    (
        TokenKind::Constant,
        "constant, support.constant, variable.other.constant",
    ),
    (TokenKind::Keyword, "keyword, storage, variable.language"),
    (TokenKind::Operator, "keyword.operator"),
    (
        TokenKind::Type,
        "support.type, support.class, entity.name.type, entity.name.class, entity.name.struct, \
         entity.name.enum, entity.name.trait, entity.name.interface, entity.other.inherited-class",
    ),
    (
        TokenKind::Function,
        "entity.name.function, support.function, variable.function",
    ),
    (
        TokenKind::Macro,
        "support.macro, entity.name.macro, variable.annotation, \
         punctuation.definition.annotation",
    ),
    (TokenKind::Tag, "entity.name.tag"),
    (TokenKind::Attribute, "entity.other.attribute-name"),
    (
        TokenKind::Heading,
        "markup.heading, meta.diff.range, meta.diff.header",
    ),
    (TokenKind::Inserted, "markup.inserted"),
    (TokenKind::Deleted, "markup.deleted"),
];

/// Every kind in `SELECTORS`' order, after `Plain`, so a kind's position
/// is its number in the table below.
const KINDS: [TokenKind; 16] = [
    TokenKind::Plain,
    TokenKind::Comment,
    TokenKind::String,
    TokenKind::Escape,
    TokenKind::Number,
    TokenKind::Constant,
    TokenKind::Keyword,
    TokenKind::Operator,
    TokenKind::Type,
    TokenKind::Function,
    TokenKind::Macro,
    TokenKind::Tag,
    TokenKind::Attribute,
    TokenKind::Heading,
    TokenKind::Inserted,
    TokenKind::Deleted,
];

/// The kind table as a syntect theme whose "colours" are kind numbers
/// (the red channel), so syntect's own selector matching, with its rules
/// for which selector wins, decides each piece's kind.
static KIND_TABLE: LazyLock<Theme> = LazyLock::new(|| Theme {
    settings: ThemeSettings {
        foreground: Some(marker(TokenKind::Plain)),
        ..ThemeSettings::default()
    },
    scopes: SELECTORS
        .iter()
        .map(|(kind, selectors)| ThemeItem {
            scope: ScopeSelectors::from_str(selectors).expect("the selectors above are valid"),
            style: StyleModifier {
                foreground: Some(marker(*kind)),
                background: None,
                font_style: None,
            },
        })
        .collect(),
    ..Theme::default()
});

/// The highlighter that applies the kind table.
pub(crate) static KINDS_HIGHLIGHTER: LazyLock<Highlighter<'static>> =
    LazyLock::new(|| Highlighter::new(&KIND_TABLE));

/// The colour that stands for `kind` in the kind table.
fn marker(kind: TokenKind) -> Color {
    let number = KINDS.iter().position(|known| *known == kind).unwrap_or(0);
    Color {
        r: u8::try_from(number).unwrap_or(0),
        g: 0,
        b: 0,
        a: 0xff,
    }
}

impl TokenKind {
    /// The kind a style from the kind table stands for.
    pub(crate) fn of(style: Style) -> Self {
        KINDS
            .get(usize::from(style.foreground.r))
            .copied()
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests;
