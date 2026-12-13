// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `resolution.rs`. As its child module they reach its
//! private items.

use super::*;

fn folder(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

#[test]
fn a_target_read_from_a_folder_applies_dots_and_tries_md_second() {
    let projects = folder("projects/2026");
    assert_eq!(
        file_paths(Some(&projects), "Plan"),
        ["projects/2026/Plan", "projects/2026/Plan.md"]
    );
    assert_eq!(
        file_paths(Some(&projects), "./Plan.MD"),
        ["projects/2026/Plan.MD"]
    );
    assert_eq!(
        file_paths(Some(&projects), "../Old Plan.md"),
        ["projects/Old Plan.md"]
    );
    assert_eq!(
        file_paths(None, "/projects//Plan"),
        ["projects/Plan", "projects/Plan.md"]
    );
    assert_eq!(
        file_paths(None, "Diagram.png"),
        ["Diagram.png", "Diagram.png.md"]
    );
}

#[test]
fn a_target_that_climbs_out_or_names_nothing_has_no_path() {
    assert_eq!(file_paths(None, "../Plan"), Vec::<String>::new());
    assert_eq!(
        file_paths(Some(&folder("a")), "../../Plan"),
        Vec::<String>::new()
    );
    assert_eq!(file_paths(None, "./"), Vec::<String>::new());
    assert_eq!(file_suffixes("../.."), Vec::<String>::new());
}

#[test]
fn a_suffix_keeps_only_named_parts() {
    assert_eq!(
        file_suffixes("../projects/./Old"),
        ["projects/Old", "projects/Old.md"]
    );
    assert_eq!(file_suffixes("Plan.md"), ["Plan.md"]);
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

#[test]
fn md_is_cut_once_in_any_case() {
    assert_eq!(without_md("a/Plan.md"), "a/Plan");
    assert_eq!(without_md("Plan.MD"), "Plan");
    assert_eq!(without_md("md"), "md");
}

#[test]
fn a_relative_path_climbs_only_where_the_paths_part() {
    assert_eq!(
        relative_path(Some(&folder("a/b")), "a/c/Plan.md"),
        "../c/Plan.md"
    );
    assert_eq!(relative_path(Some(&folder("a")), "a/Plan.md"), "Plan.md");
    assert_eq!(relative_path(None, "a/Plan.md"), "a/Plan.md");
    assert_eq!(
        relative_path(Some(&folder("a/b")), "Plan.md"),
        "../../Plan.md"
    );
    // A folder named like the note still leaves the note's own part.
    assert_eq!(
        relative_path(Some(&folder("Plan.md")), "Plan.md"),
        "../Plan.md"
    );
}
