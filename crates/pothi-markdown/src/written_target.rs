// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where a link's target is written in a note and how a target is spelled
//! there, so a link can be pointed at a note's new path in place when the
//! note moves, without touching the rest of the link.

use pulldown_cmark::LinkType;
use std::ops::Range;

/// Where and how a link's target is written in the note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenTarget {
    /// The target's bytes in the note: the destination up to any `#`,
    /// without the spaces around it.
    pub range: Range<usize>,
    /// How the target is spelled there.
    pub spelling: Spelling,
}

/// How a link's target is spelled, which decides how a new target is
/// written in its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spelling {
    /// As the note's path, between `[[` and `|`, `#` or `]]`.
    Wiki,
    /// Percent-encoded, as a markdown link's destination.
    Url,
}

/// Bytes a URL target keeps as they are; every other ASCII byte is
/// percent-encoded. Letters beyond ASCII stay readable: the parser takes
/// them, and percent-decoding leaves them alone.
const URL_KEEPS: &[u8] = b"-._~/!$'*+,;=:@";

/// `target`, a note's path as a link names it (`projects/Plan`), spelled so
/// that [`outline()`](crate::outline()) reads it back as that target; `None`
/// when no link can hold it: a `#` always starts a heading, even
/// percent-encoded, and in a wikilink a `|`, `[` or `]`, or a line break,
/// would end or split the link.
#[must_use]
pub fn spell(target: &str, spelling: Spelling) -> Option<String> {
    if target.contains('#') {
        return None;
    }
    match spelling {
        Spelling::Wiki => {
            (!target.contains(['|', '[', ']', '\n', '\r'])).then(|| target.to_owned())
        }
        Spelling::Url => Some(
            target
                .chars()
                .map(|character| match u8::try_from(character) {
                    Ok(byte)
                        if byte.is_ascii()
                            && !byte.is_ascii_alphanumeric()
                            && !URL_KEEPS.contains(&byte) =>
                    {
                        format!("%{byte:02X}")
                    }
                    _ => character.to_string(),
                })
                .collect(),
        ),
    }
}

/// Where the target of the link `text[range]` is written, given what the
/// parser read as its destination; `None` for a reference link (its
/// destination is defined elsewhere), an autolink, or a destination that
/// differs from what the note says (escapes, entities), which can't be
/// rewritten in place.
pub(crate) fn written_target(
    text: &str,
    range: &Range<usize>,
    link_type: LinkType,
    destination: &str,
) -> Option<WrittenTarget> {
    let source = text.get(range.clone())?;
    let (start, spelling) = match link_type {
        LinkType::WikiLink { .. } => (source.find("[[")? + 2, Spelling::Wiki),
        LinkType::Inline => (destination_start(source)?, Spelling::Url),
        _ => return None,
    };
    let rest = &source[start..];
    let (start, written) = match (spelling, rest.strip_prefix('<')) {
        (Spelling::Wiki, _) => {
            let written = &rest[..rest.find(['|', ']'])?];
            // In a table cell the `|` is written `\|`, and the backslash is
            // no part of the destination (D71).
            let named = written
                .strip_suffix('\\')
                .filter(|named| *named == destination);
            (start, named.unwrap_or(written))
        }
        (Spelling::Url, Some(angled)) => (start + 1, &angled[..angled.find('>')?]),
        (Spelling::Url, None) => (start, &rest[..bare_destination_len(rest)]),
    };
    if written != destination {
        return None;
    }
    let target = written.split('#').next().unwrap_or_default();
    let trimmed = target.trim();
    let start = range.start + start + (target.len() - target.trim_start().len());
    Some(WrittenTarget {
        range: start..start + trimmed.len(),
        spelling,
    })
}

/// Where an inline link's destination starts in its source (`[label](dest)`
/// or `![alt](dest)`): past the label's closing `]`, the `(` and any spaces
/// or line break. `None` when the source is not shaped so.
fn destination_start(source: &str) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut at = source.find('[')? + 1;
    let mut depth = 0_usize;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            // An escaped character never opens or closes the label. The
            // byte skipped may start a longer character; its other bytes are
            // never ASCII, so they match nothing below.
            b'\\' => at += 1,
            b'[' => depth += 1,
            b']' if depth > 0 => depth -= 1,
            b']' => {
                if bytes.get(at + 1) != Some(&b'(') {
                    return None;
                }
                at += 2;
                while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
                    at += 1;
                }
                return Some(at);
            }
            _ => {}
        }
        at += 1;
    }
    None
}

/// The length of a destination written without `<` and `>`: up to a space,
/// a control character, or the `)` that closes the link. Parentheses inside
/// it come in pairs, and a backslash escapes the character after it.
fn bare_destination_len(rest: &str) -> usize {
    let bytes = rest.as_bytes();
    let mut depth = 0_usize;
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'\\' => at += 1,
            b'(' => depth += 1,
            b')' if depth > 0 => depth -= 1,
            b')' => return at,
            _ if byte.is_ascii_whitespace() || byte.is_ascii_control() => return at,
            _ => {}
        }
        at += 1;
    }
    rest.len()
}

#[cfg(test)]
mod tests;
