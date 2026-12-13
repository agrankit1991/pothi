// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `resolution.rs`. As its child module they reach its
//! private items.

use super::*;

fn folder(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

#[test]
fn a_target_read_from_a_folder_applies_dots_and_adds_md() {
    let projects = folder("projects/2026");
    assert_eq!(
        note_path(Some(&projects), "Plan").as_deref(),
        Some("projects/2026/Plan.md")
    );
    assert_eq!(
        note_path(Some(&projects), "./Plan.MD").as_deref(),
        Some("projects/2026/Plan.MD")
    );
    assert_eq!(
        note_path(Some(&projects), "../Old Plan.md").as_deref(),
        Some("projects/Old Plan.md")
    );
    assert_eq!(
        note_path(None, "/projects//Plan").as_deref(),
        Some("projects/Plan.md")
    );
    assert_eq!(
        note_path(None, "Diagram.png").as_deref(),
        Some("Diagram.png.md")
    );
}

#[test]
fn a_target_that_climbs_out_or_names_nothing_has_no_path() {
    assert_eq!(note_path(None, "../Plan"), None);
    assert_eq!(note_path(Some(&folder("a")), "../../Plan"), None);
    assert_eq!(note_path(None, "./"), None);
    assert_eq!(note_suffix("../.."), None);
}

#[test]
fn a_suffix_keeps_only_named_parts() {
    assert_eq!(
        note_suffix("../projects/./Old").as_deref(),
        Some("projects/Old.md")
    );
    assert_eq!(note_suffix("Plan.md").as_deref(), Some("Plan.md"));
    assert_eq!(last_part("projects/Old.md"), "Old.md");
    assert_eq!(last_part("Old.md"), "Old.md");
}

#[test]
fn suffixes_match_whole_parts_only() {
    assert!(ends_with_parts("Old.md", "Old.md"));
    assert!(ends_with_parts("work/projects/Old.md", "projects/Old.md"));
    assert!(!ends_with_parts(
        "work/myprojects/Old.md",
        "projects/Old.md"
    ));
    assert!(!ends_with_parts("Gold.md", "Old.md"));
}
