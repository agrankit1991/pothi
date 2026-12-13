// SPDX-License-Identifier: MIT OR Apache-2.0

//! Turning an image file's bytes into pixels to show in a note (D55).
//!
//! Images come from notes, which may come from anyone, so decoding is held
//! to bounds: only the formats Pothi reviewed, found by their content and
//! never by the file's name; at most `MAX_SIDE` pixels a side and
//! `MAX_DECODED_BYTES` decoded; and the result scaled down to at most
//! `SHOWN_SIDE` pixels a side, which is all a note can show and keeps a
//! note of photos within memory.

use image::{DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageReader, Limits, RgbaImage};
use std::io::Cursor;

/// The formats Pothi shows. Each is decoded in pure Rust; others the
/// image crate may know (gif, ico) stay unshown until reviewed.
const SHOWN_FORMATS: [ImageFormat; 4] = [
    ImageFormat::Png,
    ImageFormat::Jpeg,
    ImageFormat::WebP,
    ImageFormat::Bmp,
];

/// The widest or tallest image decoded, in pixels.
pub(crate) const MAX_SIDE: u32 = 16_384;

/// The most memory the decoded image may take before it is scaled down:
/// an 8192-pixel square in RGBA, or a 48-megapixel photo in RGB.
pub(crate) const MAX_DECODED_BYTES: u64 = 256 * 1024 * 1024;

/// The widest or tallest image kept once decoded, in pixels; larger images
/// are scaled down to it, keeping their proportions.
pub(crate) const SHOWN_SIDE: u32 = 2048;

/// Why an image's bytes give no picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DecodeFailure {
    /// The bytes are not one of the formats Pothi shows.
    Unsupported,
    /// The image is larger than `MAX_SIDE` or `MAX_DECODED_BYTES` allow.
    TooLarge,
    /// The bytes are damaged or cut short.
    Damaged,
}

/// Decodes `bytes` into RGBA pixels, turned upright as the image's EXIF
/// orientation says (as cameras write photos) and scaled down to at most
/// `SHOWN_SIDE` a side.
///
/// # Errors
///
/// A [`DecodeFailure`] saying why there is no picture.
pub(crate) fn decode(bytes: &[u8]) -> Result<RgbaImage, DecodeFailure> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| DecodeFailure::Damaged)?;
    if !reader
        .format()
        .is_some_and(|format| SHOWN_FORMATS.contains(&format))
    {
        return Err(DecodeFailure::Unsupported);
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_DECODED_BYTES);
    reader.limits(limits.clone());
    let mut decoder = reader.into_decoder().map_err(|error| failure(&error))?;
    // The decoders check the sides; the whole output is checked here, as
    // `ImageReader::decode` does, before anything is allocated for it.
    limits
        .reserve(decoder.total_bytes())
        .map_err(|error| failure(&error))?;
    // A damaged orientation tag leaves the image as stored.
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut picture = DynamicImage::from_decoder(decoder).map_err(|error| failure(&error))?;
    picture.apply_orientation(orientation);
    if picture.width().max(picture.height()) > SHOWN_SIDE {
        picture = picture.thumbnail(SHOWN_SIDE, SHOWN_SIDE);
    }
    Ok(picture.into_rgba8())
}

/// The failure an image crate error stands for.
fn failure(error: &ImageError) -> DecodeFailure {
    match error {
        ImageError::Limits(_) => DecodeFailure::TooLarge,
        ImageError::Unsupported(_) => DecodeFailure::Unsupported,
        ImageError::Decoding(_)
        | ImageError::Encoding(_)
        | ImageError::Parameter(_)
        | ImageError::IoError(_) => DecodeFailure::Damaged,
    }
}

#[cfg(test)]
mod tests;
