// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `destination.rs`. As its child module they reach its
//! private items.

use super::*;
use pothi_vault::Entry;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

/// A vault with `projects/old.md`, `projects/ideas/` and `plan.md`.
fn vault() -> (Index, Tree) {
    let index = Index::new([(path("projects/old.md"), ""), (path("plan.md"), "")]);
    let tree = Tree::from_entries(vec![
        Entry {
            path: path("projects"),
            kind: EntryKind::Folder,
            modified: None,
        },
        Entry {
            path: path("projects/ideas"),
            kind: EntryKind::Folder,
            modified: None,
        },
        Entry {
            path: path("projects/old.md"),
            kind: EntryKind::Note,
            modified: None,
        },
        Entry {
            path: path("plan.md"),
            kind: EntryKind::Note,
            modified: None,
        },
    ]);
    (index, tree)
}

fn link(target: &str, form: LinkForm) -> Link {
    Link {
        target: target.into(),
        heading: None,
        form,
        range: 0..1,
        written: None,
    }
}

/// Where a wikilink to `target` in `from` leads.
fn leads(target: &str, from: &str) -> Option<Destination> {
    let (index, tree) = vault();
    destination(
        &link(target, LinkForm::Wikilink),
        &path(from),
        &index,
        &tree,
    )
}

fn new_note(folder: Option<&str>, name: &str) -> Destination {
    Destination::NewNote {
        folder: folder.map(path),
        name: name.into(),
    }
}

#[test]
fn a_link_to_an_existing_note_leads_to_it() {
    assert_eq!(
        leads("old", "plan.md"),
        Some(Destination::Note(path("projects/old.md")))
    );
}

#[test]
fn links_within_the_note_and_embeds_lead_nowhere() {
    assert_eq!(leads("plan", "plan.md"), None);
    assert_eq!(leads("", "plan.md"), None);
    let (index, tree) = vault();
    let embed = link("old", LinkForm::Embed);
    assert_eq!(destination(&embed, &path("plan.md"), &index, &tree), None);
}

#[test]
fn a_link_to_an_image_leads_nowhere_and_asks_for_no_note() {
    let index = Index::new([(path("pics/Shot.png"), ""), (path("plan.md"), "")]);
    let tree = Tree::from_entries(Vec::new());
    let shot = link("Shot.png", LinkForm::Wikilink);
    assert_eq!(destination(&shot, &path("plan.md"), &index, &tree), None);
}

#[test]
fn a_missing_note_goes_beside_the_linking_note() {
    assert_eq!(
        leads("New idea", "projects/old.md"),
        Some(new_note(Some("projects"), "New idea"))
    );
    assert_eq!(
        leads("New idea.MD", "plan.md"),
        Some(new_note(None, "New idea"))
    );
    let (index, tree) = vault();
    let markdown = link("Fresh.md", LinkForm::Markdown);
    assert_eq!(
        destination(&markdown, &path("projects/old.md"), &index, &tree),
        Some(new_note(Some("projects"), "Fresh"))
    );
}

#[test]
fn a_missing_notes_folder_is_read_from_the_linking_note_then_the_top() {
    assert_eq!(
        leads("ideas/Spark", "projects/old.md"),
        Some(new_note(Some("projects/ideas"), "Spark"))
    );
    assert_eq!(
        leads("projects/ideas/Spark", "plan.md"),
        Some(new_note(Some("projects/ideas"), "Spark"))
    );
    assert_eq!(
        leads("../projects/Spark", "projects/old.md"),
        Some(new_note(Some("projects"), "Spark"))
    );
    // A folder that does not exist falls back to the linking note's.
    assert_eq!(
        leads("nowhere/Spark", "projects/old.md"),
        Some(new_note(Some("projects"), "Spark"))
    );
    assert_eq!(
        leads("../../x/Spark", "plan.md"),
        Some(new_note(None, "Spark"))
    );
}

#[test]
fn a_target_with_no_name_leads_nowhere() {
    assert_eq!(leads("projects/", "plan.md"), None);
    assert_eq!(leads(".md", "plan.md"), None);
}

#[test]
fn md_is_cut_once_in_any_case() {
    assert_eq!(without_md("Plan.md"), "Plan");
    assert_eq!(without_md("Plan.MD.md"), "Plan.MD");
    assert_eq!(without_md("md"), "md");
    assert_eq!(without_md("खाना"), "खाना");
}

/// Where a wikilink to `target` with `heading` after its `#`, written in
/// `from`, leads within a note.
fn spot_of(target: &str, heading: &str, form: LinkForm, from: &str) -> Option<(String, NoteSpot)> {
    let (index, _) = vault();
    let link = Link {
        heading: Some(heading.into()),
        ..link(target, form)
    };
    heading_spot(&link, &path(from), &index)
        .map(|place| (place.note.as_str().to_owned(), place.spot))
}

#[test]
fn a_link_to_a_heading_leads_to_it_in_the_links_note_or_the_note_itself() {
    let heading = |name: &str| NoteSpot::Heading(name.into());
    assert_eq!(
        spot_of("old", "Plans", LinkForm::Wikilink, "plan.md"),
        Some(("projects/old.md".into(), heading("Plans")))
    );
    assert_eq!(
        spot_of("projects/old.md", "Plans", LinkForm::Markdown, "plan.md"),
        Some(("projects/old.md".into(), heading("Plans")))
    );
    // Without a note the heading is one of the linking note.
    assert_eq!(
        spot_of("", "Plans", LinkForm::Wikilink, "plan.md"),
        Some(("plan.md".into(), heading("Plans")))
    );
    assert_eq!(
        spot_of("plan", "Plans", LinkForm::Wikilink, "plan.md"),
        Some(("plan.md".into(), heading("Plans")))
    );
}

#[test]
fn a_link_leads_to_no_heading_without_one_or_without_its_note() {
    let (index, _) = vault();
    let plain = link("old", LinkForm::Wikilink);
    assert_eq!(heading_spot(&plain, &path("plan.md"), &index), None);
    // A missing note is asked for, whatever heading the link names.
    assert_eq!(
        spot_of("missing", "Plans", LinkForm::Wikilink, "plan.md"),
        None
    );
    assert_eq!(spot_of("old", "Plans", LinkForm::Embed, "plan.md"), None);
    // A reference to a block is no heading.
    assert_eq!(spot_of("old", "^a1b2", LinkForm::Wikilink, "plan.md"), None);
    assert_eq!(spot_of("old", "", LinkForm::Wikilink, "plan.md"), None);
}
