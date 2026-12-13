// SPDX-License-Identifier: MIT OR Apache-2.0

//! The open note's images (D55): which of its embeds to read, the pictures
//! read so far, and what each embed shows in the editor.
//!
//! Pictures live in memory only, for the note open, and are dropped when
//! another note opens: nothing decoded is written to disk. Reads run off
//! the UI thread a few at a time, in the note's order, and each carries a
//! ticket, so a read that finishes after its note closed is ignored (D20).

use crate::fl;
use crate::image_decoding::{self, DecodeFailure};
use cosmic::iced::advanced::image::Handle;
use pothi_editor::{Document, DocumentId, EmbedImage, EmbedView};
use pothi_index::Index;
use pothi_markdown::{Embed, EmbedSource};
use pothi_vault::{IMAGE_EXTENSIONS, Vault, VaultError, VaultPath};
use std::collections::HashMap;
use std::path::Path;

/// The most images read at once, so a note of many photos neither starts
/// a thread per photo nor holds up the first ones.
pub(crate) const MAX_READING: usize = 4;

/// The most memory the open note's pictures may hold; an image past it
/// shows a notice in its place. A picture takes at most 16 MiB (a
/// 2048-pixel square in RGBA), so this holds at least 32.
pub(crate) const MAX_HELD_BYTES: u64 = 512 * 1024 * 1024;

/// Names one read of an image, so only the read still awaited is taken in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ImageTicket(u64);

/// Why an image in the vault shows a notice in its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unshown {
    /// The file is gone.
    Missing,
    /// Its content is not a format Pothi shows.
    Unsupported,
    /// The file or its picture is larger than Pothi reads.
    TooLarge,
    /// The file can't be read, or its picture is damaged.
    Unreadable,
    /// The note's pictures already fill `MAX_HELD_BYTES`.
    OverMemory,
}

/// Where one image stands.
#[derive(Debug, Clone)]
enum Image {
    /// Being read, by the read with this ticket.
    Reading(ImageTicket),
    /// Read and decoded, with the one handle the editor draws it by.
    Shown(EmbedImage),
    /// Read, with nothing to show.
    Unshown(Unshown),
}

/// The open note's images.
#[derive(Debug, Default)]
pub(crate) struct NoteImages {
    /// The document whose images these are; another starts over.
    document: Option<DocumentId>,
    images: HashMap<VaultPath, Image>,
    /// How many images are being read.
    reading: usize,
    /// The bytes of pixels held.
    held: u64,
    /// The next ticket to issue; it outlives a start-over, so a ticket from
    /// another note never matches.
    next_ticket: u64,
}

impl NoteImages {
    /// Drops every picture held, for a vault that locks or closes (D65):
    /// nothing read from it stays in memory, and a read still on its way
    /// is ignored when it arrives.
    pub(crate) fn forget(&mut self) {
        *self = Self {
            next_ticket: self.next_ticket,
            ..Self::default()
        };
    }

    /// The images of `document` to start reading, each with its ticket,
    /// in the note's order and no more than `MAX_READING` at once. Embeds
    /// resolve from `from`, the note's path, through `index`. When
    /// `document` is another than last time, every picture of the last
    /// one is dropped first.
    pub(crate) fn start_reading(
        &mut self,
        document: &Document,
        from: Option<&VaultPath>,
        index: &Index,
    ) -> Vec<(VaultPath, ImageTicket)> {
        if self.document != Some(document.id()) {
            self.forget();
            self.document = Some(document.id());
        }
        let mut started = Vec::new();
        for embed in document.embeds() {
            if self.reading >= MAX_READING {
                break;
            }
            let Some(path) = image_path(embed, from, index) else {
                continue;
            };
            if self.images.contains_key(path) {
                continue;
            }
            let ticket = ImageTicket(self.next_ticket);
            self.next_ticket += 1;
            self.images.insert(path.clone(), Image::Reading(ticket));
            self.reading += 1;
            started.push((path.clone(), ticket));
        }
        started
    }

    /// Takes in the read of `path` named by `ticket`, unless that read is
    /// no longer awaited.
    pub(crate) fn read(
        &mut self,
        path: VaultPath,
        ticket: ImageTicket,
        result: Result<EmbedImage, Unshown>,
    ) {
        if !matches!(self.images.get(&path), Some(Image::Reading(awaited)) if *awaited == ticket) {
            return;
        }
        self.reading -= 1;
        let image = match result {
            Ok(picture) => {
                let bytes = u64::from(picture.width) * u64::from(picture.height) * 4;
                if self.held + bytes > MAX_HELD_BYTES {
                    Image::Unshown(Unshown::OverMemory)
                } else {
                    self.held += bytes;
                    Image::Shown(picture)
                }
            }
            Err(unshown) => Image::Unshown(unshown),
        };
        self.images.insert(path, image);
    }

    /// How `embed` shows in the editor: its picture, a notice saying why
    /// there is none, or nothing while it is read. Embeds resolve from
    /// `from`, the note's path, through `index`.
    pub(crate) fn view(&self, embed: &Embed, from: Option<&VaultPath>, index: &Index) -> EmbedView {
        let target = match &embed.source {
            EmbedSource::Outside(address) => {
                return EmbedView::Notice(fl!("embed-outside", address = address.as_str()));
            }
            EmbedSource::Vault(target) => target.as_str(),
        };
        let Some(path) = from.and_then(|from| index.resolve(target, from)) else {
            return EmbedView::Notice(if is_shown_kind(target) {
                fl!("embed-missing", target = target)
            } else {
                fl!("embed-unsupported", target = target)
            });
        };
        if path.is_note() {
            return EmbedView::Notice(fl!("embed-note", target = target));
        }
        match self.images.get(path) {
            None | Some(Image::Reading(_)) => EmbedView::Pending,
            Some(Image::Shown(picture)) => EmbedView::Image(picture.clone()),
            Some(Image::Unshown(unshown)) => EmbedView::Notice(match unshown {
                Unshown::Missing => fl!("embed-missing", target = target),
                Unshown::Unsupported => fl!("embed-unsupported", target = target),
                Unshown::TooLarge => fl!("embed-too-large", target = target),
                Unshown::Unreadable => fl!("embed-unreadable", target = target),
                Unshown::OverMemory => fl!("embed-over-memory", target = target),
            }),
        }
    }
}

/// Reads the image at `path` in `vault` and decodes it into the picture
/// the editor draws, with its one handle. Runs off the UI thread.
///
/// # Errors
///
/// Why the image shows a notice in its place.
pub(crate) fn read_image(vault: &Vault, path: &VaultPath) -> Result<EmbedImage, Unshown> {
    let name = vault.log_name(path);
    let bytes = vault.read_image(path).map_err(|error| {
        let reason = vault.log_text(&error);
        tracing::debug!(target: "pothi::note_images", name, reason, "image not read");
        unshown_by(&error)
    })?;
    let picture = image_decoding::decode(&bytes).map_err(|failure| {
        tracing::debug!(target: "pothi::note_images", name, ?failure, "image not decoded");
        match failure {
            DecodeFailure::Unsupported => Unshown::Unsupported,
            DecodeFailure::TooLarge => Unshown::TooLarge,
            DecodeFailure::Damaged => Unshown::Unreadable,
        }
    })?;
    let (width, height) = picture.dimensions();
    Ok(EmbedImage {
        handle: Handle::from_rgba(width, height, picture.into_raw()),
        width,
        height,
    })
}

/// Why a failed read leaves an image unshown.
fn unshown_by(error: &VaultError) -> Unshown {
    if error.is_not_found() {
        Unshown::Missing
    } else if matches!(error, VaultError::TooLarge(_)) {
        Unshown::TooLarge
    } else {
        Unshown::Unreadable
    }
}

/// The image in the vault `embed` shows, if it names one that exists.
fn image_path<'a>(
    embed: &Embed,
    from: Option<&VaultPath>,
    index: &'a Index,
) -> Option<&'a VaultPath> {
    let EmbedSource::Vault(target) = &embed.source else {
        return None;
    };
    from.and_then(|from| index.resolve(target, from))
        .filter(|path| path.is_image())
}

/// Whether a target names a kind of file an embed can show: a note, an
/// image, or a name without an extension (a note's).
fn is_shown_kind(target: &str) -> bool {
    Path::new(target)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_none_or(|extension| {
            let extension = extension.to_ascii_lowercase();
            extension == "md" || IMAGE_EXTENSIONS.contains(&extension.as_str())
        })
}

#[cfg(test)]
mod tests;
