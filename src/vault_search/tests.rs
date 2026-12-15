// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use pothi_editor::Position;
use std::fs;
use tempfile::TempDir;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

/// One place alone, as a list of places.
fn one_place(place: Range<usize>) -> Vec<Range<usize>> {
    vec![place]
}

/// A plain vault in a temporary folder that holds `files`, each a path
/// and its text, with its listing.
fn vault_of(files: &[(&str, &str)]) -> (TempDir, Vault, Tree) {
    let folder = TempDir::new().unwrap();
    for (file, text) in files {
        let file = folder.path().join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    let vault = Vault::open(folder.path()).unwrap();
    let tree = vault.scan().unwrap();
    (folder, vault, tree)
}

/// Carries `reading` out on the vault and hands the search what it
/// found, as the app does in the background.
fn carry_out(search: &mut VaultSearch, vault: &Vault, tree: &Tree, reading: Option<Reading>) {
    let reading = reading.expect("a reading starts");
    let found = reading.carried_out(vault, tree, &Index::default(), None);
    search.finished(reading.run.ticket, found);
}

/// A search that looked for `query` in the vault.
fn searched(vault: &Vault, tree: &Tree, query: &str) -> VaultSearch {
    let mut search = VaultSearch::default();
    let reading = search.set_query(query.to_owned());
    carry_out(&mut search, vault, tree, reading);
    search
}

/// The lines `search` holds, as note, line number and text shown.
fn listed(search: &VaultSearch) -> Vec<(&str, usize, &str)> {
    search
        .lines()
        .iter()
        .map(|found| (found.note.as_str(), found.line, found.excerpt.text.as_str()))
        .collect()
}

/// A query for `text` as typed.
fn query(text: &str) -> TextQuery {
    TextQuery::new(text, Matching::default()).unwrap()
}

const NOTES: [(&str, &str); 5] = [
    ("b.md", "alpha\nbeta"),
    ("a.md", "beta Alpha beta"),
    ("work/c.md", "gamma\n  alpha and alpha"),
    ("work/deep/d.md", "delta"),
    ("work/picture.png", "alpha"),
];

#[test]
fn names_pass_by_the_text_they_hold_or_by_a_mask_over_the_whole_name() {
    let passes = |masks: &str, name: &str| NameFilter::new(masks).passes(name);
    assert!(passes("", "any"));
    assert!(passes(" , ,", "any"));
    assert!(passes("meet", "Team MEETING"));
    assert!(!passes("meet", "notes"));
    assert!(passes("2026-*", "2026-12-15"));
    assert!(!passes("2026-*", "on 2026-12-15"));
    assert!(passes("a?", "ab"));
    assert!(passes("a?", "aन"));
    assert!(!passes("a?", "abc"));
    assert!(passes("*plan*", "The Plan for May"));
    // Several names: a note passes with any of them.
    assert!(passes("plan, a*", "The Plan"));
    assert!(passes("plan, a*", "april"));
    assert!(!passes("plan, a*", "may"));
    // Every other character stands for itself.
    assert!(passes("c++ (", "notes on C++ (old)"));
    assert!(!passes("a.c", "abc"));
    assert!(passes("[x]*", "[x] done"));
}

#[test]
fn names_too_many_to_read_pass_no_note() {
    let filter = NameFilter::new(&"?".repeat(200_000));
    assert!(!filter.passes("any"));
}

#[test]
fn a_scope_is_a_folder_with_all_under_it_and_the_names_that_pass() {
    let everywhere = Scope::default();
    assert!(everywhere.holds(&path("a.md")));
    assert!(everywhere.holds(&path("work/deep/d.md")));

    let work = Scope {
        folder: Some(path("work")),
        names: NameFilter::default(),
        tags: TagFilter::default(),
    };
    assert!(work.holds(&path("work/c.md")));
    assert!(work.holds(&path("work/deep/d.md")));
    assert!(!work.holds(&path("workshop/c.md")));
    assert!(!work.holds(&path("a.md")));

    let named = Scope {
        folder: Some(path("work")),
        names: NameFilter::new("d"),
        tags: TagFilter::default(),
    };
    assert!(named.holds(&path("work/deep/d.md")));
    assert!(!named.holds(&path("work/c.md")));
    // Neither the folders above a note nor its `.md` are its name.
    assert!(!named.holds(&path("work/deep/e.md")));
    assert!(!named.holds(&path("deep/m.md")));
}

#[test]
fn a_short_line_shows_whole_less_the_blanks_it_starts_with() {
    let line = "  - item with word";
    let excerpt = Excerpt::of(line, &one_place(14..18));
    assert_eq!(excerpt.text, "- item with word");
    assert_eq!(excerpt.places, one_place(12..16));
    assert!(!excerpt.starts_cut && !excerpt.ends_cut);

    // Blanks that are what was looked for stay.
    let excerpt = Excerpt::of("    x", &[0..2, 2..4]);
    assert_eq!(excerpt.text, "    x");
    assert_eq!(excerpt.places, [0..2, 2..4]);
    assert!(!excerpt.starts_cut);

    let excerpt = Excerpt::of("", &[]);
    assert_eq!(excerpt.text, "");
    assert_eq!(excerpt.places.len(), 0);
}

#[test]
fn a_long_line_shows_the_part_around_its_first_place() {
    let line = format!("{}needle{}", "a".repeat(300), "b".repeat(300));
    let excerpt = Excerpt::of(&line, &[300..306, 455..465, 500..506]);
    assert_eq!(excerpt.text.len(), SHOWN_BYTES);
    assert_eq!(excerpt.text, line[260..460]);
    // The second place is cut at the text's end, the third is past it.
    assert_eq!(excerpt.places, [40..46, 195..200]);
    assert!(excerpt.starts_cut && excerpt.ends_cut);

    // A place near the line's start leaves the start in.
    let excerpt = Excerpt::of(&line, &one_place(10..12));
    assert_eq!(excerpt.text, line[..200]);
    assert!(!excerpt.starts_cut && excerpt.ends_cut);

    // A place near the line's end leaves the end in.
    let excerpt = Excerpt::of(&line, &one_place(600..606));
    assert_eq!(excerpt.text, line[560..]);
    assert_eq!(excerpt.places, one_place(40..46));
    assert!(excerpt.starts_cut && !excerpt.ends_cut);
}

#[test]
fn a_long_line_is_cut_between_characters() {
    // Each letter takes three bytes, so byte 560 is inside one.
    let line = format!("{}x", "न".repeat(200));
    let excerpt = Excerpt::of(&line, &one_place(600..601));
    assert_eq!(excerpt.text, line[558..]);
    assert_eq!(excerpt.places, one_place(42..43));
    let line = format!("x{}", "न".repeat(200));
    let excerpt = Excerpt::of(&line, &one_place(0..1));
    assert_eq!(excerpt.text, line[..199]);
    assert!(excerpt.ends_cut);
}

#[test]
fn a_notes_lines_are_numbered_as_the_editor_numbers_them() {
    let note = path("n.md");
    let found = lines_found(&query("one"), &note, "one\r\ntwo one\n\nONE one", 10);
    let places: Vec<(usize, Range<usize>)> = found
        .iter()
        .map(|found| (found.line, found.place.clone()))
        .collect();
    assert_eq!(places, [(0, 0..3), (1, 4..7), (3, 0..3)]);
    assert_eq!(found[2].excerpt.places, [0..3, 4..7]);
    assert!(found.iter().all(|found| found.note == note));
    assert_eq!(found[0].excerpt.text, "one");

    assert_eq!(
        lines_found(&query("one"), &note, "one\none\none", 2).len(),
        2
    );
    assert_eq!(lines_found(&query("none"), &note, "one\none", 2).len(), 0);
}

#[test]
fn the_vaults_notes_are_read_in_the_trees_order() {
    let (_folder, vault, tree) = vault_of(&NOTES);
    let search = searched(&vault, &tree, "alpha");
    assert_eq!(
        listed(&search),
        [
            ("work/c.md", 1, "alpha and alpha"),
            ("a.md", 0, "beta Alpha beta"),
            ("b.md", 0, "alpha"),
        ]
    );
    assert_eq!(
        search.tally(),
        VaultTally::Lines {
            lines: 3,
            notes: 3,
            is_cut: false
        }
    );
    assert_eq!(search.lines()[0].place, 2..7);
    assert_eq!(search.lines()[0].excerpt.places, [0..5, 10..15]);
    assert_eq!(search.unread(), 0);
}

#[test]
fn a_folder_and_names_narrow_the_notes_read() {
    let (_folder, vault, tree) = vault_of(&NOTES);
    let mut search = searched(&vault, &tree, "a");
    assert_eq!(search.lines().len(), 6);

    let reading = search.set_folder(Some(path("work")));
    carry_out(&mut search, &vault, &tree, reading);
    assert_eq!(search.folder_index(&tree), Some(1));
    assert_eq!(
        listed(&search),
        [
            ("work/deep/d.md", 0, "delta"),
            ("work/c.md", 0, "gamma"),
            ("work/c.md", 1, "alpha and alpha"),
        ]
    );
    assert_eq!(
        search.tally(),
        VaultTally::Lines {
            lines: 3,
            notes: 2,
            is_cut: false
        }
    );

    let reading = search.set_names("c*".to_owned());
    carry_out(&mut search, &vault, &tree, reading);
    assert_eq!(search.names(), "c*");
    assert_eq!(search.lines().len(), 2);

    let reading = search.set_folder(None);
    carry_out(&mut search, &vault, &tree, reading);
    let reading = search.set_names("b, a".to_owned());
    carry_out(&mut search, &vault, &tree, reading);
    assert_eq!(
        listed(&search),
        [
            ("a.md", 0, "beta Alpha beta"),
            ("b.md", 0, "alpha"),
            ("b.md", 1, "beta"),
        ]
    );
}

#[test]
fn the_switches_narrow_what_is_found() {
    let (_folder, vault, tree) = vault_of(&NOTES);
    let mut search = searched(&vault, &tree, "Alpha");
    assert_eq!(search.lines().len(), 3);
    let reading = search.toggle(MatchSwitch::Case);
    carry_out(&mut search, &vault, &tree, reading);
    assert!(search.matching().has(MatchSwitch::Case));
    assert_eq!(listed(&search), [("a.md", 0, "beta Alpha beta")]);

    let reading = search.toggle(MatchSwitch::Pattern);
    carry_out(&mut search, &vault, &tree, reading);
    let reading = search.set_query("^(beta|gamma)$".to_owned());
    carry_out(&mut search, &vault, &tree, reading);
    assert_eq!(search.query(), "^(beta|gamma)$");
    assert_eq!(
        listed(&search),
        [("work/c.md", 0, "gamma"), ("b.md", 1, "beta")]
    );
}

#[test]
fn the_open_notes_text_is_read_in_the_place_of_its_file() {
    let (_folder, vault, tree) = vault_of(&NOTES);
    let mut search = VaultSearch::default();
    let reading = search.set_query("alpha".to_owned()).unwrap();
    let open = path("a.md");
    let found = reading
        .carried_out(
            &vault,
            &tree,
            &Index::default(),
            Some((&open, "typed\nsince: alpha")),
        )
        .unwrap();
    search.finished(reading.run.ticket, Some(found));
    assert_eq!(
        listed(&search),
        [
            ("work/c.md", 1, "alpha and alpha"),
            ("a.md", 1, "since: alpha"),
            ("b.md", 0, "alpha"),
        ]
    );
}

#[test]
fn a_note_that_cannot_be_read_is_counted_and_the_rest_is_found() {
    let (folder, vault, tree) = vault_of(&NOTES);
    fs::remove_file(folder.path().join("a.md")).unwrap();
    let search = searched(&vault, &tree, "alpha");
    assert_eq!(search.unread(), 1);
    assert_eq!(search.lines().len(), 2);
}

#[test]
fn a_reading_keeps_no_more_lines_than_its_limit() {
    let many = "x\n".repeat(MAX_LINES + 500);
    let (_folder, vault, tree) = vault_of(&[("many.md", many.as_str())]);
    let search = searched(&vault, &tree, "x");
    assert_eq!(
        search.tally(),
        VaultTally::Lines {
            lines: MAX_LINES,
            notes: 1,
            is_cut: true
        }
    );

    // Exactly the limit is no cut reading.
    let full = "x\n".repeat(MAX_LINES);
    let (_folder, vault, tree) = vault_of(&[("full.md", full.as_str())]);
    let search = searched(&vault, &tree, "x");
    assert_eq!(
        search.tally(),
        VaultTally::Lines {
            lines: MAX_LINES,
            notes: 1,
            is_cut: false
        }
    );

    // Notes after the limit was reached are left unread.
    let (_folder, vault, tree) = vault_of(&[("full.md", full.as_str()), ("later.md", "x")]);
    let search = searched(&vault, &tree, "x");
    assert_eq!(
        search.tally(),
        VaultTally::Lines {
            lines: MAX_LINES,
            notes: 1,
            is_cut: true
        }
    );
}

#[test]
fn nothing_is_looked_for_until_something_is_typed() {
    let mut search = VaultSearch::default();
    assert_eq!(search.tally(), VaultTally::Idle);
    assert!(search.set_query(String::new()).is_none());
    assert!(search.read_again().is_none());
    assert!(search.set_names("a".to_owned()).is_none());
    assert_eq!(search.tally(), VaultTally::Idle);
    assert_eq!(search.selected(), None);
    assert!(search.picked().is_none());
}

#[test]
fn text_that_is_no_pattern_is_told_and_starts_no_reading() {
    let (_folder, vault, tree) = vault_of(&NOTES);
    let mut search = searched(&vault, &tree, "(");
    assert_eq!(search.tally(), VaultTally::Nothing);
    assert!(search.toggle(MatchSwitch::Pattern).is_none());
    assert_eq!(search.tally(), VaultTally::Invalid);
    let reading = search.set_query("(a)lpha".to_owned());
    carry_out(&mut search, &vault, &tree, reading);
    assert_eq!(search.lines().len(), 3);
    // A pattern broken again drops what was found.
    assert!(search.set_query("(a".to_owned()).is_none());
    assert_eq!(search.tally(), VaultTally::Invalid);
    assert_eq!(search.lines().len(), 0);
}

#[test]
fn a_newer_reading_stops_the_one_before_and_alone_is_taken() {
    let (_folder, vault, tree) = vault_of(&NOTES);
    let mut search = VaultSearch::default();
    let first = search.set_query("alpha".to_owned()).unwrap();
    assert_eq!(search.tally(), VaultTally::Reading);
    assert!(!first.run.is_stopping());
    let second = search.set_query("beta".to_owned()).unwrap();
    assert!(first.run.is_stopping());
    assert_ne!(first.run.ticket, second.run.ticket);

    // The first was stopped: it gives nothing, and nothing changes.
    assert_eq!(
        first.carried_out(&vault, &tree, &Index::default(), None),
        None
    );
    search.finished(first.run.ticket, None);
    assert_eq!(search.tally(), VaultTally::Reading);
    // Even a result it had found by then is not taken.
    let stale = Found {
        lines: lines_found(&query("x"), &path("x.md"), "x", 1),
        notes: 1,
        is_cut: false,
        unread: 0,
    };
    search.finished(first.run.ticket, Some(stale));
    assert_eq!(search.tally(), VaultTally::Reading);

    let found = second.carried_out(&vault, &tree, &Index::default(), None);
    search.finished(second.run.ticket, found);
    assert_eq!(search.lines().len(), 2);
    // A second answer under the same ticket changes nothing.
    search.finished(second.run.ticket, Some(Found::default()));
    assert_eq!(search.lines().len(), 2);
}

#[test]
fn earlier_lines_stay_while_the_vault_is_read_again() {
    let (_folder, vault, tree) = vault_of(&NOTES);
    let mut search = searched(&vault, &tree, "alpha");
    search.select(2);
    let reading = search.read_again().unwrap();
    assert_eq!(search.lines().len(), 3);
    assert_eq!(search.selected(), Some(2));
    // A reading stopped on the way leaves them too.
    search.finished(reading.run.ticket, None);
    assert_eq!(search.lines().len(), 3);
    // The same search carried out again keeps its selected line.
    let reading = search.read_again();
    carry_out(&mut search, &vault, &tree, reading);
    assert_eq!(search.selected(), Some(2));
}

#[test]
fn the_selection_steps_through_the_lines_and_around_their_ends() {
    let (_folder, vault, tree) = vault_of(&NOTES);
    let mut search = searched(&vault, &tree, "alpha");
    assert_eq!(search.selected(), Some(0));
    assert_eq!(search.picked().unwrap().note, path("work/c.md"));
    search.select_previous();
    assert_eq!(search.selected(), Some(2));
    search.select_next();
    assert_eq!(search.selected(), Some(0));
    search.select_next();
    assert_eq!(search.picked().unwrap().note, path("a.md"));
    search.select(2);
    assert_eq!(search.selected(), Some(2));
    search.select(3);
    assert_eq!(search.selected(), Some(2));

    // With nothing found there is nothing to step through.
    let mut search = searched(&vault, &tree, "omega");
    assert_eq!(search.tally(), VaultTally::Nothing);
    search.select_next();
    search.select_previous();
    assert_eq!(search.selected(), None);
}

#[test]
fn a_closed_vaults_lines_are_forgotten_and_its_reading_stopped() {
    let (_folder, vault, tree) = vault_of(&NOTES);
    let mut search = searched(&vault, &tree, "alpha");
    let reading = search.read_again().unwrap();
    search.forget();
    assert!(reading.run.is_stopping());
    assert_eq!(search.lines().len(), 0);
    assert_eq!(search.selected(), None);
    assert_eq!(search.query(), "alpha");
    // What the stopped reading found is not taken either.
    search.finished(reading.run.ticket, Some(Found::default()));
    assert_eq!(search.tally(), VaultTally::Nothing);
    search.forget();
    assert_eq!(search.lines().len(), 0);
}

#[test]
fn the_dialog_shows_and_hides_and_reads_again_when_it_comes_back() {
    let (_folder, vault, tree) = vault_of(&NOTES);
    let mut search = VaultSearch::default();
    assert!(!search.is_shown());
    assert!(search.show().is_none());
    assert!(search.is_shown());
    let reading = search.set_query("alpha".to_owned()).unwrap();
    search.hide();
    assert!(!search.is_shown());
    assert!(reading.run.is_stopping());
    search.hide();
    // What was typed stays, and the vault is read again.
    let reading = search.show();
    carry_out(&mut search, &vault, &tree, reading);
    assert_eq!(search.lines().len(), 3);
    search.hide();
    assert_eq!(search.lines().len(), 3);
}

#[test]
fn the_selected_lines_note_is_asked_for_once_and_previewed() {
    let (_folder, vault, tree) = vault_of(&NOTES);
    let mut search = VaultSearch::default();
    assert_eq!(search.preview_wanted(), None);
    let reading = search.set_query("alpha".to_owned());
    carry_out(&mut search, &vault, &tree, reading);
    assert!(search.preview().is_none());
    assert_eq!(search.preview_wanted(), Some(path("work/c.md")));
    assert_eq!(search.preview_wanted(), None);

    search.previewed(&path("work/c.md"), Some("gamma\n  alpha and alpha"));
    let preview = search.preview().expect("the note is previewed");
    assert_eq!(preview.document.line_count(), 2);
    assert_eq!(preview.marks.len(), 2);
    assert_eq!(
        preview.document.selection(),
        Some((Position::new(1, 2), Position::new(1, 7)))
    );
    let first_reveal = preview.reveal;
    assert_eq!(search.preview_wanted(), None);

    // Another line's note is asked for; the one held shows no longer.
    search.select_next();
    assert!(search.preview().is_none());
    assert_eq!(search.preview_wanted(), Some(path("a.md")));
    // Text that comes for a note no longer waited for is dropped.
    search.previewed(&path("b.md"), Some("alpha"));
    assert!(search.preview().is_none());
    search.previewed(&path("a.md"), Some("beta Alpha beta"));
    assert_eq!(
        search.preview().unwrap().document.selection(),
        Some((Position::new(0, 5), Position::new(0, 10)))
    );
    // Each place shown is a request of its own to the editor.
    assert_ne!(search.preview().unwrap().reveal, first_reveal);
}

#[test]
fn lines_of_one_note_share_its_preview() {
    let (_folder, vault, tree) = vault_of(&[("n.md", "cat\ndog\ncat cat")]);
    let mut search = searched(&vault, &tree, "cat");
    assert_eq!(search.preview_wanted(), Some(path("n.md")));
    search.previewed(&path("n.md"), Some("cat\ndog\ncat cat"));
    assert_eq!(search.preview().unwrap().marks.len(), 3);
    search.select_next();
    assert_eq!(search.preview_wanted(), None);
    let reveal = search.preview().unwrap().reveal;
    assert_eq!(
        search.preview().unwrap().document.selection(),
        Some((Position::new(2, 0), Position::new(2, 3)))
    );
    search.select_previous();
    assert_eq!(
        search.preview().unwrap().document.head(),
        Position::new(0, 3)
    );
    assert_ne!(search.preview().unwrap().reveal, reveal);
    search.select(1);
    assert_eq!(
        search.preview().unwrap().document.head(),
        Position::new(2, 3)
    );
}

#[test]
fn a_note_that_cannot_be_previewed_is_not_asked_for_again() {
    let (_folder, vault, tree) = vault_of(&NOTES);
    let mut search = searched(&vault, &tree, "alpha");
    assert_eq!(search.preview_wanted(), Some(path("work/c.md")));
    search.previewed(&path("work/c.md"), None);
    assert!(search.preview().is_none());
    assert_eq!(search.preview_wanted(), None);
    // Its line selected again later, it is tried once more.
    search.select_next();
    assert_eq!(search.preview_wanted(), Some(path("a.md")));
    search.select_previous();
    assert_eq!(search.preview_wanted(), Some(path("work/c.md")));
}

#[test]
fn a_new_reading_drops_the_preview_of_the_one_before() {
    let (_folder, vault, tree) = vault_of(&NOTES);
    let mut search = searched(&vault, &tree, "alpha");
    let note = search.preview_wanted().unwrap();
    search.previewed(&note, Some("gamma\n  alpha and alpha"));
    assert!(search.preview().is_some());
    let reading = search.set_query("gamma".to_owned());
    // The earlier lines and their preview stay until the new ones come.
    assert!(search.preview().is_some());
    carry_out(&mut search, &vault, &tree, reading);
    assert!(search.preview().is_none());
    assert_eq!(search.preview_wanted(), Some(path("work/c.md")));
    search.previewed(&path("work/c.md"), Some("gamma\n  alpha and alpha"));
    assert_eq!(search.preview().unwrap().marks.len(), 1);
    search.forget();
    assert!(search.preview().is_none());
    assert_eq!(search.preview_wanted(), None);
}

#[test]
fn a_result_opens_at_its_lines_first_place() {
    let (_folder, vault, tree) = vault_of(&NOTES);
    let mut search = VaultSearch::default();
    assert_eq!(search.place(), None);
    let reading = search.set_query("alpha".to_owned());
    carry_out(&mut search, &vault, &tree, reading);
    let place = search.place().unwrap();
    assert_eq!(
        place,
        SpotInNote {
            note: path("work/c.md"),
            spot: NoteSpot::Run {
                line: 1,
                bytes: 2..7
            }
        }
    );
}

#[test]
fn an_excerpt_reads_as_pieces_with_its_places_told_apart() {
    let excerpt = Excerpt::of("cat and catalog", &[0..3, 8..11]);
    assert_eq!(
        excerpt.pieces(),
        [
            ("cat", true),
            (" and ", false),
            ("cat", true),
            ("alog", false)
        ]
    );
    assert_eq!(Excerpt::of("plain", &[]).pieces(), [("plain", false)]);
    assert_eq!(
        Excerpt::of("xx", &[0..1, 1..2]).pieces(),
        [("x", true), ("x", true)]
    );
}

#[test]
fn a_press_selects_a_line_and_a_second_press_gives_its_place() {
    let (_folder, vault, tree) = vault_of(&NOTES);
    let mut search = searched(&vault, &tree, "alpha");
    assert_eq!(search.pressed(1), None);
    assert_eq!(search.selected(), Some(1));
    assert_eq!(
        search.pressed(1).map(|place| place.note),
        Some(path("a.md"))
    );
    assert_eq!(search.pressed(9), None);
    assert_eq!(search.selected(), Some(1));
    // The first line is selected from the start: one press opens it.
    let mut search = searched(&vault, &tree, "alpha");
    assert!(search.pressed(0).is_some());
}

#[test]
fn the_list_shows_the_selected_line_with_a_few_lines_over_it() {
    let text = "cat\n".repeat(8);
    let (_folder, vault, tree) = vault_of(&[("n.md", text.as_str())]);
    let mut search = searched(&vault, &tree, "cat");
    assert_eq!(search.first_row_to_show(), 0);
    for _ in 0..5 {
        search.select_next();
    }
    assert_eq!(search.first_row_to_show(), 2);
    search.select_previous();
    assert_eq!(search.first_row_to_show(), 1);
}

#[test]
fn the_same_search_read_again_keeps_the_line_selected() {
    let (folder, vault, tree) = vault_of(&NOTES);
    let mut search = searched(&vault, &tree, "alpha");
    search.select(2);
    let kept = search.picked().unwrap().clone();
    let reading = search.read_again();
    carry_out(&mut search, &vault, &tree, reading);
    assert_eq!(search.picked(), Some(&kept));
    // A line the new reading no longer finds gives way to the first.
    std::fs::write(folder.path().join(kept.note.as_str()), "nothing here").unwrap();
    let reading = search.read_again();
    carry_out(&mut search, &vault, &tree, reading);
    assert_eq!(search.selected(), Some(0));
    // Other text looked for starts from the first line.
    search.select(1);
    let reading = search.set_query("a".to_owned());
    carry_out(&mut search, &vault, &tree, reading);
    assert_eq!(search.selected(), Some(0));
}

#[test]
fn a_folder_is_chosen_by_its_number_among_the_trees_folders() {
    let (_folder, vault, tree) = vault_of(&NOTES);
    let mut search = VaultSearch::default();
    assert_eq!(
        VaultSearch::folder_choices(&tree),
        [None, Some(path("work")), Some(path("work/deep"))]
    );
    assert_eq!(search.folder_index(&tree), Some(0));
    assert!(search.choose_folder(&tree, 1).is_none());
    assert_eq!(search.folder_index(&tree), Some(1));
    assert_eq!(search.folder_index(&tree), Some(1));
    assert!(search.choose_folder(&tree, 7).is_none());
    assert_eq!(search.folder_index(&tree), Some(1));
    let reading = search.set_query("alpha".to_owned());
    carry_out(&mut search, &vault, &tree, reading);
    assert_eq!(search.lines().len(), 1);
    // The folder gone from the vault, no choice is the one read.
    assert_eq!(search.folder_index(&Tree::default()), None);
}

#[test]
fn tags_pass_in_any_case_with_or_without_the_mark_and_with_what_is_nested() {
    let tagged =
        |tags: &[&str]| -> Vec<String> { tags.iter().map(|tag| (*tag).to_owned()).collect() };
    let filter = TagFilter::new(" #Work, idea/  \tनोट ");
    assert!(filter.passes(&tagged(&["work"])));
    assert!(filter.passes(&tagged(&["other", "WORK/urgent"])));
    assert!(filter.passes(&tagged(&["Idea"])));
    assert!(filter.passes(&tagged(&["नोट"])));
    assert!(!filter.passes(&tagged(&["workshop"])));
    assert!(!filter.passes(&tagged(&["my/work"])));
    assert!(!filter.passes(&tagged(&[])));

    // Without a tag asked for, every note passes.
    for none in ["", " , # /"] {
        let filter = TagFilter::new(none);
        assert!(filter.is_empty());
        assert!(filter.passes(&tagged(&[])));
        assert!(filter.passes(&tagged(&["any"])));
    }
}

/// Carries `reading` out with the tags `index` holds, the note `open`
/// read as the editor holds it.
fn carry_out_with(
    search: &mut VaultSearch,
    vault: &Vault,
    tree: &Tree,
    index: &Index,
    open: Option<(&VaultPath, &str)>,
    reading: Option<Reading>,
) {
    let reading = reading.expect("a reading starts");
    let found = reading.carried_out(vault, tree, index, open);
    search.finished(reading.run.ticket, found);
}

#[test]
fn tags_narrow_the_notes_read_by_what_the_index_holds() {
    let files = [
        ("plan.md", "---\ntags: [work]\n---\nalpha plan"),
        ("ideas.md", "alpha idea #idea/new"),
        ("bare.md", "alpha bare"),
    ];
    let (_folder, vault, tree) = vault_of(&files);
    let index = Index::read(&vault, &tree, &Index::default());
    let mut search = searched(&vault, &tree, "alpha");
    assert_eq!(search.lines().len(), 3);
    assert!(!search.filters_by_tag());

    let reading = search.set_tags("work".to_owned());
    assert_eq!(search.tags(), "work");
    assert!(search.filters_by_tag());
    carry_out_with(&mut search, &vault, &tree, &index, None, reading);
    assert_eq!(listed(&search), [("plan.md", 3, "alpha plan")]);

    let reading = search.set_tags("#idea, work".to_owned());
    carry_out_with(&mut search, &vault, &tree, &index, None, reading);
    assert_eq!(
        listed(&search),
        [
            ("ideas.md", 0, "alpha idea #idea/new"),
            ("plan.md", 3, "alpha plan")
        ]
    );

    // A note the index has not read carries no tag.
    let reading = search.read_again();
    carry_out_with(&mut search, &vault, &tree, &Index::default(), None, reading);
    assert_eq!(search.lines().len(), 0);

    let reading = search.set_tags(String::new());
    carry_out_with(&mut search, &vault, &tree, &index, None, reading);
    assert_eq!(search.lines().len(), 3);
}

#[test]
fn the_open_notes_tags_are_those_in_the_editor() {
    let files = [
        ("plan.md", "---\ntags: [work]\n---\nalpha plan"),
        ("bare.md", "alpha bare"),
    ];
    let (_folder, vault, tree) = vault_of(&files);
    let index = Index::read(&vault, &tree, &Index::default());
    let mut search = VaultSearch::default();
    search.set_query("alpha".to_owned());
    let reading = search.set_tags("work".to_owned());
    // The tag was taken off the plan and put on the other note, neither
    // saved yet.
    let plan = path("plan.md");
    carry_out_with(
        &mut search,
        &vault,
        &tree,
        &index,
        Some((&plan, "alpha plan")),
        reading,
    );
    assert_eq!(search.lines().len(), 0);
    let bare = path("bare.md");
    let reading = search.read_again();
    carry_out_with(
        &mut search,
        &vault,
        &tree,
        &index,
        Some((&bare, "alpha bare #work")),
        reading,
    );
    assert_eq!(
        listed(&search),
        [
            ("bare.md", 0, "alpha bare #work"),
            ("plan.md", 3, "alpha plan")
        ]
    );
}
