// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `embed_view.rs`. As its child module they reach its
//! private items.

use super::*;

/// A blank image of `width` by `height` pixels.
fn picture(width: u32, height: u32) -> EmbedImage {
    let pixels = vec![0_u8; (width * height * 4) as usize];
    EmbedImage {
        handle: image::Handle::from_rgba(width, height, pixels),
        width,
        height,
    }
}

#[test]
fn an_image_keeps_its_size_or_the_asked_width_within_the_room() {
    let shot = picture(400, 200);
    assert_eq!(image_size(&shot, None, 600.0), Size::new(400.0, 200.0));
    assert_eq!(image_size(&shot, Some(100), 600.0), Size::new(100.0, 50.0));
    // Asked wider than the image: Obsidian scales it up too.
    assert_eq!(image_size(&shot, Some(500), 600.0), Size::new(500.0, 250.0));
    assert_eq!(image_size(&shot, None, 300.0), Size::new(300.0, 150.0));
    assert_eq!(image_size(&shot, Some(900), 300.0), Size::new(300.0, 150.0));
    // A sliver never vanishes.
    assert_eq!(
        image_size(&picture(4000, 1), None, 200.0),
        Size::new(200.0, 1.0)
    );
    assert_eq!(image_size(&shot, None, 0.0), Size::new(1.0, 1.0));
}

/// Shapes no embedded note: for layouts that hold none.
fn no_notes(_text: &str, _width: f32) -> Vec<Paragraph> {
    Vec::new()
}

#[test]
fn an_embedded_note_stacks_its_lines_set_in_beside_its_bar() {
    let shape = |text: &str, width: f32| -> Vec<Paragraph> {
        text.split('\n')
            .map(|line| shape_notice(line, 16.0, width))
            .collect()
    };
    let views = [(EmbedView::Note(Arc::from("one\ntwo\nthree")), None)];
    let (laid, height) = lay_out(&views, 24.0, 600.0, 16.0, &shape);
    let Shown::Note(rows) = &laid[0].shown else {
        panic!("a note is shown");
    };
    let row = 16.0 * LINE_HEIGHT;
    let tops: Vec<f32> = rows.iter().map(|(top, _)| *top).collect();
    assert_eq!(tops.len(), 3);
    assert!((tops[1] - row).abs() < 1.0 && (tops[2] - 2.0 * row).abs() < 1.0);
    // It takes the whole width, and its lines' heights under the gap.
    assert_eq!(laid[0].size.width, 600.0);
    assert_eq!(laid[0].top, 24.0 + EMBED_GAP);
    assert!(
        (height - (24.0 + EMBED_GAP + 3.0 * row)).abs() < 1.5,
        "{height}"
    );
    // Two views of one text are the same view; another text is not.
    let key = |text: &str| EmbedKey::of(&EmbedView::Note(Arc::from(text)), None);
    assert_eq!(key("one"), key("one"));
    assert_ne!(key("one"), key("two"));
}

#[test]
fn embeds_stack_under_the_text_and_pending_ones_take_no_room() {
    let views = [
        (EmbedView::Image(picture(100, 50)), None),
        (EmbedView::Pending, None),
        (EmbedView::Image(picture(100, 50)), Some(40)),
    ];
    let (laid, height) = lay_out(&views, 24.0, 600.0, 16.0, &no_notes);
    let tops: Vec<f32> = laid.iter().map(|embed| embed.top).collect();
    assert_eq!(tops, [28.0, 82.0]);
    assert_eq!(height, 82.0 + 20.0);

    // With no text above, the first embed starts at the line's top.
    let (laid, height) = lay_out(&views[..1], 0.0, 600.0, 16.0, &no_notes);
    assert_eq!(laid[0].top, 0.0);
    assert_eq!(height, 50.0);

    let (laid, height) = lay_out(&[(EmbedView::Pending, None)], 24.0, 600.0, 16.0, &no_notes);
    assert!(laid.is_empty());
    assert_eq!(height, 24.0);
}

#[test]
fn a_notice_takes_its_texts_height() {
    let views = [(EmbedView::Notice("Image not found: a.png".to_owned()), None)];
    let (laid, height) = lay_out(&views, 0.0, 600.0, 16.0, &no_notes);
    assert!(matches!(laid[0].shown, Shown::Notice(_)));
    assert_eq!(laid[0].top, 0.0);
    assert_eq!(height, laid[0].size.height);
    assert!(height >= 16.0 * LINE_HEIGHT - 0.5, "{height}");
}

#[test]
fn a_key_tells_images_apart_by_handle_and_size_never_by_pixels() {
    let shot = picture(10, 10);
    let same = EmbedKey::of(&EmbedView::Image(shot.clone()), None);
    assert_eq!(same, EmbedKey::of(&EmbedView::Image(shot.clone()), None));
    assert_ne!(same, EmbedKey::of(&EmbedView::Image(shot), Some(5)));
    assert_ne!(same, EmbedKey::of(&EmbedView::Image(picture(10, 10)), None));
    assert_eq!(
        EmbedKey::of(&EmbedView::Notice("x".into()), None),
        EmbedKey::Notice("x".into())
    );
    assert_eq!(EmbedKey::of(&EmbedView::Pending, None), EmbedKey::Pending);
}
