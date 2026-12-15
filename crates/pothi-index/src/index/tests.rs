// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `index.rs`. As its child module they reach its private
//! items.

use super::*;
use std::fs;
use std::sync::Arc;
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
    let index = Index::read(&vault, &vault.scan().unwrap(), &Index::default());
    assert_eq!(index.backlinks(&path("projects/Plan.md")).len(), 1);
    assert_eq!(index.backlinks(&path("Binary.md")).len(), 1);
}

/// A vault in a temporary folder holding `notes`, each a path and its text.
fn vault_of(notes: &[(&str, &str)]) -> (TempDir, Vault) {
    let folder = TempDir::new().unwrap();
    for (note, text) in notes {
        let file = folder.path().join(note);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    let vault = Vault::open(folder.path()).unwrap();
    (folder, vault)
}

/// The vault read after `previous`, checked to be what a first read gives.
fn read_again(vault: &Vault, previous: &Index) -> Index {
    let tree = vault.scan().unwrap();
    let again = Index::read(vault, &tree, previous);
    assert_eq!(again, Index::read(vault, &tree, &Index::default()));
    again
}

/// Whether the two indexes share the record of what `note` holds, and
/// whether they share where its links point.
fn shared(one: &Index, other: &Index, note: &str) -> (bool, bool) {
    let one = &one.files[one.number_of(&path(note)).unwrap()];
    let other = &other.files[other.number_of(&path(note)).unwrap()];
    (
        Arc::ptr_eq(&one.contents, &other.contents),
        Arc::ptr_eq(&one.targets, &other.targets),
    )
}

/// The notes linking to `note`, as text.
fn linking<'a>(index: &'a Index, note: &str) -> Vec<&'a str> {
    index
        .backlinks(&path(note))
        .iter()
        .map(|backlink| backlink.from.as_str())
        .collect()
}

#[test]
fn reading_an_unchanged_vault_again_parses_and_resolves_nothing() {
    let (_folder, vault) = vault_of(&[
        ("Home.md", "[[Plan]] and [[Missing]]"),
        ("projects/Plan.md", "# Plan\n\nBack [[Home]]"),
        ("pics/Shot.png", "bytes"),
    ]);
    let first = read_again(&vault, &Index::default());
    let again = read_again(&vault, &first);
    assert_eq!(shared(&first, &again, "Home.md"), (true, true));
    assert_eq!(shared(&first, &again, "projects/Plan.md"), (true, true));
    assert_eq!(linking(&again, "projects/Plan.md"), ["Home.md"]);
}

#[test]
fn a_changed_note_alone_is_read_again() {
    let (folder, vault) = vault_of(&[
        ("Home.md", "[[Plan]]"),
        ("Plan.md", "# Plan"),
        ("Ideas.md", "[[Plan]]"),
    ]);
    let first = read_again(&vault, &Index::default());
    fs::write(
        folder.path().join("Plan.md"),
        "# Plan\n\n[[Ideas]] [[Home]]",
    )
    .unwrap();
    fs::write(folder.path().join("Home.md"), "No links now").unwrap();
    let again = read_again(&vault, &first);
    assert_eq!(shared(&first, &again, "Ideas.md"), (true, true));
    assert_eq!(shared(&first, &again, "Plan.md"), (false, false));
    assert_eq!(shared(&first, &again, "Home.md"), (false, false));
    assert_eq!(linking(&again, "Plan.md"), ["Ideas.md"]);
    assert_eq!(linking(&again, "Ideas.md"), ["Plan.md"]);
    assert_eq!(linking(&again, "Home.md"), ["Plan.md"]);
    // The index read before still says what it said.
    assert_eq!(linking(&first, "Plan.md"), ["Home.md", "Ideas.md"]);
    assert_eq!(linking(&first, "Home.md"), [""; 0]);
}

#[test]
fn a_file_that_comes_goes_or_moves_resolves_every_link_again() {
    let (folder, vault) = vault_of(&[
        ("Home.md", "[[Plan]] [[Later]]"),
        ("Plan.md", ""),
        ("old/Plan.md", ""),
    ]);
    let first = read_again(&vault, &Index::default());
    assert_eq!(resolved(&first, "Later", "Home.md"), None);

    // A file comes: the link that pointed nowhere points to it.
    fs::write(folder.path().join("Later.md"), "").unwrap();
    let came = read_again(&vault, &first);
    assert_eq!(shared(&first, &came, "Home.md"), (true, false));
    assert_eq!(linking(&came, "Later.md"), ["Home.md"]);

    // A file goes: the link that pointed to it points to its namesake.
    fs::remove_file(folder.path().join("Plan.md")).unwrap();
    let went = read_again(&vault, &came);
    assert_eq!(shared(&came, &went, "Home.md"), (true, false));
    assert_eq!(linking(&went, "old/Plan.md"), ["Home.md"]);

    // A file moves, leaving as many files as before under other paths.
    fs::rename(
        folder.path().join("Later.md"),
        folder.path().join("Sooner.md"),
    )
    .unwrap();
    let moved = read_again(&vault, &went);
    assert_eq!(shared(&went, &moved, "Home.md"), (true, false));
    assert_eq!(resolved(&moved, "Later", "Home.md"), None);
    assert_eq!(linking(&moved, "Sooner.md"), [""; 0]);
}

#[test]
fn a_note_that_stops_being_text_is_read_as_empty_and_read_again_once_it_is() {
    let (folder, vault) = vault_of(&[("Home.md", "[[Plan]]"), ("Plan.md", "[[Home]]")]);
    let first = read_again(&vault, &Index::default());
    fs::write(folder.path().join("Plan.md"), [0xff, 0xfe]).unwrap();
    let unreadable = read_again(&vault, &first);
    assert_eq!(linking(&unreadable, "Home.md"), [""; 0]);
    assert_eq!(linking(&unreadable, "Plan.md"), ["Home.md"]);
    fs::write(folder.path().join("Plan.md"), "[[Home]]").unwrap();
    let readable = read_again(&vault, &unreadable);
    assert_eq!(linking(&readable, "Home.md"), ["Plan.md"]);
    // The same text as two reads ago is told by its fingerprint, yet the
    // index in between no longer held it.
    assert_eq!(shared(&first, &readable, "Plan.md"), (false, false));
}

#[test]
fn an_index_of_another_vault_saves_nothing_and_changes_nothing() {
    let (_one, vault) = vault_of(&[("Home.md", "[[Plan]]"), ("Plan.md", "one")]);
    let (_other, other) = vault_of(&[("Home.md", "[[Plan]]"), ("Plan.md", "two")]);
    let first = read_again(&vault, &Index::default());
    let second = read_again(&other, &first);
    // The same path and text shares its record; the other note does not.
    assert_eq!(shared(&first, &second, "Home.md"), (true, true));
    assert_eq!(shared(&first, &second, "Plan.md"), (false, false));
}

#[test]
fn reading_a_vault_indexes_its_images_without_reading_them() {
    let folder = TempDir::new().unwrap();
    fs::create_dir_all(folder.path().join("pics")).unwrap();
    fs::write(folder.path().join("Home.md"), "![[Shot.png]]").unwrap();
    fs::write(folder.path().join("pics/Shot.png"), "[[Home]]").unwrap();
    let vault = Vault::open(folder.path()).unwrap();
    let index = Index::read(&vault, &vault.scan().unwrap(), &Index::default());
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

#[test]
fn a_notes_tags_are_its_frontmatters_then_its_texts() {
    let index = index(&[
        ("plan.md", "---\ntags: [work, idea/new]\n---\nSee #later."),
        ("bare.md", "no tags here"),
        ("shot.png", ""),
    ]);
    assert_eq!(index.tags(&path("plan.md")), ["work", "idea/new", "later"]);
    assert_eq!(index.tags(&path("bare.md")).len(), 0);
    assert_eq!(index.tags(&path("shot.png")).len(), 0);
    assert_eq!(index.tags(&path("missing.md")).len(), 0);
}

#[test]
fn the_vaults_tags_are_listed_by_name_with_the_notes_that_carry_them() {
    let index = index(&[
        ("b.md", "#Work and #work again, #idea/new/raw"),
        ("a.md", "---\ntags: [work/urgent, zeta]\n---\n#WORK"),
        ("bare.md", "no tags here"),
        ("shot.png", ""),
    ]);
    let tags: Vec<(&str, usize)> = index
        .tags_in_use()
        .map(|tag| (tag.name, tag.notes))
        .collect();
    // A tag is named as the first note by path writes it, and counts each
    // note once, the notes of the tags nested in it too.
    assert_eq!(
        tags,
        [
            ("idea", 1),
            ("idea/new", 1),
            ("idea/new/raw", 1),
            ("work", 2),
            ("work/urgent", 1),
            ("zeta", 1)
        ]
    );
    assert_eq!(index.notes_tagged("WORK"), [&path("a.md"), &path("b.md")]);
    assert_eq!(index.notes_tagged("work/urgent"), [&path("a.md")]);
    assert_eq!(index.notes_tagged("idea/new"), [&path("b.md")]);
    assert_eq!(index.notes_tagged("nowhere").len(), 0);
    assert_eq!(Index::default().tags_in_use().count(), 0);
}

#[test]
fn a_tags_parts_that_name_nothing_give_no_tag() {
    let names = |tag| with_parents(tag).collect::<Vec<_>>();
    assert_eq!(names("a/b/c"), ["a", "a/b", "a/b/c"]);
    assert_eq!(names("plain"), ["plain"]);
    assert_eq!(names("a//b"), ["a", "a//b"]);
    assert_eq!(names("/a"), ["/a"]);
    assert_eq!(names("a/"), ["a"]);
}

#[test]
fn the_vaults_open_tasks_are_listed_note_by_note_with_their_lines() {
    let index = index(&[
        (
            "b.md",
            "# B\n\n- [ ] second note\n- [x] done\n- [ ] also open",
        ),
        ("a.md", "- [x] all done here"),
        ("c.md", "text\r\n- [ ] after a windows break\n"),
        ("plain.md", "no tasks"),
        ("shot.png", ""),
    ]);
    let tasks: Vec<(&str, usize, &str)> = index
        .open_tasks()
        .map(|task| (task.note.as_str(), task.line, task.text))
        .collect();
    assert_eq!(
        tasks,
        [
            ("b.md", 2, "second note"),
            ("b.md", 4, "also open"),
            ("c.md", 1, "after a windows break"),
        ]
    );
    assert_eq!(Index::default().open_tasks().count(), 0);
}

#[test]
fn a_notes_aliases_are_its_frontmatters() {
    let index = index(&[
        ("plan.md", "---\naliases: [Road map, Q3]\n---\ntext"),
        ("bare.md", "aliases: none here"),
        ("shot.png", ""),
    ]);
    assert_eq!(index.aliases(&path("plan.md")), ["Road map", "Q3"]);
    assert_eq!(index.aliases(&path("bare.md")).len(), 0);
    assert_eq!(index.aliases(&path("shot.png")).len(), 0);
    assert_eq!(index.aliases(&path("missing.md")).len(), 0);
}

#[test]
fn a_notes_headings_are_given_in_its_order() {
    let index = index(&[
        ("plan.md", "# Plan\n\ntext\n\n## Steps\n"),
        ("bare.md", "no headings"),
        ("shot.png", ""),
    ]);
    let found: Vec<(u8, &str)> = index
        .headings(&path("plan.md"))
        .iter()
        .map(|heading| (heading.level, heading.text.as_str()))
        .collect();
    assert_eq!(found, [(1, "Plan"), (2, "Steps")]);
    assert_eq!(index.headings(&path("bare.md")).len(), 0);
    assert_eq!(index.headings(&path("shot.png")).len(), 0);
    assert_eq!(index.headings(&path("missing.md")).len(), 0);
}
