// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `quick_switcher.rs`. As its child module they reach its
//! private items.

use super::*;
use crate::recent_notes::RecentNotes;
use pothi_index::Index;
use pothi_vault::{Entry, EntryKind, Tree};

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

/// A tree of the given notes, with their folders.
fn tree(notes: &[&str]) -> Tree {
    let mut entries = Vec::new();
    for note in notes {
        let note = path(note);
        let mut folder = note.parent();
        while let Some(path) = folder {
            folder = path.parent();
            entries.push(Entry {
                path,
                kind: EntryKind::Folder,
                modified: None,
            });
        }
        entries.push(Entry {
            path: note,
            kind: EntryKind::Note,
            modified: None,
        });
    }
    entries.sort_by(|one, other| one.path.cmp(&other.path));
    entries.dedup();
    Tree::from_entries(entries)
}

fn recent(notes: &[&str]) -> RecentNotes {
    let mut recent = RecentNotes::default();
    for note in notes.iter().rev() {
        recent.opened(&path(note));
    }
    recent
}

/// The choices for `query` as text: a note's path, or "+folder/name" for
/// a note to create.
fn offered(query: &str, tree: &Tree, recent: &RecentNotes, open: Option<&str>) -> Vec<String> {
    let mut switcher = QuickSwitcher::default();
    switcher.set_query(query.into());
    let open = open.map(path);
    let here = path("projects");
    let scope = Scope {
        tree,
        recent,
        open: open.as_ref(),
    };
    switcher
        .choices(scope, &Index::default(), Some(&here), &[], &[])
        .into_iter()
        .map(|choice| match choice {
            Choice::Place {
                destination: Destination::Note(note),
                ..
            } => note.as_str().to_owned(),
            Choice::Place {
                destination: Destination::NewNote { folder, name },
                ..
            } => format!(
                "+{}{name}",
                folder.map_or_else(String::new, |folder| format!("{}/", folder.as_str()))
            ),
            Choice::Command(command) => format!(">{}", command.id()),
            Choice::Template(note) => format!("template {}", note.as_str()),
            Choice::PluginCommand(command) => format!(">{}:{}", command.plugin, command.id),
        })
        .collect()
}

#[test]
fn with_nothing_typed_recent_notes_come_first_then_the_rest_by_path() {
    let tree = tree(&["b.md", "a.md", "projects/c.md", "projects/d.md"]);
    let recent = recent(&["projects/d.md", "gone.md", "b.md", "a.md"]);
    assert_eq!(
        offered(" ", &tree, &recent, Some("a.md")),
        ["projects/d.md", "b.md", "projects/c.md"]
    );
}

#[test]
fn a_note_found_by_an_alias_is_offered_with_it() {
    let tree = tree(&["plan.md", "ideas.md"]);
    let names = Index::new([
        (path("plan.md"), "---\naliases: [Road map]\n---\n"),
        (path("ideas.md"), ""),
    ]);
    let recent = RecentNotes::default();
    let scope = Scope {
        tree: &tree,
        recent: &recent,
        open: None,
    };
    let mut switcher = QuickSwitcher::default();
    switcher.set_query("road".into());
    assert_eq!(
        switcher.choices(scope, &names, None, &[], &[]),
        [Choice::Place {
            destination: Destination::Note(path("plan.md")),
            alias: Some("Road map".to_owned()),
        }]
    );
    switcher.set_query("plan".into());
    assert_eq!(
        switcher.choices(scope, &names, None, &[], &[]),
        [Choice::Place {
            destination: Destination::Note(path("plan.md")),
            alias: None,
        }]
    );
    // A name no note or alias matches is offered as a new note.
    switcher.set_query("fresh".into());
    assert_eq!(
        switcher.choices(scope, &names, None, &[], &[]),
        [Choice::Place {
            destination: Destination::NewNote {
                folder: None,
                name: "fresh".to_owned(),
            },
            alias: None,
        }]
    );
}

#[test]
fn letters_after_the_mark_find_commands_by_name() {
    use crate::app_command::AppCommand;
    let commands: Vec<(Command, String)> = [
        (AppCommand::SaveNote, "Save"),
        (AppCommand::NewNote, "New note"),
        (AppCommand::CloseTab, "Close tab"),
        (AppCommand::NextTab, "Next tab"),
    ]
    .into_iter()
    .map(|(command, name)| (Command::App(command), name.to_owned()))
    .collect();
    let tree = tree(&["tab.md"]);
    let recent = RecentNotes::default();
    let scope = Scope {
        tree: &tree,
        recent: &recent,
        open: None,
    };
    let found = |query: &str| -> Vec<&'static str> {
        let mut switcher = QuickSwitcher::default();
        switcher.set_query(query.into());
        switcher
            .choices(scope, &Index::default(), None, &commands, &[])
            .into_iter()
            .map(|choice| match choice {
                Choice::Command(command) => command.id(),
                Choice::Place { .. } | Choice::Template(_) => "a place",
                Choice::PluginCommand(_) => "a plugin's command",
            })
            .collect()
    };
    // Without the mark the letters find notes.
    assert_eq!(found("tab"), ["a place"]);
    // With it, commands: the better match first, then the order given.
    assert_eq!(found(">tab"), ["tab.close", "tab.next"]);
    assert_eq!(found("  > next "), ["tab.next"]);
    // Letters that start two words outrank letters inside one.
    assert_eq!(found(">nt"), ["tab.next", "note.new"]);
    assert_eq!(found(">zzz").len(), 0);
    // The mark alone lists the commands as given.
    assert_eq!(
        found(">"),
        ["note.save", "note.new", "tab.close", "tab.next"]
    );

    let opened = QuickSwitcher::for_commands();
    assert_eq!(opened.query(), ">");
    assert!(opened.finds_commands());
    assert!(!QuickSwitcher::default().finds_commands());
}

#[test]
fn a_switcher_opened_for_templates_offers_the_notes_of_their_folder() {
    let tree = tree(&[
        "plan.md",
        "templates/daily.md",
        "templates/work/meeting.md",
        "templates.md",
    ]);
    let recent = RecentNotes::default();
    let open = path("templates/daily.md");
    let scope = Scope {
        tree: &tree,
        recent: &recent,
        open: Some(&open),
    };
    let mut switcher = QuickSwitcher::for_templates();
    assert!(switcher.finds_templates());
    assert!(!QuickSwitcher::default().finds_templates());
    let offered = |switcher: &QuickSwitcher| -> Vec<String> {
        switcher
            .template_choices(scope, &Index::default(), &TemplateSettings::default())
            .into_iter()
            .map(|choice| match choice {
                Choice::Template(note) => note.as_str().to_owned(),
                other => panic!("expected a template, got {other:?}"),
            })
            .collect()
    };
    // Every template, the open note among them: its text may go into
    // itself.
    assert_eq!(
        offered(&switcher),
        ["templates/daily.md", "templates/work/meeting.md"]
    );
    switcher.set_query("meet".into());
    assert_eq!(offered(&switcher), ["templates/work/meeting.md"]);
    // A note outside the folder is no template, whatever is typed.
    switcher.set_query("zzz".into());
    assert_eq!(offered(&switcher).len(), 0);
    switcher.set_query("templates.md".into());
    assert!(!offered(&switcher).contains(&"templates.md".to_owned()));
}

#[test]
fn no_more_commands_than_a_screenful_are_offered() {
    use crate::app_command::AppCommand;
    let commands: Vec<(Command, String)> = AppCommand::ALL
        .into_iter()
        .map(|command| (Command::App(command), command.id().to_owned()))
        .collect();
    let tree = tree(&[]);
    let recent = RecentNotes::default();
    let scope = Scope {
        tree: &tree,
        recent: &recent,
        open: None,
    };
    let switcher = QuickSwitcher::for_commands();
    assert_eq!(
        switcher
            .choices(scope, &Index::default(), None, &commands, &[])
            .len(),
        SHOWN
    );
}

#[test]
fn at_most_a_screenful_is_offered() {
    let names: Vec<String> = (0..20)
        .map(|number| format!("note {number:02}.md"))
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let tree = tree(&names);
    let recent = recent(&names);
    assert_eq!(offered("", &tree, &recent, None).len(), SHOWN);
    assert_eq!(offered("note", &tree, &recent, None).len(), SHOWN);
}

#[test]
fn typed_letters_rank_matches_and_ties_go_to_the_shorter_path() {
    let tree = tree(&[
        "projects/roadmap.md",
        "daily/broad.md",
        "roadmap.md",
        "ideas.md",
    ]);
    let recent = RecentNotes::default();
    assert_eq!(
        offered("road", &tree, &recent, None),
        ["roadmap.md", "projects/roadmap.md", "daily/broad.md"]
    );
    // The open note stays findable by name.
    assert_eq!(
        offered("ideas", &tree, &recent, Some("ideas.md")),
        ["ideas.md"]
    );
}

#[test]
fn when_nothing_matches_the_typed_note_is_offered_for_creating() {
    let tree = tree(&["plan.md", "projects/old.md", "daily/day.md"]);
    let recent = RecentNotes::default();
    assert_eq!(
        offered("New idea", &tree, &recent, None),
        ["+projects/New idea"]
    );
    assert_eq!(
        offered("daily/Zest.md", &tree, &recent, None),
        ["+daily/Zest"]
    );
    // A folder's path lists its notes; one that matches nothing names no note.
    assert_eq!(offered("daily/", &tree, &recent, None), ["daily/day.md"]);
    assert_eq!(offered("zzz/", &tree, &recent, None), [] as [&str; 0]);
}

#[test]
fn the_selection_moves_round_the_choices_and_resets_on_typing() {
    let mut switcher = QuickSwitcher::default();
    assert_eq!(switcher.selected(0), None);
    switcher.select_next(0);
    switcher.select_previous(0);
    assert_eq!(switcher.selected(3), Some(0));
    switcher.select_previous(3);
    assert_eq!(switcher.selected(3), Some(2));
    switcher.select_next(3);
    assert_eq!(switcher.selected(3), Some(0));
    switcher.select_next(3);
    switcher.select_next(3);
    // Fewer choices keep the selection within them.
    assert_eq!(switcher.selected(1), Some(0));
    switcher.set_query("x".into());
    assert_eq!(switcher.query(), "x");
    assert_eq!(switcher.selected(3), Some(0));
}

#[test]
fn a_press_is_outside_unless_the_switcher_reported_it_first() {
    let mut switcher = QuickSwitcher::default();
    assert!(switcher.press_landed_outside());
    switcher.pressed_inside();
    assert!(!switcher.press_landed_outside());
    // The report covers one press only.
    assert!(switcher.press_landed_outside());
}

#[test]
fn a_plugins_commands_are_found_among_the_apps() {
    let tree = tree(&["a.md"]);
    let recent = RecentNotes::default();
    let scope = Scope {
        tree: &tree,
        recent: &recent,
        open: None,
    };
    let close_tab = Command::App(crate::app_command::AppCommand::CloseTab);
    let commands = [(close_tab, "Close tab".to_owned())];
    let offered = |id: &str, name: &str| {
        let command = PluginCommand {
            plugin: crate::plugin_name::PluginName::new("tasks").unwrap(),
            id: id.to_owned(),
            name: name.to_owned(),
        };
        (command, name.to_owned())
    };
    let plugin_commands = [
        offered("sort", "Sort the tasks"),
        offered("show", "Show the notes"),
    ];
    let found = |query: &str| -> Vec<String> {
        let mut switcher = QuickSwitcher::default();
        switcher.set_query(query.into());
        switcher
            .choices(scope, &Index::default(), None, &commands, &plugin_commands)
            .into_iter()
            .map(|choice| match choice {
                Choice::Command(command) => command.id().to_owned(),
                Choice::PluginCommand(command) => format!("{}:{}", command.plugin, command.id),
                Choice::Place { .. } | Choice::Template(_) => "a place".to_owned(),
            })
            .collect()
    };
    // With nothing typed after the mark: the app's, then the plugins'.
    assert_eq!(found(">"), [close_tab.id(), "tasks:sort", "tasks:show"]);
    assert_eq!(found(">sort"), ["tasks:sort"]);
    assert_eq!(found(">the notes"), ["tasks:show"]);
}
