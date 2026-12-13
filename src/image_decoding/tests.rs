// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `image_decoding.rs`. As its child module they reach its
//! private items.

use super::*;
use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder, Rgba};

/// A 3 by 2 picture whose every pixel differs.
fn sample() -> RgbaImage {
    RgbaImage::from_fn(3, 2, |x, y| {
        Rgba([
            u8::try_from(x * 80).unwrap(),
            u8::try_from(y * 120).unwrap(),
            200,
            255,
        ])
    })
}

/// `picture` encoded as `format`.
fn encoded(picture: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    picture
        .write_to(&mut bytes, format)
        .expect("the picture encodes");
    bytes.into_inner()
}

/// A PNG of `width` by `height` pixels.
fn png(width: u32, height: u32) -> Vec<u8> {
    encoded(
        &DynamicImage::ImageRgba8(RgbaImage::new(width, height)),
        ImageFormat::Png,
    )
}

/// The CRC-32 a PNG chunk ends with.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// A PNG whose header claims `width` by `height` pixels while its data is
/// a single pixel's: what a crafted file costs before any pixel is read.
fn png_claiming(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = png(1, 1);
    // After the 8-byte signature: the IHDR chunk's length, its type at
    // 12..16, the width and height at 16..24, and its CRC at 29..33.
    bytes[16..20].copy_from_slice(&width.to_be_bytes());
    bytes[20..24].copy_from_slice(&height.to_be_bytes());
    let crc = crc32(&bytes[12..29]);
    bytes[29..33].copy_from_slice(&crc.to_be_bytes());
    bytes
}

#[test]
fn the_formats_pothi_shows_decode_to_their_pixels() {
    for format in [ImageFormat::Png, ImageFormat::WebP, ImageFormat::Bmp] {
        let bytes = encoded(&DynamicImage::ImageRgba8(sample()), format);
        assert_eq!(decode(&bytes), Ok(sample()), "{format:?}");
    }
    // JPEG keeps no exact pixels and no transparency.
    let jpeg = encoded(
        &DynamicImage::ImageRgb8(DynamicImage::ImageRgba8(sample()).to_rgb8()),
        ImageFormat::Jpeg,
    );
    assert_eq!(
        decode(&jpeg).map(|picture| picture.dimensions()),
        Ok((3, 2))
    );
}

#[test]
fn content_decides_the_format_and_others_are_unsupported() {
    for bytes in [
        &b"GIF89a\x01\x00\x01\x00\x00\x00\x00;"[..],
        b"# A note, not an image",
        b"",
        b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
    ] {
        assert_eq!(
            decode(bytes),
            Err(DecodeFailure::Unsupported),
            "{:?}",
            String::from_utf8_lossy(bytes)
        );
    }
}

#[test]
fn damaged_or_cut_short_bytes_are_damaged() {
    let whole = png(40, 40);
    assert_eq!(
        decode(&whole[..whole.len() / 2]),
        Err(DecodeFailure::Damaged)
    );
    let mut garbage = whole[..8].to_vec();
    garbage.extend_from_slice(&[7; 64]);
    assert_eq!(decode(&garbage), Err(DecodeFailure::Damaged));
}

#[test]
fn an_image_past_its_sides_or_memory_is_too_large_before_it_is_read() {
    assert_eq!(decode(&png(MAX_SIDE + 1, 1)), Err(DecodeFailure::TooLarge));
    assert_eq!(decode(&png(1, MAX_SIDE + 1)), Err(DecodeFailure::TooLarge));
    // 8193 squared in RGBA is just past MAX_DECODED_BYTES.
    assert_eq!(
        decode(&png_claiming(8193, 8193)),
        Err(DecodeFailure::TooLarge)
    );
    assert_eq!(
        decode(&png_claiming(MAX_SIDE, MAX_SIDE)),
        Err(DecodeFailure::TooLarge)
    );
}

#[test]
fn a_photo_is_turned_upright_by_its_orientation() {
    // A big-endian EXIF block with one entry: orientation (0x0112) 6, a
    // quarter turn clockwise, as phone cameras write.
    let exif = b"MM\x00\x2a\x00\x00\x00\x08\x00\x01\x01\x12\x00\x03\x00\x00\x00\x01\x00\x06\x00\x00\x00\x00\x00\x00";
    let mut bytes = Vec::new();
    let mut encoder = PngEncoder::new(&mut bytes);
    encoder
        .set_exif_metadata(exif.to_vec())
        .expect("PNG keeps EXIF");
    encoder
        .write_image(sample().as_raw(), 3, 2, ExtendedColorType::Rgba8)
        .expect("the sample encodes");
    let upright = DynamicImage::ImageRgba8(sample()).rotate90().into_rgba8();
    assert_eq!(decode(&bytes), Ok(upright));
}

#[test]
fn a_large_image_is_scaled_down_keeping_its_proportions() {
    assert_eq!(
        decode(&png(3000, 10)).map(|picture| picture.dimensions()),
        Ok((SHOWN_SIDE, 7))
    );
    assert_eq!(
        decode(&png(SHOWN_SIDE, 5)).map(|picture| picture.dimensions()),
        Ok((SHOWN_SIDE, 5))
    );
}

#[test]
fn a_feature_its_decoder_lacks_is_unsupported() {
    // A one-pixel BMP whose header says its pixels are JPEG-compressed,
    // which the BMP decoder doesn't read.
    let mut bmp = b"BM".to_vec();
    bmp.extend_from_slice(&58_u32.to_le_bytes());
    bmp.extend_from_slice(&[0; 4]);
    bmp.extend_from_slice(&54_u32.to_le_bytes());
    bmp.extend_from_slice(&40_u32.to_le_bytes());
    bmp.extend_from_slice(&1_i32.to_le_bytes());
    bmp.extend_from_slice(&1_i32.to_le_bytes());
    bmp.extend_from_slice(&1_u16.to_le_bytes());
    bmp.extend_from_slice(&24_u16.to_le_bytes());
    bmp.extend_from_slice(&4_u32.to_le_bytes());
    bmp.extend_from_slice(&[0; 24]);
    assert_eq!(decode(&bmp), Err(DecodeFailure::Unsupported));
}
