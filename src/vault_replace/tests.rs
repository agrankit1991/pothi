// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `vault_replace.rs`, on real files in temporary
//! folders. As its child module they reach its private items.

use super::*;
use crate::text_query::{MatchSwitch, Matching};
use crate::vault_search::{NameFilter, TagFilter};
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;
use tempfile::TempDir;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

/// A query for `text` as typed.
fn query(text: &str) -> TextQuery {
    TextQuery::new(text, Matching::default()).unwrap()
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

const NOTES: [(&str, &str); 5] = [
    ("b.md", "alpha\nbeta"),
    ("a.md", "beta Alpha beta"),
    ("work/c.md", "gamma\r\n  alpha and alpha"),
    ("work/deep/d.md", "delta"),
    ("work/picture.png", "alpha"),
];

/// A replacement of "alpha" by "omega" in the notes `scope` reads, with
/// `open` in the editor.
fn replacing(scope: Scope, open: Option<(VaultPath, Option<String>)>) -> Replacing {
    Replacing {
        run: Runs::default().begin(),
        query: query("alpha"),
        scope,
        template: "omega".to_owned(),
        open,
    }
}

fn text_of(folder: &TempDir, file: &str) -> String {
    fs::read_to_string(folder.path().join(file)).unwrap()
}

/// The texts kept as versions of `note`, newest first.
fn versions_of(vault: &Vault, note: &str) -> Vec<String> {
    let note = path(note);
    vault
        .versions(&note)
        .unwrap()
        .iter()
        .map(|version| vault.read_version(&note, version).unwrap())
        .collect()
}

#[test]
fn every_place_of_a_text_is_replaced_and_line_breaks_stay() {
    assert_eq!(
        replaced_text(
            &query("alpha"),
            "one alpha\r\ntwo Alpha, alpha\nalpha\r",
            "X"
        ),
        Some(("one X\r\ntwo X, X\nX\r".to_owned(), 4))
    );
    assert_eq!(replaced_text(&query("alpha"), "beta\ngamma\n", "X"), None);
    assert_eq!(replaced_text(&query("alpha"), "", "X"), None);
    assert_eq!(replaced_text(&TextQuery::default(), "alpha", "X"), None);
    // Putting nothing in takes the text out.
    assert_eq!(
        replaced_text(&query("alpha "), "an alpha day\n", ""),
        Some(("an day\n".to_owned(), 1))
    );
}

#[test]
fn a_patterns_groups_go_into_what_is_put_in() {
    let mut matching = Matching::default();
    matching.toggle(MatchSwitch::Pattern);
    let pattern = TextQuery::new(r"(\w+)@(\w+)", matching).unwrap();
    assert_eq!(
        replaced_text(&pattern, "a@b and c@d\nnone", "$2 at $1"),
        Some(("b at a and d at c\nnone".to_owned(), 2))
    );
}

#[test]
fn notes_that_hold_the_text_are_rewritten_with_their_old_text_kept() {
    let (folder, vault, tree) = vault_of(&NOTES);
    let done = replacing(Scope::default(), None).carried_out(&vault, &tree, &Index::default());
    assert_eq!(
        done,
        Replaced {
            places: 4,
            notes: 3,
            ..Replaced::default()
        }
    );
    assert_eq!(text_of(&folder, "b.md"), "omega\nbeta");
    assert_eq!(text_of(&folder, "a.md"), "beta omega beta");
    assert_eq!(text_of(&folder, "work/c.md"), "gamma\r\n  omega and omega");
    assert_eq!(versions_of(&vault, "b.md"), ["alpha\nbeta"]);
    assert_eq!(versions_of(&vault, "a.md"), ["beta Alpha beta"]);
    assert_eq!(
        versions_of(&vault, "work/c.md"),
        ["gamma\r\n  alpha and alpha"]
    );
    // A note without the text is not written, and an image never is.
    assert_eq!(text_of(&folder, "work/deep/d.md"), "delta");
    assert_eq!(versions_of(&vault, "work/deep/d.md").len(), 0);
    assert_eq!(text_of(&folder, "work/picture.png"), "alpha");
}

#[test]
fn only_the_notes_the_search_reads_are_rewritten() {
    let (folder, vault, tree) = vault_of(&NOTES);
    let scope = Scope {
        folder: Some(path("work")),
        names: NameFilter::new("c"),
        tags: TagFilter::default(),
    };
    let done = replacing(scope, None).carried_out(&vault, &tree, &Index::default());
    assert_eq!((done.places, done.notes), (2, 1));
    assert_eq!(text_of(&folder, "b.md"), "alpha\nbeta");
    assert_eq!(text_of(&folder, "a.md"), "beta Alpha beta");
}

#[test]
fn notes_are_chosen_by_the_tags_the_index_holds() {
    let (folder, vault, tree) = vault_of(&[("tagged.md", "#work alpha"), ("plain.md", "alpha")]);
    let index = Index::read(&vault, &tree, &Index::default());
    let scope = Scope {
        tags: TagFilter::new("work"),
        ..Scope::default()
    };
    let done = replacing(scope, None).carried_out(&vault, &tree, &index);
    assert_eq!((done.places, done.notes), (1, 1));
    assert_eq!(text_of(&folder, "tagged.md"), "#work omega");
    assert_eq!(text_of(&folder, "plain.md"), "alpha");
}

#[test]
fn the_open_note_is_left_alone_on_disk_and_its_text_from_before_is_kept() {
    let (folder, vault, tree) = vault_of(&NOTES);
    let open = Some((path("a.md"), Some("typed alpha, not saved".to_owned())));
    let done = replacing(Scope::default(), open).carried_out(&vault, &tree, &Index::default());
    assert_eq!((done.places, done.notes), (3, 2));
    assert_eq!(text_of(&folder, "a.md"), "beta Alpha beta");
    assert_eq!(versions_of(&vault, "a.md"), ["typed alpha, not saved"]);

    // An open note the replacement did not change keeps no version.
    let (_folder, vault, tree) = vault_of(&[("d.md", "delta")]);
    let open = Some((path("d.md"), None));
    let done = replacing(Scope::default(), open).carried_out(&vault, &tree, &Index::default());
    assert_eq!(done, Replaced::default());
    assert_eq!(versions_of(&vault, "d.md").len(), 0);
}

#[cfg(unix)]
#[test]
fn a_note_that_cannot_be_written_or_read_is_counted_and_stays() {
    let (folder, vault, tree) = vault_of(&NOTES);
    let read_only = folder.path().join("b.md");
    fs::set_permissions(&read_only, fs::Permissions::from_mode(0o444)).unwrap();
    fs::remove_file(folder.path().join("a.md")).unwrap();
    let done = replacing(Scope::default(), None).carried_out(&vault, &tree, &Index::default());
    assert_eq!(
        done,
        Replaced {
            places: 2,
            notes: 1,
            missed: 1,
            unread: 1,
            is_stopped: false,
        }
    );
    assert_eq!(text_of(&folder, "b.md"), "alpha\nbeta");
}

#[test]
fn a_note_whose_text_cannot_be_kept_is_not_rewritten() {
    let (folder, vault, tree) = vault_of(&NOTES);
    // Where the versions go is a file: nothing can be kept there.
    fs::write(folder.path().join(".pothi"), "in the way").unwrap();
    let open = Some((path("a.md"), Some("alpha in the editor".to_owned())));
    let done = replacing(Scope::default(), open).carried_out(&vault, &tree, &Index::default());
    assert_eq!(
        done,
        Replaced {
            missed: 2,
            ..Replaced::default()
        }
    );
    assert_eq!(text_of(&folder, "b.md"), "alpha\nbeta");
    assert_eq!(text_of(&folder, "work/c.md"), "gamma\r\n  alpha and alpha");
}

#[test]
fn a_replacement_asked_to_stop_touches_no_further_note() {
    let (folder, vault, tree) = vault_of(&NOTES);
    let stopped = replacing(Scope::default(), None);
    stopped.run.ask_to_stop();
    let done = stopped.carried_out(&vault, &tree, &Index::default());
    assert_eq!(
        done,
        Replaced {
            is_stopped: true,
            ..Replaced::default()
        }
    );
    assert_eq!(text_of(&folder, "b.md"), "alpha\nbeta");
}

const FOUND: Option<VaultTally> = Some(VaultTally::Lines {
    lines: 3,
    notes: 2,
    is_cut: false,
});

const ASKING: ReplaceStage = ReplaceStage::Asking {
    lines: 3,
    notes: 2,
    is_cut: false,
};

/// The replacing part showing, with "omega" to put in.
fn shown() -> VaultReplace {
    let mut replace = VaultReplace::default();
    replace.set_shown(true);
    replace.set_template("omega".to_owned());
    replace
}

#[test]
fn a_question_is_asked_only_of_a_settled_search_that_found_lines() {
    let mut replace = VaultReplace::default();
    assert!(!replace.is_shown());
    // Put away, it asks nothing.
    assert!(!replace.can_ask(FOUND));
    replace.ask(FOUND);
    assert_eq!(replace.stage(), ReplaceStage::Idle);
    replace.toggle();
    assert!(replace.is_shown());
    for nothing in [
        None,
        Some(VaultTally::Idle),
        Some(VaultTally::Nothing),
        Some(VaultTally::Invalid),
    ] {
        assert!(!replace.can_ask(nothing));
        replace.ask(nothing);
        assert_eq!(replace.stage(), ReplaceStage::Idle);
    }
    assert!(replace.can_ask(FOUND));
    replace.ask(FOUND);
    assert_eq!(replace.stage(), ASKING);
    // One question at a time.
    assert!(!replace.can_ask(FOUND));

    // Another text to put in is another question.
    replace.set_template("omega".to_owned());
    assert_eq!(replace.template(), "omega");
    assert_eq!(replace.stage(), ReplaceStage::Idle);

    replace.ask(FOUND);
    assert!(replace.cancel());
    assert_eq!(replace.stage(), ReplaceStage::Idle);
    assert!(!replace.cancel());

    replace.ask(FOUND);
    replace.toggle();
    assert!(!replace.is_shown());
    assert_eq!(replace.stage(), ReplaceStage::Idle);
}

#[test]
fn a_question_follows_what_the_search_finds_on_reading_again() {
    let mut replace = shown();
    // Nothing asked: a new reading asks nothing.
    replace.found_again(FOUND);
    assert_eq!(replace.stage(), ReplaceStage::Idle);
    replace.ask(FOUND);
    replace.found_again(Some(VaultTally::Lines {
        lines: 1,
        notes: 1,
        is_cut: true,
    }));
    assert_eq!(
        replace.stage(),
        ReplaceStage::Asking {
            lines: 1,
            notes: 1,
            is_cut: true
        }
    );
    replace.found_again(Some(VaultTally::Nothing));
    assert_eq!(replace.stage(), ReplaceStage::Idle);
}

#[test]
fn nothing_starts_without_the_question_or_without_a_search() {
    let mut replace = shown();
    let looked_for = || Some((query("alpha"), Scope::default()));
    assert!(replace.begin(looked_for(), None).is_none());
    assert_eq!(replace.stage(), ReplaceStage::Idle);
    replace.ask(FOUND);
    assert!(replace.begin(None, None).is_none());
    assert_eq!(replace.stage(), ReplaceStage::Idle);
    // Nothing is under way to stop or to finish.
    replace.stop();
    assert!(!replace.finished(Runs::default().begin().ticket, Replaced::default()));
}

#[test]
fn an_agreed_replacement_edits_the_open_note_and_reports_both_parts() {
    let mut replace = shown();
    replace.ask(FOUND);
    let open = path("a.md");
    let mut document = Document::new("alpha here\nand Alpha there");
    let (replacing, edit) = replace
        .begin(
            Some((query("alpha"), Scope::default())),
            Some((&open, &document)),
        )
        .expect("the question was asked");
    assert_eq!(replace.stage(), ReplaceStage::Replacing);
    assert_eq!(
        replacing.open,
        Some((open.clone(), Some("alpha here\nand Alpha there".to_owned())))
    );
    document.perform(edit.expect("the open note holds the text"));
    assert_eq!(document.text(), "omega here\nand omega there");
    // One step takes it back.
    document.perform(Action::Undo);
    assert_eq!(document.text(), "alpha here\nand Alpha there");

    // While it runs, nothing else is asked and the stage holds.
    assert!(!replace.can_ask(FOUND));
    replace.ask(FOUND);
    replace.settle();
    replace.found_again(FOUND);
    assert_eq!(replace.stage(), ReplaceStage::Replacing);

    let on_disk = Replaced {
        places: 2,
        notes: 1,
        missed: 1,
        unread: 0,
        is_stopped: true,
    };
    // Another flow's ticket of the same number is told apart by the app,
    // which sends each flow's messages to that flow; a later ticket of
    // this flow's is no match.
    let later = replace.runs.begin();
    assert!(!replace.finished(later.ticket, on_disk));
    assert!(replace.finished(replacing.run.ticket, on_disk));
    assert_eq!(
        replace.stage(),
        ReplaceStage::Done(Replaced {
            places: 4,
            notes: 2,
            missed: 1,
            unread: 0,
            is_stopped: true,
        })
    );
    assert!(!replace.finished(replacing.run.ticket, on_disk));
    // A report makes way for the next question.
    replace.ask(FOUND);
    assert_eq!(replace.stage(), ASKING);
}

#[test]
fn an_open_note_the_search_does_not_read_or_without_the_text_gets_no_edit() {
    let open = path("a.md");
    let document = Document::new("alpha here");
    let elsewhere = Scope {
        folder: Some(path("work")),
        ..Scope::default()
    };
    let untagged = Scope {
        tags: TagFilter::new("work"),
        ..Scope::default()
    };
    for (looked_for, scope) in [
        (query("alpha"), elsewhere),
        (query("alpha"), untagged),
        (query("nowhere"), Scope::default()),
    ] {
        let mut replace = shown();
        replace.ask(FOUND);
        let (replacing, edit) = replace
            .begin(Some((looked_for, scope)), Some((&open, &document)))
            .expect("the question was asked");
        assert!(edit.is_none());
        // It is left alone on disk all the same: the editor holds it.
        assert_eq!(replacing.open, Some((open.clone(), None)));
        assert!(replace.finished(replacing.run.ticket, Replaced::default()));
        assert_eq!(replace.stage(), ReplaceStage::Done(Replaced::default()));
    }
}

#[test]
fn an_open_note_is_read_by_the_tags_its_text_names() {
    let open = path("a.md");
    let document = Document::new("#work alpha");
    let tagged = Scope {
        tags: TagFilter::new("work"),
        ..Scope::default()
    };
    let mut replace = shown();
    replace.ask(FOUND);
    let (_, edit) = replace
        .begin(Some((query("alpha"), tagged)), Some((&open, &document)))
        .expect("the question was asked");
    assert!(edit.is_some());
}

#[test]
fn a_replacement_stops_when_asked_and_when_the_vault_closes() {
    let mut replace = shown();
    replace.ask(FOUND);
    let (replacing, _) = replace
        .begin(Some((query("alpha"), Scope::default())), None)
        .expect("the question was asked");
    assert!(!replacing.run.is_stopping());
    replace.stop();
    assert!(replacing.run.is_stopping());
    assert_eq!(replace.stage(), ReplaceStage::Replacing);

    replace.ask(FOUND);
    let mut replace = shown();
    replace.ask(FOUND);
    let (replacing, _) = replace
        .begin(Some((query("alpha"), Scope::default())), None)
        .expect("the question was asked");
    replace.forget();
    assert!(replacing.run.is_stopping());
    assert_eq!(replace.stage(), ReplaceStage::Idle);
    // Its report does not show, and what was typed stays.
    assert!(!replace.finished(replacing.run.ticket, Replaced::default()));
    assert_eq!(replace.stage(), ReplaceStage::Idle);
    assert_eq!(replace.template(), "omega");
}
