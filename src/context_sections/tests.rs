// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `context_sections.rs`. As its child module they reach
//! its private items.

use super::*;

#[test]
fn every_section_starts_open_and_folds_on_its_own() {
    let mut sections = ContextSections::default();
    for section in [
        ContextSection::Outline,
        ContextSection::Backlinks,
        ContextSection::Versions,
        ContextSection::Tags,
        ContextSection::Tasks,
    ] {
        assert!(sections.is_open(section));
    }
    sections.toggle(ContextSection::Backlinks);
    assert!(!sections.is_open(ContextSection::Backlinks));
    assert!(sections.is_open(ContextSection::Outline));
    assert!(sections.is_open(ContextSection::Versions));
    sections.toggle(ContextSection::Outline);
    sections.toggle(ContextSection::Backlinks);
    assert!(sections.is_open(ContextSection::Backlinks));
    assert!(!sections.is_open(ContextSection::Outline));
    sections.toggle(ContextSection::Outline);
    assert_eq!(sections, ContextSections::default());
}
