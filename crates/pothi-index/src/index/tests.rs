// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `index.rs`. As its child module they reach its private
//! items.

use super::*;
use std::fs;
use tempfile::TempDir;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

/// An index of notes given as (path, text).
fn index(notes: &[(&str, &str)]) -> Index {
    Index::new(notes.iter().map(|&(note, text)| (path(note), text)))
}

/// Which note `target` resolves to from `from`, as text.
fn resolved<'a>(index: &'a Index, target: &str, from: &str) -> Option<&'a str> {
    index.resolve(target, &path(from)).map(VaultPath::as_str)
}

#[test]
fn a_name_finds_its_note_wherever_it_is_in_any_letter_case() {
    let index = index(&[("projects/Plan.md", ""), ("Home.md", "")]);
    assert_eq!(
        resolved(&index, "Plan", "Home.md"),
        Some("projects/Plan.md")
    );
    assert_eq!(
        resolved(&index, "plan.MD", "Home.md"),
        Some("projects/Plan.md")
    );
    assert_eq!(
        resolved(&index, "projects/plan", "Home.md"),
        Some("projects/Plan.md")
    );
    assert_eq!(resolved(&index, "Missing", "Home.md"), None);
    assert_eq!(resolved(&index, "ojects/Plan", "Home.md"), None);
    assert_eq!(resolved(&index, "Diagram.png", "Home.md"), None);
}

#[test]
fn relative_and_top_level_paths_come_before_names() {
    let index = index(&[
        ("a/Plan.md", ""),
        ("a/b/Plan.md", ""),
        ("Plan.md", ""),
        ("a/b/Note.md", ""),
    ]);
    // From a/b: the relative path wins over the top-level one.
    assert_eq!(resolved(&index, "Plan", "a/b/Note.md"), Some("a/b/Plan.md"));
    assert_eq!(
        resolved(&index, "../Plan.md", "a/b/Note.md"),
        Some("a/Plan.md")
    );
    // A path from the vault's top.
    assert_eq!(resolved(&index, "a/Plan", "a/b/Note.md"), Some("a/Plan.md"));
    // Climbing above the vault falls back to the name.
    assert_eq!(
        resolved(&index, "../../../Plan", "a/b/Note.md"),
        Some("a/b/Plan.md")
    );
}

#[test]
fn among_notes_of_one_name_the_same_folder_then_the_shortest_path_wins() {
    let index = index(&[
        ("x/deep/Topic.md", ""),
        ("y/Topic.md", ""),
        ("z/Topic.md", ""),
        ("x/deep/Here.md", ""),
        ("Top.md", ""),
    ]);
    assert_eq!(
        resolved(&index, "Topic", "x/deep/Here.md"),
        Some("x/deep/Topic.md")
    );
    assert_eq!(resolved(&index, "Topic", "Top.md"), Some("y/Topic.md"));
}

#[test]
fn the_letter_case_written_wins_over_another() {
    let index = index(&[
        ("plan.md", ""),
        ("Plan.md", ""),
        ("x/Idea.md", ""),
        ("y/idea.md", ""),
    ]);
    assert_eq!(resolved(&index, "Plan", "plan.md"), Some("Plan.md"));
    assert_eq!(resolved(&index, "plan", "Plan.md"), Some("plan.md"));
    assert_eq!(resolved(&index, "idea", "plan.md"), Some("y/idea.md"));
}

#[test]
fn an_empty_target_is_the_linking_note_itself() {
    let index = index(&[("Plan.md", "")]);
    assert_eq!(resolved(&index, "", "Plan.md"), Some("Plan.md"));
    assert_eq!(resolved(&index, "", "Gone.md"), None);
}

#[test]
fn backlinks_list_links_from_other_notes_in_path_order() {
    let index = index(&[
        ("b.md", "[[Plan]] and again [[plan#Steps]]"),
        ("a.md", "see [plan](Plan.md) and [[Other]]"),
        ("Plan.md", "[[#Steps]] [[Plan]]"),
        ("Other.md", ""),
    ]);
    let backlinks = index.backlinks(&path("Plan.md"));
    let found: Vec<(&str, &str)> = backlinks
        .iter()
        .map(|backlink| (backlink.from.as_str(), backlink.link.target.as_str()))
        .collect();
    assert_eq!(
        found,
        [("a.md", "Plan.md"), ("b.md", "Plan"), ("b.md", "plan")]
    );
    assert_eq!(backlinks[2].link.heading.as_deref(), Some("Steps"));
    assert_eq!(
        index.backlinks(&path("Missing.md")),
        [] as [Backlink<'_>; 0]
    );
}

#[test]
fn reading_a_vault_indexes_every_note_even_one_that_is_not_text() {
    let folder = TempDir::new().unwrap();
    fs::create_dir_all(folder.path().join("projects")).unwrap();
    fs::write(folder.path().join("Home.md"), "[[Plan]] [[Binary]]").unwrap();
    fs::write(folder.path().join("projects/Plan.md"), "# Plan").unwrap();
    fs::write(folder.path().join("Binary.md"), [0xff, 0xfe]).unwrap();
    let vault = Vault::open(folder.path()).unwrap();
    let index = Index::read(&vault, &vault.scan().unwrap());
    assert_eq!(index.backlinks(&path("projects/Plan.md")).len(), 1);
    assert_eq!(index.backlinks(&path("Binary.md")).len(), 1);
}

#[test]
fn reading_a_vault_indexes_its_images_without_reading_them() {
    let folder = TempDir::new().unwrap();
    fs::create_dir_all(folder.path().join("pics")).unwrap();
    fs::write(folder.path().join("Home.md"), "![[Shot.png]]").unwrap();
    fs::write(folder.path().join("pics/Shot.png"), "[[Home]]").unwrap();
    let vault = Vault::open(folder.path()).unwrap();
    let index = Index::read(&vault, &vault.scan().unwrap());
    assert_eq!(
        resolved(&index, "Shot.png", "Home.md"),
        Some("pics/Shot.png")
    );
    assert_eq!(index.backlinks(&path("pics/Shot.png")).len(), 1);
    // An image holds no links, whatever its bytes say.
    assert_eq!(index.backlinks(&path("Home.md")), []);
}

#[test]
fn an_image_is_named_with_its_extension_before_a_note_is_tried() {
    let index = index(&[
        ("pics/Shot.png", ""),
        ("Shot.md", ""),
        ("Diagram.png.md", ""),
        ("pics/Chart.PNG", ""),
        ("Home.md", ""),
    ]);
    assert_eq!(
        resolved(&index, "Shot.png", "Home.md"),
        Some("pics/Shot.png")
    );
    assert_eq!(resolved(&index, "Shot", "Home.md"), Some("Shot.md"));
    assert_eq!(
        resolved(&index, "pics/Shot.png", "Home.md"),
        Some("pics/Shot.png")
    );
    assert_eq!(
        resolved(&index, "chart.png", "Home.md"),
        Some("pics/Chart.PNG")
    );
    // With no image of that name, the note named with `.md` added is found.
    assert_eq!(
        resolved(&index, "Diagram.png", "Home.md"),
        Some("Diagram.png.md")
    );

    let both = index_with_both();
    assert_eq!(resolved(&both, "Shot.png", "Home.md"), Some("Shot.png"));
    assert_eq!(
        resolved(&both, "Shot.png.md", "Home.md"),
        Some("Shot.png.md")
    );
}

/// A vault where a note's name without `.md` is an image's name.
fn index_with_both() -> Index {
    index(&[("Shot.png", ""), ("Shot.png.md", ""), ("Home.md", "")])
}

#[test]
fn a_backlink_shows_the_line_its_link_is_on() {
    let index = index(&[
        ("a.md", "# Title\n  Read [[Plan]] first.  \nlast"),
        ("b.md", "[[Plan]]"),
        ("Plan.md", ""),
    ]);
    let contexts: Vec<&str> = index
        .backlinks(&path("Plan.md"))
        .iter()
        .map(|backlink| backlink.context)
        .collect();
    assert_eq!(contexts, ["Read [[Plan]] first.", "[[Plan]]"]);
}

#[test]
fn a_long_line_is_cut_around_the_link() {
    let before = "word ".repeat(40);
    let after = "more ".repeat(40);
    let text = format!("{before}[[Plan]]{after}");
    let link = before.len()..before.len() + "[[Plan]]".len();
    let shown = context(&text, &link);
    assert!(shown.starts_with("..."), "{shown}");
    assert!(shown.ends_with("..."), "{shown}");
    assert!(shown.contains("[[Plan]]"));
    assert!(shown.len() <= CONTEXT_BEFORE + CONTEXT_AFTER + "[[Plan]]".len() + 6);
}

#[test]
fn a_cut_never_splits_a_character() {
    // Each "खा" is six bytes, so a cut at a fixed byte count lands inside one.
    let text = format!("{}[[Plan]]{}", "खा".repeat(30), "खा".repeat(30));
    let start = "खा".repeat(30).len();
    let shown = context(&text, &(start..start + 8));
    assert!(shown.contains("[[Plan]]"));
    assert!(
        shown
            .trim_matches('.')
            .chars()
            .all(|c| "खा[]Plan".contains(c))
    );
}

#[test]
fn a_range_off_the_text_has_no_context() {
    assert_eq!(context("short", &(3..40)), "");
}

#[test]
fn a_path_given_twice_keeps_its_last_text() {
    let index = index(&[("a.md", "[[Plan]]"), ("a.md", "no links"), ("Plan.md", "")]);
    assert_eq!(index.backlinks(&path("Plan.md")), [] as [Backlink<'_>; 0]);
    assert_eq!(resolved(&index, "a", "Plan.md"), Some("a.md"));
}

/// The link target `index` gives for `note` written in `from`.
fn target(index: &Index, note: &str, from: &str) -> String {
    index.link_target(&path(note), &path(from))
}

#[test]
fn a_link_target_is_the_name_when_no_other_note_shares_it() {
    let index = index(&[
        ("projects/Pothi/Roadmap.md", ""),
        ("Home.md", ""),
        ("Upper.MD", ""),
    ]);
    assert_eq!(
        target(&index, "projects/Pothi/Roadmap.md", "Home.md"),
        "Roadmap"
    );
    assert_eq!(target(&index, "Upper.MD", "Home.md"), "Upper");
}

#[test]
fn a_shared_name_takes_just_enough_folders() {
    let index = index(&[
        ("a/x/Plan.md", ""),
        ("b/x/Plan.md", ""),
        ("c/Plan.md", ""),
        ("Home.md", ""),
    ]);
    assert_eq!(target(&index, "c/Plan.md", "Home.md"), "c/Plan");
    assert_eq!(target(&index, "a/x/Plan.md", "Home.md"), "a/x/Plan");
    for (note, from) in [("a/x/Plan.md", "Home.md"), ("c/Plan.md", "b/x/Plan.md")] {
        let written = target(&index, note, from);
        assert_eq!(resolved(&index, &written, from), Some(note), "{written}");
    }
}

#[test]
fn an_images_target_keeps_its_extension_and_a_note_keeps_md_when_it_must() {
    let shared = index(&[("pics/Shot.png", ""), ("a/Shot.png", ""), ("Home.md", "")]);
    assert_eq!(target(&shared, "pics/Shot.png", "Home.md"), "pics/Shot.png");
    let alone = index(&[("pics/Chart.png", ""), ("Home.md", "")]);
    assert_eq!(target(&alone, "pics/Chart.png", "Home.md"), "Chart.png");

    let both = index_with_both();
    assert_eq!(target(&both, "Shot.png", "Home.md"), "Shot.png");
    assert_eq!(target(&both, "Shot.png.md", "Home.md"), "Shot.png.md");
    for note in ["Shot.png", "Shot.png.md"] {
        let written = target(&both, note, "Home.md");
        assert_eq!(
            resolved(&both, &written, "Home.md"),
            Some(note),
            "{written}"
        );
    }
}

#[test]
fn a_note_shadowed_beside_the_linking_note_gets_a_relative_path() {
    let index = index(&[
        ("Roadmap.md", ""),
        ("projects/Roadmap.md", ""),
        ("projects/old.md", ""),
    ]);
    assert_eq!(
        target(&index, "Roadmap.md", "projects/old.md"),
        "../Roadmap"
    );
    assert_eq!(
        resolved(&index, "../Roadmap", "projects/old.md"),
        Some("Roadmap.md")
    );
    assert_eq!(
        target(&index, "projects/Roadmap.md", "projects/old.md"),
        "projects/Roadmap"
    );
}
