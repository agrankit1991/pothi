// SPDX-License-Identifier: MIT OR Apache-2.0

//! What an image or embed in a note shows (D55): a file in the vault, named
//! the way links name files, or an address outside the vault, which Pothi
//! never loads; and the width the embed asks for.

use crate::outline::{has_scheme, target_and_heading};
use pulldown_cmark::LinkType;

/// An image or embed as a note writes it: `![[Shot.png]]`,
/// `![[Shot.png|300]]`, `![Shot](pics/Shot.png)` or
/// `![Shot|300](https://example.com/shot.png)`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Embed {
    /// What the embed names.
    pub source: EmbedSource,
    /// The heading the embed names after its file (`![[Note#Heading]]`),
    /// as written: the part of a note to show (D95). `None` for the
    /// whole file, and for an address outside the vault.
    pub heading: Option<String>,
    /// The width in pixels the embed asks for (`|300` or `|300x200`, as in
    /// Obsidian, which keeps the image's proportions); `None` for the
    /// image's own width.
    pub width: Option<u32>,
}

/// What an embed names.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum EmbedSource {
    /// A file in the vault, by its target as a link writes it
    /// (`Link::target`): resolve it with the index as links are.
    Vault(String),
    /// An address outside the vault, such as a web address, as written.
    /// Pothi never loads one: fetching it would tell the server what is
    /// being read.
    Outside(String),
}

/// The embed an image in a note makes, from its parsed `link_type` and
/// `destination` and the text of its `label` (what pulldown-cmark gives
/// between the image's start and end: a wikilink's text after `|`, or a
/// markdown image's alt text). `None` for a mail address, an empty target,
/// a target that names only a heading, and percent-encoding that is not
/// UTF-8.
#[must_use]
pub fn embed(link_type: LinkType, destination: &str, label: &str) -> Option<Embed> {
    let outside = || (EmbedSource::Outside(destination.to_owned()), None);
    let (source, heading) = match link_type {
        LinkType::Email => return None,
        LinkType::WikiLink { .. } => vault_source(link_type, destination)?,
        LinkType::Autolink => outside(),
        _ if has_scheme(destination) => outside(),
        _ => vault_source(link_type, destination)?,
    };
    Some(Embed {
        source,
        heading,
        width: width(label),
    })
}

/// The file in the vault `destination` names, with the heading after it.
fn vault_source(link_type: LinkType, destination: &str) -> Option<(EmbedSource, Option<String>)> {
    let (target, heading) = target_and_heading(link_type, destination)?;
    (!target.is_empty()).then_some((EmbedSource::Vault(target), heading))
}

/// The width a label asks for: its last `|`-separated part, when that is a
/// number of pixels (`300`) or a size (`300x200`, whose height is left to
/// the image's proportions). Zero asks for nothing.
fn width(label: &str) -> Option<u32> {
    let size = label.rsplit('|').next()?.trim();
    let width = size.split_once('x').map_or(size, |(width, _)| width);
    let is_size = size
        .split_once('x')
        .is_none_or(|(_, height)| !height.is_empty() && height.bytes().all(|b| b.is_ascii_digit()));
    if width.is_empty() || !width.bytes().all(|b| b.is_ascii_digit()) || !is_size {
        return None;
    }
    width.parse().ok().filter(|width| *width > 0)
}

#[cfg(test)]
mod tests;
