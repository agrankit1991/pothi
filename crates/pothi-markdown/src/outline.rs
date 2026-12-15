// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a note holds that the rest of the vault cares about: its headings,
//! its links to other notes and its tags, for the index, link following and
//! backlinks.

use crate::frontmatter::{Frontmatter, frontmatter};
use crate::parse;
use crate::tag::tag_names;
use crate::written_target::{Spelling, WrittenTarget, written_target};
use pulldown_cmark::{CowStr, Event, LinkType, Tag, TagEnd};
use std::ops::Range;

/// A note's headings, links and tags, each in the order they appear.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outline {
    /// Every heading.
    pub headings: Vec<Heading>,
    /// Every link to a note or a file in the vault; web and mail links are
    /// left out.
    pub links: Vec<Link>,
    /// Every tag's name, without the `#`, as written.
    pub tags: Vec<String>,
    /// The other names the note's frontmatter gives it (D88).
    pub aliases: Vec<String>,
    /// Every task: a list item that opens with a checkbox (D97), in the
    /// note's order.
    pub tasks: Vec<Task>,
}

/// A task in a note: a list item that opens with a checkbox, `- [ ] text`
/// or `- [x] text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    /// Whether its checkbox is ticked.
    pub is_done: bool,
    /// Where its checkbox, the three bytes `[ ]` or `[x]`, is in the
    /// note.
    pub checkbox: Range<usize>,
    /// What its line holds after the checkbox, without the blanks around
    /// it, as written.
    pub text: String,
}

/// A heading, for jumping to it and for links that name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    /// 1 for `#` to 6 for `######`.
    pub level: u8,
    /// The heading's text without its markdown syntax.
    pub text: String,
    /// Where the heading's line is in the note, in bytes.
    pub range: Range<usize>,
}

/// A link from the note to a note or file in the vault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// The note or file the link names, as written: `Note`, `folder/Note`
    /// or `../Note.md`, percent-decoded for markdown links. Empty for a link
    /// to a heading of the same note.
    pub target: String,
    /// The part after `#`: a heading, or a block reference (`^id`).
    pub heading: Option<String>,
    /// How the link is written.
    pub form: LinkForm,
    /// Where the whole link is in the note, in bytes.
    pub range: Range<usize>,
    /// Where and how the target is written, for pointing the link elsewhere
    /// in place; `None` when it can't be rewritten there (a reference link,
    /// or a destination written with escapes).
    pub written: Option<WrittenTarget>,
}

/// How a link is written, which decides how it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkForm {
    /// `[[Note]]` or `[[Note|label]]`.
    Wikilink,
    /// `![[Note]]` or `![alt](file.png)`: shown in place.
    Embed,
    /// `[label](Note.md)`.
    Markdown,
}

/// Reads `text` in Pothi's dialect and collects its outline. Code blocks and
/// inline code hold no links or tags, and a link's own text holds no tags.
/// Frontmatter gives the tags its `tags` property names (D83), before those
/// written in the note, the aliases its `aliases` property names (D88), and
/// nothing else.
#[must_use]
pub fn outline(text: &str) -> Outline {
    let mut outline = Outline::default();
    let mut heading: Option<Heading> = None;
    let mut links_open = 0_usize;
    let mut in_literal_block = false;
    for (event, range) in parse(text) {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                heading = Some(Heading {
                    level: level as u8,
                    text: String::new(),
                    range,
                });
            }
            Event::End(TagEnd::Heading(_)) => outline.headings.extend(heading.take()),
            Event::Start(Tag::CodeBlock(_)) => in_literal_block = true,
            Event::Start(Tag::MetadataBlock(_)) => {
                in_literal_block = true;
                let properties = frontmatter(text);
                outline
                    .tags
                    .extend(properties.iter().flat_map(Frontmatter::tags));
                outline
                    .aliases
                    .extend(properties.iter().flat_map(Frontmatter::aliases));
            }
            Event::End(TagEnd::CodeBlock | TagEnd::MetadataBlock(_)) => in_literal_block = false,
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                ..
            }) => {
                links_open += 1;
                let form = match link_type {
                    LinkType::WikiLink { .. } => LinkForm::Wikilink,
                    _ => LinkForm::Markdown,
                };
                outline
                    .links
                    .extend(link(text, form, link_type, &dest_url, range));
            }
            Event::Start(Tag::Image {
                link_type,
                dest_url,
                ..
            }) => {
                links_open += 1;
                outline
                    .links
                    .extend(link(text, LinkForm::Embed, link_type, &dest_url, range));
            }
            Event::End(TagEnd::Link | TagEnd::Image) => {
                links_open = links_open.saturating_sub(1);
            }
            Event::Text(words) => {
                if let Some(heading) = &mut heading {
                    heading.text.push_str(&words);
                }
                if !in_literal_block && links_open == 0 {
                    outline.tags.extend(
                        tag_names(text, range)
                            .into_iter()
                            .map(|name| text[name].to_owned()),
                    );
                }
            }
            Event::Code(code) => {
                if let Some(heading) = &mut heading {
                    heading.text.push_str(&code);
                }
            }
            Event::TaskListMarker(is_done) => {
                let line_end = text[range.end..]
                    .find('\n')
                    .map_or(text.len(), |at| range.end + at);
                outline.tasks.push(Task {
                    is_done,
                    text: text[range.end..line_end].trim().to_owned(),
                    checkbox: range,
                });
            }
            _ => {}
        }
    }
    outline
}

/// The link a parsed destination makes in `text`, or `None` for a web or
/// mail link, an empty one, or one whose percent-encoding is not UTF-8.
fn link(
    text: &str,
    form: LinkForm,
    link_type: LinkType,
    destination: &CowStr<'_>,
    range: Range<usize>,
) -> Option<Link> {
    let (target, heading) = target_and_heading(link_type, destination)?;
    if target.is_empty() && heading.is_none() {
        return None;
    }
    // Kept only when the written text reads back as this target, so a
    // rewrite in place can never land on the wrong bytes.
    let written = written_target(text, &range, link_type, destination).filter(|written| {
        text.get(written.range.clone())
            .is_some_and(|spelled| reads_as(spelled, written.spelling, &target))
    });
    Some(Link {
        target,
        heading,
        form,
        range,
        written,
    })
}

/// The file a parsed destination names, as links and embeds read it: its
/// target and the part after `#`, each trimmed, percent-decoded for markdown
/// links, and with an empty part after `#` dropped. `None` for a web or mail
/// link (any destination with a scheme), and for percent-encoding that is
/// not UTF-8.
pub(crate) fn target_and_heading(
    link_type: LinkType,
    destination: &str,
) -> Option<(String, Option<String>)> {
    let written = match link_type {
        LinkType::WikiLink { .. } => std::borrow::Cow::Borrowed(destination),
        LinkType::Autolink | LinkType::Email => return None,
        _ if has_scheme(destination) => return None,
        _ => urlencoding::decode(destination).ok()?,
    };
    let (target, heading) = match written.split_once('#') {
        Some((target, heading)) => (target.trim(), Some(heading.trim())),
        None => (written.trim(), None),
    };
    let heading = heading.filter(|heading| !heading.is_empty());
    Some((target.to_owned(), heading.map(str::to_owned)))
}

/// Whether `spelled`, written with `spelling`, reads as `target`.
fn reads_as(spelled: &str, spelling: Spelling, target: &str) -> bool {
    match spelling {
        Spelling::Wiki => spelled == target,
        Spelling::Url => urlencoding::decode(spelled).is_ok_and(|decoded| decoded == target),
    }
}

/// Whether `destination` starts with a URL scheme (`https:`, `mailto:`,
/// `obsidian:`), which marks a link that leaves the vault.
pub(crate) fn has_scheme(destination: &str) -> bool {
    let Some((scheme, _)) = destination.split_once(':') else {
        return false;
    };
    let mut characters = scheme.chars();
    characters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        && characters.all(|rest| rest.is_ascii_alphanumeric() || matches!(rest, '+' | '-' | '.'))
}

#[cfg(test)]
mod tests;
