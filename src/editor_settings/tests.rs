// SPDX-License-Identifier: MIT OR Apache-2.0
//! Unit tests for `editor_settings.rs`.

use super::*;

fn asking(text_size: i64) -> EditorSettings {
    EditorSettings {
        text_size: Some(text_size),
    }
}

#[test]
fn no_setting_means_the_default_size() {
    assert_eq!(
        EditorSettings::default().text_size(),
        (DEFAULT_TEXT_SIZE, None)
    );
}

#[test]
fn a_size_within_the_bounds_is_used() {
    assert_eq!(asking(10).text_size(), (10, None));
    assert_eq!(asking(20).text_size(), (20, None));
    assert_eq!(asking(32).text_size(), (32, None));
}

#[test]
fn a_size_out_of_bounds_leaves_the_default_and_says_why() {
    for asked in [9, 33, 0, -4, 70_000] {
        let (size, problem) = asking(asked).text_size();
        assert_eq!(size, DEFAULT_TEXT_SIZE);
        assert_eq!(
            problem,
            Some(format!("editor.text_size is {asked}: use 10 to 32"))
        );
    }
}
