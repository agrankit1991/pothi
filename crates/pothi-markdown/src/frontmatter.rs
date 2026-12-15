// SPDX-License-Identifier: MIT OR Apache-2.0

//! Frontmatter: the properties a note may open with, between a first
//! line of `---` and the next line of `---`, as Obsidian writes them.
//! It is recognised here, at the very top of a note alone, so the editor
//! and the index agree on which lines are properties and which are the
//! note. The parser's own metadata blocks start at any `---`, which
//! would take the text between two rules for properties.

use crate::tag::is_tag_name;
use std::ops::Range;

/// The line that opens and closes frontmatter.
const FENCE: &str = "---";

/// The properties that hold a note's tags.
const TAG_KEYS: [&str; 2] = ["tags", "tag"];

/// The properties that hold a note's aliases.
const ALIAS_KEYS: [&str; 2] = ["aliases", "alias"];

/// The characters an alias may not hold: it is written as a link's label
/// (`[[Note|alias]]`), which these would end or split.
const ALIAS_BREAKS: [char; 3] = ['[', ']', '|'];

/// A note's frontmatter: where it is in the note, for showing it as one
/// block, and what its properties say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frontmatter<'a> {
    /// The whole block in the note, in bytes: from the note's start to
    /// the end of the closing `---` line, without that line's break.
    pub range: Range<usize>,
    /// The lines between the two `---` lines, in bytes, each with its
    /// line break.
    pub content: Range<usize>,
    /// The note the ranges are in.
    text: &'a str,
}

/// The frontmatter `text` opens with, or `None` when it opens with none:
/// the first line is not `---`, no later line is, or a line between them
/// does not read as a property (`key: value`), a list item under one, an
/// indented line or a `#` comment. The last rule keeps a note that opens
/// with a rule, some prose and another rule as it reads.
#[must_use]
pub fn frontmatter(text: &str) -> Option<Frontmatter<'_>> {
    let mut lines = text.split_inclusive('\n');
    let opening = lines.next()?;
    if !is_fence(opening) {
        return None;
    }
    let mut offset = opening.len();
    for line in lines {
        if is_fence(line) {
            let closing = line.strip_suffix('\n').unwrap_or(line);
            return Some(Frontmatter {
                range: 0..offset + closing.len(),
                content: opening.len()..offset,
                text,
            });
        }
        if !is_among_properties(line) {
            return None;
        }
        offset += line.len();
    }
    None
}

impl Frontmatter<'_> {
    /// Where the note itself starts, after the block and its line break.
    #[must_use]
    pub fn note_start(&self) -> usize {
        (self.range.end + 1).min(self.text.len())
    }

    /// The tags the properties give the note, without `#`, in the order
    /// written: the values of `tags` (or `tag`), written as a list in
    /// brackets, a list of `- ` items under the key, or on the key's
    /// line, apart by commas or blanks. A value that is no tag name (see
    /// [`outline`](crate::outline)) is left out.
    #[must_use]
    pub fn tags(&self) -> Vec<String> {
        self.values_of(&TAG_KEYS)
            .into_iter()
            .flat_map(|value| value.split([',', ' ', '\t']))
            .map(|name| name.strip_prefix('#').unwrap_or(name))
            .filter(|name| is_tag_name(name))
            .map(str::to_owned)
            .collect()
    }

    /// The other names the properties give the note (D88), in the order
    /// written: the values of `aliases` (or `alias`), written as a list
    /// in brackets, a list of `- ` items under the key, or on the key's
    /// line. A comma always separates two aliases, also between quotes.
    /// An empty value and one holding `[`, `]` or `|` are left out, since
    /// an alias is written as a link's label.
    #[must_use]
    pub fn aliases(&self) -> Vec<String> {
        self.values_of(&ALIAS_KEYS)
            .into_iter()
            .flat_map(|value| value.split(','))
            .map(unquoted)
            .filter(|alias| !alias.is_empty() && !alias.contains(ALIAS_BREAKS))
            .map(str::to_owned)
            .collect()
    }

    /// The values of the properties named by one of `keys` (letter case
    /// ignored), without the quotes around a value.
    fn values_of(&self, keys: &[&str]) -> Vec<&str> {
        let mut values = Vec::new();
        let mut lines = self.text[self.content.clone()].lines().peekable();
        while let Some(line) = lines.next() {
            let Some((key, value)) = property(line) else {
                continue;
            };
            if !keys.iter().any(|wanted| key.eq_ignore_ascii_case(wanted)) {
                continue;
            }
            if value.is_empty() {
                while let Some(item) = lines.peek().and_then(|next| list_item(next)) {
                    values.push(item);
                    lines.next();
                }
            } else if let Some(list) = value.strip_prefix('[') {
                let list = list.rsplit_once(']').map_or(list, |(inside, _)| inside);
                values.extend(list.split(','));
            } else {
                values.push(value);
            }
        }
        values.into_iter().map(unquoted).collect()
    }
}

/// Whether `line` is the `---` that opens or closes frontmatter, blanks
/// after it allowed.
fn is_fence(line: &str) -> bool {
    line.trim_end() == FENCE
}

/// Whether `line` may stand between frontmatter's two `---` lines: a
/// blank line, an indented one, a `#` comment, a list item or a
/// property.
fn is_among_properties(line: &str) -> bool {
    line.trim().is_empty()
        || line.starts_with([' ', '\t', '#'])
        || list_item(line).is_some()
        || property(line).is_some()
}

/// The key and value of a property written on `line` from its first
/// column, `key: value`, each trimmed; the value is empty when the line
/// ends after the colon.
fn property(line: &str) -> Option<(&str, &str)> {
    if line.starts_with([' ', '\t', '#', '-']) {
        return None;
    }
    let (key, value) = line.split_once(':')?;
    let is_set_apart = value.is_empty() || value.starts_with(char::is_whitespace);
    (!key.trim().is_empty() && is_set_apart).then(|| (key.trim(), value.trim()))
}

/// What a list item on `line` holds, `- item` at any indentation,
/// trimmed.
fn list_item(line: &str) -> Option<&str> {
    let item = line.trim_start().strip_prefix('-')?;
    (item.is_empty() || item.starts_with(char::is_whitespace)).then(|| item.trim())
}

/// `value` trimmed, without the pair of quotes around it.
fn unquoted(value: &str) -> &str {
    let value = value.trim();
    ['"', '\'']
        .into_iter()
        .find_map(|quote| value.strip_prefix(quote)?.strip_suffix(quote))
        .unwrap_or(value)
}

#[cfg(test)]
mod tests;
