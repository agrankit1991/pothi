// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `bundled_plugins.rs`: the todo plugin as it ships,
//! started from inside Pothi over a temporary vault and used as the app
//! uses any plugin.

use super::*;
use crate::installed_plugins::InstalledPlugins;
use crate::plugin_notes::VaultView;
use crate::plugin_settings::Granted;
use crate::running_plugins::{self, Answered, Gesture, PluginHandle};
use pothi_index::Index;
use pothi_plugins::{Command, Heading, Item, Limits, Panel, Permission, Row, Sandbox};
use pothi_vault::{Vault, VaultPath};
use std::collections::BTreeSet;
use std::fs;
use std::sync::Arc;
use tempfile::TempDir;

fn todo() -> PluginName {
    PluginName::new("todo").unwrap()
}

/// The todo plugin running over a temporary vault.
struct TodoList {
    _folder: TempDir,
    handle: PluginHandle,
    view: VaultView,
    commands: Vec<Command>,
    panel: Panel,
}

impl TodoList {
    /// Starts the plugin over a vault holding `notes`, path and text.
    fn over(notes: &[(&str, &str)]) -> Self {
        let folder = TempDir::new().unwrap();
        for (path, text) in notes {
            let file = folder.path().join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        let indexed = notes
            .iter()
            .map(|(path, text)| (VaultPath::new(path).unwrap(), *text));
        let view = VaultView {
            index: Arc::new(Index::new(indexed)),
            open: None,
        };
        let granted = Granted::from([(todo(), BTreeSet::from(Permission::ALL))]);
        let vault = Vault::open(folder.path()).unwrap();
        let mut starts = running_plugins::start(
            &InstalledPlugins::new(None),
            &granted,
            &vault,
            &view,
            Limits::default(),
        );
        let (_, started) = starts.pop().expect("one plugin was asked for");
        let started = started.expect("the todo plugin starts");
        Self {
            _folder: folder,
            handle: started.handle,
            view,
            commands: started.commands,
            panel: started.panel.expect("the todo plugin has a panel"),
        }
    }

    /// Tells the plugin of `gesture`.
    fn answer(&self, gesture: &Gesture) -> Answered {
        let answered = self.handle.answer(gesture, self.view.clone());
        answered.expect("the todo plugin answers")
    }

    /// The id of the item that reads `text`.
    fn id_of(&self, text: &str) -> String {
        let found = self.panel.rows.iter().find_map(|row| match row {
            Row::Item(item) if item.text == text => Some(item.id.clone()),
            _ => None,
        });
        found.expect("a task of that text is listed")
    }
}

fn heading(text: &str, caption: Option<&str>) -> Row {
    Row::Heading(Heading {
        text: text.to_owned(),
        caption: caption.map(str::to_owned),
    })
}

fn task(note: &str, line: u32, text: &str) -> Row {
    Row::Item(Item {
        id: format!("{note}\n{line}\n{text}"),
        text: text.to_owned(),
        caption: None,
        checked: Some(false),
    })
}

const PLAN: &str = "# Plan\n- [ ] write it\n- [x] start\n- [ ] ship [ ] it\n";

#[test]
fn the_todo_list_ships_inside_pothi_and_asks_to_read_and_change_notes() {
    assert_eq!(component(&PluginName::new("tasks").unwrap()), None);
    let bundled = component(&todo()).expect("the todo plugin is bundled");
    let sandbox = Sandbox::new(Limits::default()).unwrap();
    let plugin = sandbox.load(bundled).unwrap();
    assert_eq!(plugin.asks_for(), &BTreeSet::from(Permission::ALL));
}

#[test]
fn its_panel_lists_open_tasks_under_their_notes() {
    let list = TodoList::over(&[("plan.md", PLAN), ("work/old/done.md", "- [ ] tidy up\n")]);
    assert_eq!(list.panel.title, "Tasks");
    assert_eq!(list.panel.rows_left_out, 0);
    assert_eq!(
        list.panel.rows,
        [
            heading("plan", None),
            task("plan.md", 1, "write it"),
            task("plan.md", 3, "ship [ ] it"),
            heading("done", Some("work/old")),
            task("work/old/done.md", 0, "tidy up"),
        ]
    );
    let commands: Vec<(&str, &str)> = list
        .commands
        .iter()
        .map(|command| (command.id.as_str(), command.name.as_str()))
        .collect();
    assert_eq!(commands, [("show", "Show the vault's tasks")]);
}

#[test]
fn a_vault_without_open_tasks_says_so() {
    let list = TodoList::over(&[("plan.md", "- [x] done\n")]);
    assert_eq!(
        list.panel.rows,
        [Row::Text("No open tasks in this vault.".to_owned())]
    );
}

#[test]
fn tasks_past_what_a_panel_draws_are_counted() {
    let tasks = |count: usize| "- [ ] again\n".repeat(count);
    // A heading and 198 tasks leave the last of 200 rows free.
    let fits = TodoList::over(&[("plan.md", &tasks(198))]);
    assert_eq!(fits.panel.rows.len(), 199);
    assert_eq!(fits.panel.rows[198], task("plan.md", 197, "again"));

    let one_more = TodoList::over(&[("plan.md", &tasks(199))]);
    assert_eq!(one_more.panel.rows.len(), 200);
    assert_eq!(
        one_more.panel.rows[199],
        Row::Text("and 1 more task".to_owned())
    );

    // A note's name is not listed without a task under it.
    let many = TodoList::over(&[("plan.md", &tasks(198)), ("zeta.md", &tasks(3))]);
    assert_eq!(many.panel.rows.len(), 200);
    assert_eq!(
        many.panel.rows[199],
        Row::Text("and 3 more tasks".to_owned())
    );
    assert_eq!(many.panel.rows_left_out, 0);
}

#[test]
fn a_press_on_a_task_leads_to_its_line_and_its_command_leads_nowhere() {
    let list = TodoList::over(&[("plan.md", PLAN)]);
    let pressed = list.answer(&Gesture::Pressed(list.id_of("ship [ ] it")));
    let place = pressed.place.expect("a place");
    assert_eq!((place.note.as_str(), place.line), ("plan.md", 3));
    assert_eq!(pressed.edits, []);
    let shown = list.answer(&Gesture::Run("show".to_owned()));
    assert_eq!((shown.place, shown.edits), (None, Vec::new()));
    assert_eq!(shown.panel.as_ref(), Some(&list.panel));
    // A row the plugin never listed.
    let unknown = list.answer(&Gesture::Pressed("nonsense".to_owned()));
    assert_eq!(unknown.place, None);
}

#[test]
fn a_tick_asks_for_the_box_of_the_listed_task() {
    let list = TodoList::over(&[("plan.md", PLAN)]);
    let ticked = |id: String| {
        let answered = list.answer(&Gesture::Toggled(id));
        let texts = answered.edits.iter().map(|edit| edit.applied_to(PLAN));
        texts.collect::<Vec<Option<String>>>()
    };
    assert_eq!(
        ticked(list.id_of("write it")),
        [Some(
            "# Plan\n- [x] write it\n- [x] start\n- [ ] ship [ ] it\n".to_owned()
        )]
    );
    // The line writes `[ ]` twice: the box before the task's text is
    // the one ticked.
    assert_eq!(
        ticked(list.id_of("ship [ ] it")),
        [Some(
            "# Plan\n- [ ] write it\n- [x] start\n- [x] ship [ ] it\n".to_owned()
        )]
    );
    // The text is listed otherwise than the line holds it: its one box
    // is ticked all the same.
    assert_eq!(
        ticked("plan.md\n1\nwrite  it".to_owned()),
        [Some(
            "# Plan\n- [x] write it\n- [x] start\n- [ ] ship [ ] it\n".to_owned()
        )]
    );
    // A line without an open box, a line with two that match no text,
    // and a row that names no task: nothing is asked for.
    assert_eq!(ticked("plan.md\n2\nstart".to_owned()), []);
    assert_eq!(ticked("plan.md\n3\nother".to_owned()), []);
    assert_eq!(ticked("nonsense".to_owned()), []);
}

#[test]
fn a_task_without_text_is_listed_as_such() {
    let list = TodoList::over(&[("plan.md", "- [ ]\n- [ ] \n")]);
    let texts: Vec<&str> = list
        .panel
        .rows
        .iter()
        .filter_map(|row| match row {
            Row::Item(item) => Some(item.text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(texts, ["(no text)", "(no text)"]);
    // The first line ends at its box, which is ticked all the same.
    let answered = list.answer(&Gesture::Toggled("plan.md\n0\n".to_owned()));
    let text = "- [ ]\n- [ ] \n";
    assert_eq!(
        answered.edits[0].applied_to(text).as_deref(),
        Some("- [x]\n- [ ] \n")
    );
}
