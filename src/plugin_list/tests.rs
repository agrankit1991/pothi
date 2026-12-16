// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `plugin_list.rs`: the list read from a temporary
//! plugins folder and from the plugins inside Pothi.

use super::*;
use crate::plugin_folder::Unread;
use pothi_plugins::Limits;
use std::fs;
use tempfile::TempDir;

/// The plugin the plugin host is tested with: it reads and changes notes.
const FIXTURE: &[u8] =
    include_bytes!("../../crates/pothi-plugins/tests/fixtures/changes-notes.wasm");

fn name(name: &str) -> PluginName {
    PluginName::new(name).unwrap()
}

fn everything() -> BTreeSet<Permission> {
    BTreeSet::from(Permission::ALL)
}

/// The settings that turn on `absent`, which no file is there for, and
/// `tasks`, allowed only to read.
fn turned_on() -> Granted {
    Granted::from([
        (name("absent"), BTreeSet::new()),
        (name("tasks"), BTreeSet::from([Permission::ReadNotes])),
    ])
}

/// The list read from a folder holding the fixture as `tasks.wasm` and
/// a file that is no plugin as `text.wasm`, with `turned_on` on.
fn list() -> (TempDir, PluginList) {
    let folder = TempDir::new().unwrap();
    fs::write(folder.path().join("tasks.wasm"), FIXTURE).unwrap();
    fs::write(folder.path().join("text.wasm"), b"# A note").unwrap();
    let installed = InstalledPlugins::new(Some(folder.path().to_path_buf()));
    let sandbox = Sandbox::new(Limits::default()).unwrap();
    let mut list = PluginList::default();
    list.read(listed(&sandbox, &installed, &turned_on()));
    (folder, list)
}

/// A row's description without the marks Fluent puts around names.
fn described(row: &PluginRow) -> String {
    row.description.replace(['\u{2068}', '\u{2069}'], "")
}

#[test]
fn the_list_holds_every_plugin_there_is_and_every_plugin_turned_on() {
    let (_folder, list) = list();
    let listed = list.listed.as_ref().unwrap();
    let plugin = |name: &str, is_bundled, asks| ListedPlugin {
        name: self::name(name),
        is_bundled,
        asks,
    };
    assert_eq!(
        listed[..],
        [
            plugin("todo", true, Ok(everything())),
            plugin("absent", false, Err(Unusable::Unread(Unread::Missing))),
            plugin("tasks", false, Ok(everything())),
            plugin("text", false, Err(Unusable::NotAPlugin)),
        ]
    );
}

#[test]
fn a_row_says_where_a_plugin_comes_from_and_what_it_asks_for() {
    assert_eq!(PluginList::default().rows(&Granted::new()), None);
    let (_folder, list) = list();
    let rows = list.rows(&turned_on()).unwrap();
    let told: Vec<(&str, String, bool, bool)> = rows
        .iter()
        .map(|row| (row.name.as_str(), described(row), row.is_on, row.can_turn))
        .collect();
    let told: Vec<(&str, &str, bool, bool)> = told
        .iter()
        .map(|(name, described, is_on, can_turn)| (*name, described.as_str(), *is_on, *can_turn))
        .collect();
    assert_eq!(
        told,
        [
            (
                "todo",
                "Comes with Pothi. Reads your notes. Changes your notes.",
                false,
                true
            ),
            (
                "absent",
                "From your plugins folder. Cannot be used: the plugins folder holds no file absent.wasm.",
                true,
                true
            ),
            (
                "tasks",
                "From your plugins folder. Reads your notes. Changes your notes. It asks for more than was allowed, so it does not run. Turn it off and on again to allow what it asks for now.",
                true,
                true
            ),
            (
                "text",
                "From your plugins folder. Cannot be used: its file is not a Pothi plugin.",
                false,
                false
            ),
        ]
    );
    // Allowed all it asks for, a plugin has nothing more to say.
    let all = Granted::from([(name("tasks"), everything())]);
    let rows = list.rows(&all).unwrap();
    assert_eq!(
        described(&rows[2]),
        "From your plugins folder. Reads your notes. Changes your notes."
    );
}

#[test]
fn a_plugin_that_asks_for_nothing_says_so() {
    let mut list = PluginList::default();
    list.read(vec![ListedPlugin {
        name: name("clock"),
        is_bundled: false,
        asks: Ok(BTreeSet::new()),
    }]);
    let rows = list.rows(&Granted::new()).unwrap();
    assert_eq!(
        described(&rows[0]),
        "From your plugins folder. Asks for nothing."
    );
    assert_eq!(
        list.turned(&name("clock"), true),
        Some(ConfigChange::PluginOn {
            plugin: "clock".to_owned(),
            allow: Vec::new(),
        })
    );
}

#[test]
fn turning_a_plugin_on_allows_what_the_list_shows_it_asks_for() {
    let (_folder, list) = list();
    assert_eq!(
        list.turned(&name("todo"), true),
        Some(ConfigChange::PluginOn {
            plugin: "todo".to_owned(),
            allow: vec!["read-notes".to_owned(), "change-notes".to_owned()],
        })
    );
    // A plugin that cannot be used, and one the list does not hold.
    assert_eq!(list.turned(&name("text"), true), None);
    assert_eq!(list.turned(&name("other"), true), None);
    assert_eq!(PluginList::default().turned(&name("todo"), true), None);
    // Any plugin can be turned off, listed or not.
    let off = |plugin: &str| {
        Some(ConfigChange::PluginOff {
            plugin: plugin.to_owned(),
        })
    };
    assert_eq!(list.turned(&name("absent"), false), off("absent"));
    assert_eq!(
        PluginList::default().turned(&name("todo"), false),
        off("todo")
    );
}
