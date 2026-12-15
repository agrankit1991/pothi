// SPDX-License-Identifier: MIT OR Apache-2.0

//! Links that leave the vault: the web pages and mail addresses a note
//! links to, for opening one in the desktop's browser or mail program
//! when the user clicks it. Notes are untrusted, so only addresses of
//! the kinds a browser or mail program is meant for are given out.

use crate::parse;
use pulldown_cmark::{Event, LinkType, Tag};
use std::ops::Range;

/// The longest address given out, in bytes: far past any real page's,
/// and short enough to hand to another program without a second
/// thought.
const MAX_ADDRESS_BYTES: usize = 8192;

/// The address of a web page (`http`, `https`) or a mail address
/// (`mailto`), fit to hand to the desktop: of one of those kinds,
/// without blanks or control characters, and of a bounded length.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebAddress(String);

impl WebAddress {
    /// The address a link's destination names; `None` for any other
    /// kind (`file:`, `javascript:`, a path in the vault), for a web
    /// address without `//` and a site after it, for an empty mail
    /// address, and for one too long or holding a blank or a control
    /// character.
    #[must_use]
    pub fn new(destination: &str) -> Option<Self> {
        if destination.len() > MAX_ADDRESS_BYTES
            || destination
                .chars()
                .any(|character| character.is_whitespace() || character.is_control())
        {
            return None;
        }
        let (scheme, rest) = destination.split_once(':')?;
        let is_named = match scheme.to_ascii_lowercase().as_str() {
            "http" | "https" => site_of(rest).is_some_and(|site| !site.is_empty()),
            "mailto" => !rest.is_empty(),
            _ => false,
        };
        is_named.then(|| Self(destination.to_owned()))
    }

    /// The address as written, for the program that opens it.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The site a web page's address leads to, as a browser reads it:
    /// the host with its port, without a name or password written
    /// before `@`. A question that shows it tells the user whose page a
    /// link opens (`https://bank.example@other.example/` leads to
    /// `other.example`). `None` for a mail address.
    #[must_use]
    pub fn site(&self) -> Option<&str> {
        let (scheme, rest) = self.0.split_once(':')?;
        if scheme.eq_ignore_ascii_case("mailto") {
            None
        } else {
            site_of(rest)
        }
    }
}

/// The host and port in `after_scheme`, what follows the `:` of a web
/// address: between `//` and the first `/`, `?` or `#`, after the last
/// `@`. A `\` ends it too, as browsers read one as `/`. `None` without
/// `//`; empty when nothing names a host.
fn site_of(after_scheme: &str) -> Option<&str> {
    let authority = after_scheme.strip_prefix("//")?;
    let end = authority
        .find(['/', '\\', '?', '#'])
        .unwrap_or(authority.len());
    let authority = &authority[..end];
    Some(
        authority
            .rsplit_once('@')
            .map_or(authority, |(_, host)| host),
    )
}

/// A link from a note to a web page or a mail address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebLink {
    /// Where the link leads.
    pub address: WebAddress,
    /// Where the whole link is in the note, in bytes.
    pub range: Range<usize>,
}

/// The links of `text`, read in Pothi's dialect, that lead to a web page
/// or a mail address, in the order they appear: `[label](https://..)`,
/// `<https://..>` and `<name@example.org>`. Images are left out (Pothi
/// fetches nothing, D55), and so is every link whose address
/// [`WebAddress::new`] refuses.
#[must_use]
pub fn web_links(text: &str) -> Vec<WebLink> {
    parse(text)
        .filter_map(|(event, range)| {
            let Event::Start(Tag::Link {
                link_type,
                dest_url,
                ..
            }) = event
            else {
                return None;
            };
            let address = match link_type {
                LinkType::WikiLink { .. } => None,
                // The parser gives a mail address as written, without
                // its scheme.
                LinkType::Email => WebAddress::new(&format!("mailto:{dest_url}")),
                _ => WebAddress::new(&dest_url),
            }?;
            Some(WebLink { address, range })
        })
        .collect()
}

#[cfg(test)]
mod tests;
