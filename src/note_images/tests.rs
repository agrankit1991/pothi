// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `note_images.rs`. As its child module they reach its
//! private items.

use super::*;
use image::{DynamicImage, ImageFormat, RgbaImage};
use std::fs;
use std::io::Cursor;
use tempfile::TempDir;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

/// A PNG of `width` by `height` pixels.
fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(RgbaImage::new(width, height))
        .write_to(&mut bytes, ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}

/// A vault in a fresh temporary folder holding `files` (path and bytes),
/// with its index.
fn vault(files: &[(&str, &[u8])]) -> (TempDir, Vault, Index) {
    let folder = TempDir::new().unwrap();
    for (file, bytes) in files {
        let file = folder.path().join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    }
    let vault = Vault::open(folder.path()).unwrap();
    let index = Index::read(&vault, &vault.scan().unwrap(), &Index::default());
    (folder, vault, index)
}

/// A picture of `width` by `height` pixels, as a read gives.
fn picture(width: u32, height: u32) -> EmbedImage {
    let pixels = vec![0_u8; usize::try_from(width * height * 4).unwrap()];
    EmbedImage {
        handle: Handle::from_rgba(width, height, pixels),
        width,
        height,
    }
}

/// What each embed of `document` shows, as notice text, `Pending`, or the
/// picture's size.
fn shown(images: &NoteImages, document: &Document, from: &str, index: &Index) -> Vec<String> {
    let from = path(from);
    document
        .embeds()
        .map(|embed| match images.view(embed, Some(&from), index) {
            EmbedView::Image(picture) => format!("{}x{}", picture.width, picture.height),
            EmbedView::Notice(text) => text.replace(['\u{2068}', '\u{2069}'], ""),
            EmbedView::Note(text) => format!("note: {text}"),
            EmbedView::Pending => "Pending".to_owned(),
        })
        .collect()
}

/// Reads every image `images` asks for, as the app does off the UI thread.
fn read_all(
    images: &mut NoteImages,
    document: &Document,
    from: &str,
    vault: &Vault,
    index: &Index,
) {
    let from = path(from);
    loop {
        let started = images.start_reading(document, Some(&from), index);
        if started.is_empty() {
            break;
        }
        for (image, ticket) in started {
            let read = read_image(vault, &image);
            images.read(image, ticket, read);
        }
    }
}

#[test]
fn an_embedded_image_is_read_once_and_then_shown() {
    let (_folder, vault, index) = vault(&[
        ("notes/a.md", b"![[shot.png]] and ![[shot.png|20]]"),
        ("notes/shot.png", &png(4, 2)),
    ]);
    let document = Document::new("![[shot.png]] and ![[shot.png|20]]");
    let mut images = NoteImages::default();
    let from = path("notes/a.md");
    let started = images.start_reading(&document, Some(&from), &index);
    assert_eq!(started.len(), 1, "one read for two embeds of one image");
    assert_eq!(
        shown(&images, &document, "notes/a.md", &index),
        ["Pending", "Pending"]
    );
    assert_eq!(images.start_reading(&document, Some(&from), &index), []);

    let (image, ticket) = started.into_iter().next().unwrap();
    assert_eq!(image, path("notes/shot.png"));
    let read = read_image(&vault, &image);
    images.read(image, ticket, read);
    assert_eq!(
        shown(&images, &document, "notes/a.md", &index),
        ["4x2", "4x2"]
    );
}

#[test]
fn embeds_that_name_no_image_explain_themselves() {
    let (_folder, vault, index) = vault(&[
        ("a.md", b""),
        ("b.md", b""),
        ("fake.png", b"# a note named like an image"),
        ("big.png", &png(MAX_SIDE_PLUS_ONE, 1)),
        ("cut.png", &png(40, 40)[..60]),
    ]);
    let note = "![[b]]\n![[gone.png]]\n![[doc.pdf]]\n![](https://example.org/x.png)\n![[fake.png]]\n![[big.png]]\n![[cut.png]]";
    let document = Document::new(note);
    let mut images = NoteImages::default();
    read_all(&mut images, &document, "a.md", &vault, &index);
    assert_eq!(
        shown(&images, &document, "a.md", &index),
        [
            // A note is the embedded notes' to show (D95).
            "Pending",
            "Not found in the vault: gone.png",
            "Pothi can't show this kind of file: doc.pdf",
            "Images from the web aren't loaded: https://example.org/x.png",
            "Pothi can't show this kind of file: fake.png",
            "Too large to show: big.png",
            "Can't read this image: cut.png",
        ]
    );
    // With no note open, nothing resolves and nothing is read.
    let mut fresh = NoteImages::default();
    assert_eq!(fresh.start_reading(&document, None, &index), []);
    let embed = document.embeds().nth(1).unwrap();
    assert_eq!(
        match fresh.view(embed, None, &index) {
            EmbedView::Notice(text) => text.replace(['\u{2068}', '\u{2069}'], ""),
            other => panic!("{other:?}"),
        },
        "Not found in the vault: gone.png"
    );
}

const MAX_SIDE_PLUS_ONE: u32 = crate::image_decoding::MAX_SIDE + 1;

#[test]
fn reads_go_a_few_at_a_time_in_the_notes_order() {
    let names: Vec<String> = (0..MAX_READING + 2).map(|n| format!("{n}.png")).collect();
    let bytes = png(1, 1);
    let files: Vec<(&str, &[u8])> = names
        .iter()
        .map(|name| (name.as_str(), &bytes[..]))
        .collect();
    let mut files = files;
    files.push(("a.md", b""));
    let (_folder, vault, index) = vault(&files);
    let note: String = names
        .iter()
        .map(|name| ["![[", name, "]]\n"].concat())
        .collect();
    let document = Document::new(&note);
    let from = path("a.md");
    let mut images = NoteImages::default();
    let first = images.start_reading(&document, Some(&from), &index);
    let first_paths: Vec<VaultPath> = first.iter().map(|(image, _)| image.clone()).collect();
    assert_eq!(
        first_paths,
        names[..MAX_READING]
            .iter()
            .map(|name| path(name))
            .collect::<Vec<_>>()
    );

    // One read done makes room for one more.
    let (image, ticket) = first[0].clone();
    let read = read_image(&vault, &image);
    images.read(image, ticket, read);
    let next = images.start_reading(&document, Some(&from), &index);
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].0, path(&names[MAX_READING]));
}

#[test]
fn another_document_drops_the_pictures_and_late_reads_are_ignored() {
    let (_folder, vault, index) = vault(&[("a.md", b""), ("shot.png", &png(2, 2))]);
    let from = path("a.md");
    let first = Document::new("![[shot.png]]");
    let mut images = NoteImages::default();
    let started = images.start_reading(&first, Some(&from), &index);
    let (image, stale) = started.into_iter().next().unwrap();

    // Another note opens, with the same image, before the first read ends.
    let second = Document::new("![[shot.png]]");
    let restarted = images.start_reading(&second, Some(&from), &index);
    assert_eq!(restarted.len(), 1);
    let (_, ticket) = restarted.into_iter().next().unwrap();
    assert_ne!(ticket, stale);

    images.read(image.clone(), stale, Ok(picture(9, 9)));
    assert_eq!(shown(&images, &second, "a.md", &index), ["Pending"]);
    let read = read_image(&vault, &image);
    images.read(image.clone(), ticket, read);
    assert_eq!(shown(&images, &second, "a.md", &index), ["2x2"]);
    // A read already taken in is not taken again.
    images.read(image, ticket, Ok(picture(9, 9)));
    assert_eq!(shown(&images, &second, "a.md", &index), ["2x2"]);
}

#[test]
fn forgetting_drops_the_pictures_and_late_reads_are_ignored() {
    let (_folder, vault, index) = vault(&[
        ("a.md", b""),
        ("shot.png", &png(2, 2)),
        ("late.png", &png(3, 3)),
    ]);
    let from = path("a.md");
    let document = Document::new("![[shot.png]]\n![[late.png]]");
    let mut images = NoteImages::default();
    let mut started = images
        .start_reading(&document, Some(&from), &index)
        .into_iter();
    let (shot, ticket) = started.next().unwrap();
    let (late, late_ticket) = started.next().unwrap();
    images.read(shot.clone(), ticket, read_image(&vault, &shot));
    assert_eq!(
        shown(&images, &document, "a.md", &index),
        ["2x2", "Pending"]
    );

    images.forget();
    assert_eq!(
        shown(&images, &document, "a.md", &index),
        ["Pending", "Pending"]
    );
    images.read(late.clone(), late_ticket, read_image(&vault, &late));
    assert_eq!(
        shown(&images, &document, "a.md", &index),
        ["Pending", "Pending"]
    );
}

#[test]
fn pictures_past_the_memory_limit_show_a_notice() {
    let (_folder, _vault, index) = vault(&[
        ("a.md", b""),
        ("1.png", b""),
        ("2.png", b""),
        ("3.png", b""),
    ]);
    let from = path("a.md");
    let document = Document::new("![[1.png]]\n![[2.png]]\n![[3.png]]");
    let mut images = NoteImages::default();
    // Each picture takes just over a third of the memory allowed.
    let side = u32::try_from((MAX_HELD_BYTES / 3 / 4).isqrt() + 1).unwrap();
    for (image, ticket) in images.start_reading(&document, Some(&from), &index) {
        images.read(image, ticket, Ok(picture(side, side)));
    }
    let expected = format!("{side}x{side}");
    assert_eq!(
        shown(&images, &document, "a.md", &index),
        [
            expected.as_str(),
            expected.as_str(),
            "Not shown, to keep memory free: 3.png"
        ]
    );
}

#[test]
fn a_read_that_fails_says_why() {
    let (folder, vault, _index) = vault(&[("shot.png", &png(1, 1))]);
    fs::remove_file(folder.path().join("shot.png")).unwrap();
    assert_eq!(
        read_image(&vault, &path("shot.png")).err(),
        Some(Unshown::Missing)
    );
    let huge = fs::File::create(folder.path().join("huge.png")).unwrap();
    huge.set_len(pothi_vault::MAX_IMAGE_BYTES + 1).unwrap();
    assert_eq!(
        read_image(&vault, &path("huge.png")).err(),
        Some(Unshown::TooLarge)
    );
    fs::create_dir(folder.path().join("folder.png")).unwrap();
    assert_eq!(
        read_image(&vault, &path("folder.png")).err(),
        Some(Unshown::Unreadable)
    );
}

#[test]
fn a_target_names_a_shown_kind_by_its_extension() {
    for (target, expected) in [
        ("Note", true),
        ("notes/Plan.md", true),
        ("Shot.PNG", true),
        ("a.webp", true),
        ("doc.pdf", false),
        ("song.mp3", false),
    ] {
        assert_eq!(is_shown_kind(target), expected, "{target}");
    }
}

#[test]
fn an_image_not_read_is_named_in_the_log_only_for_a_plain_vault() {
    use crate::diagnostic_log::tests::recorded;
    use pothi_vault::{Password, Stretching};

    let (_folder, plain, _) = vault(&[]);
    let log = recorded(|| {
        assert_eq!(
            read_image(&plain, &path("Holiday.png")).unwrap_err(),
            Unshown::Missing
        );
    });
    assert!(log.contains("Holiday.png"), "{log}");

    let home = TempDir::new().unwrap();
    let password = Password::new("correct horse".to_owned());
    let (sealed, _) =
        Vault::create_encrypted(&home.path().join("private"), &password, Stretching::Minimal)
            .unwrap();
    let log = recorded(|| {
        assert_eq!(
            read_image(&sealed, &path("Holiday.png")).unwrap_err(),
            Unshown::Missing
        );
    });
    assert!(log.contains("image not read"), "{log}");
    assert!(!log.contains("Holiday"), "{log}");
}
