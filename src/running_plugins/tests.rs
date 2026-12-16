// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `running_plugins.rs`: the plugin the plugin host is
//! tested with (`crates/pothi-plugins/fixture-plugin`), started from a
//! temporary plugins folder over a temporary vault.

use super::*;
use crate::plugin_folder::Unread;
use pothi_index::Index;
use pothi_plugins::Row;
use pothi_vault::VaultPath;
use std::fs;
use tempfile::TempDir;

/// The fixture that reads and changes notes.
const CHANGES_NOTES: &[u8] =
    include_bytes!("../../crates/pothi-plugins/tests/fixtures/changes-notes.wasm");

/// The fixture built against WASI, which Pothi does not offer.
const BUILT_FOR_WASI: &[u8] =
    include_bytes!("../../crates/pothi-plugins/tests/fixtures/built-for-wasi.wasm");

const HOME: &str = "- [ ] Buy milk\n";

fn name(name: &str) -> PluginName {
    PluginName::new(name).unwrap()
}

fn everything() -> BTreeSet<Permission> {
    BTreeSet::from(Permission::ALL)
}

/// A view of a vault whose `home.md` holds `home`.
fn view(home: &str) -> VaultView {
    let home_note = VaultPath::new("home.md").unwrap();
    VaultView {
        index: Arc::new(Index::new([(home_note, home)])),
        open: None,
    }
}

/// A vault with `home.md`, and a plugins folder holding the fixture as
/// `tasks.wasm`, a file that is no plugin as `text.wasm` and the fixture
/// built for WASI as `wasi.wasm`.
struct Fixture {
    _vault_folder: TempDir,
    plugins: TempDir,
    vault: Vault,
}

impl Fixture {
    fn new() -> Self {
        let vault_folder = TempDir::new().unwrap();
        fs::write(vault_folder.path().join("home.md"), HOME).unwrap();
        let plugins = TempDir::new().unwrap();
        fs::write(plugins.path().join("tasks.wasm"), CHANGES_NOTES).unwrap();
        fs::write(plugins.path().join("text.wasm"), b"# A note").unwrap();
        fs::write(plugins.path().join("wasi.wasm"), BUILT_FOR_WASI).unwrap();
        let vault = Vault::open(vault_folder.path()).unwrap();
        Self {
            _vault_folder: vault_folder,
            plugins,
            vault,
        }
    }

    /// Starts the plugins of `granted` within `limits`.
    fn start(&self, granted: &[(&str, BTreeSet<Permission>)], limits: Limits) -> Starts {
        let granted: Granted = granted
            .iter()
            .map(|(plugin, granted)| (name(plugin), granted.clone()))
            .collect();
        let installed = InstalledPlugins::new(Some(self.plugins.path().to_path_buf()));
        start(&installed, &granted, &self.vault, &view(HOME), limits)
    }

    /// The fixture plugin running as `tasks`, with everything granted.
    fn running(&self) -> RunningPlugins {
        let mut plugins = RunningPlugins::default();
        let starts = self.start(&[("tasks", everything())], Limits::default());
        assert_eq!(plugins.started(plugins.run(), starts), []);
        plugins
    }
}

/// Calls the plugin `tasks` of `plugins` and takes its answer in.
fn call(plugins: &mut RunningPlugins, gesture: &Gesture, view: VaultView) -> Outcome {
    let handle = plugins.handle(&name("tasks")).expect("tasks is running");
    let answer = Answer {
        plugin: name("tasks"),
        run: plugins.run(),
        is_command: matches!(gesture, Gesture::Run(_)),
        outcome: handle.answer(gesture, view),
    };
    plugins.answered(answer)
}

fn rows(plugins: &RunningPlugins) -> Vec<(&str, &str)> {
    let (_, panel) = plugins.panels().next().expect("a panel");
    let rows = panel.rows.iter();
    rows.filter_map(|row| match row {
        Row::Item(item) => Some((item.text.as_str(), item.id.as_str())),
        Row::Heading(_) | Row::Text(_) => None,
    })
    .collect()
}

#[test]
fn a_plugin_turned_on_starts_with_its_commands_and_its_panel() {
    let fixture = Fixture::new();
    let plugins = fixture.running();
    assert_eq!(plugins.names(), [name("tasks")]);
    let commands = plugins.commands();
    let told: Vec<(&str, &str, &str)> = commands
        .iter()
        .map(|(command, found_by)| {
            assert_eq!(command.plugin, name("tasks"));
            (
                command.id.as_str(),
                command.name.as_str(),
                found_by.as_str(),
            )
        })
        .collect();
    assert_eq!(
        told,
        [
            ("count", "Fixture: count a run", "Fixture: count a run"),
            ("hide", "Fixture: hide the panel", "Fixture: hide the panel")
        ]
    );
    assert_eq!(rows(&plugins), [("Buy milk", "home.md\n0\nBuy milk")]);
    assert_eq!(
        format!("{:?}", plugins.handle(&name("tasks"))),
        "Some(PluginHandle(..))"
    );
    assert!(plugins.handle(&name("other")).is_none());
}

#[test]
fn a_plugin_that_cannot_be_started_says_why() {
    let fixture = Fixture::new();
    let read_only = BTreeSet::from([Permission::ReadNotes]);
    let starts = fixture.start(
        &[
            ("missing", everything()),
            ("tasks", read_only),
            ("text", everything()),
            ("wasi", everything()),
        ],
        Limits::default(),
    );
    let mut plugins = RunningPlugins::default();
    let failed = plugins.started(plugins.run(), starts);
    assert_eq!(plugins.names(), []);
    let reasons: Vec<&NotStarted> = failed.iter().map(|(_, reason)| reason).collect();
    assert!(matches!(
        reasons[..],
        [
            NotStarted::Unusable(Unusable::Unread(Unread::Missing)),
            NotStarted::NotGranted(missing),
            NotStarted::Unusable(Unusable::NotAPlugin),
            NotStarted::Unusable(Unusable::AsksForUnknown(asked)),
        ] if *missing == BTreeSet::from([Permission::ChangeNotes]) && asked.starts_with("wasi:")
    ));
    let told: Vec<String> = failed
        .iter()
        .map(|(name, reason)| reason.told(name).replace(['\u{2068}', '\u{2069}'], ""))
        .collect();
    assert_eq!(
        told[..3],
        [
            "The plugin missing was not started: the plugins folder holds no file missing.wasm.",
            "The plugin tasks was not started: it asks for more than its settings allow (change-notes).",
            "The plugin text was not started: its file is not a Pothi plugin.",
        ]
    );
    assert!(told[3].starts_with(
        "The plugin wasi was not started: it asks for something Pothi does not offer (wasi:"
    ));
    let unread = NotStarted::Unusable(Unusable::Unread(Unread::TooLarge)).told(&name("huge"));
    assert!(unread.contains("its file could not be read."), "{unread}");
}

#[test]
fn a_plugin_that_cannot_run_within_its_limits_is_not_started() {
    let fixture = Fixture::new();
    let cramped = Limits {
        memory_bytes: 1,
        ..Limits::default()
    };
    let starts = fixture.start(&[("tasks", everything())], cramped);
    assert!(matches!(&starts[..], [(_, Err(NotStarted::Failed))]));
    // Too little work to answer even once.
    let starved = Limits {
        fuel_per_call: 10,
        ..Limits::default()
    };
    let starts = fixture.start(&[("tasks", everything())], starved);
    assert!(matches!(&starts[..], [(_, Err(NotStarted::Failed))]));
    let told = NotStarted::Failed.told(&name("tasks"));
    assert!(told.contains("it stopped while starting."), "{told}");
}

#[test]
fn a_pressed_row_leads_to_its_place_and_a_ticked_one_asks_for_its_edit() {
    let fixture = Fixture::new();
    let mut plugins = fixture.running();
    let row = rows(&plugins)[0].1.to_owned();
    let Outcome::Follow(Some(place), edits, false) =
        call(&mut plugins, &Gesture::Pressed(row.clone()), view(HOME))
    else {
        panic!("a press on a task's row answers with its place");
    };
    assert_eq!((place.note.as_str(), place.line), ("home.md", 0));
    assert_eq!(edits, []);

    let Outcome::Follow(None, edits, false) =
        call(&mut plugins, &Gesture::Toggled(row), view(HOME))
    else {
        panic!("a tick answers with no place");
    };
    assert_eq!(edits.len(), 1);
    assert_eq!(
        edits[0].applied_to(HOME).as_deref(),
        Some("- [x] Buy milk\n")
    );
    // The note is as it was: the edit is the app's to make.
    assert_eq!(fixture.vault.read(edits[0].note()).unwrap().text, HOME);
}

#[test]
fn a_panel_follows_the_vault_and_the_plugins_commands() {
    let fixture = Fixture::new();
    let mut plugins = fixture.running();
    let more = "- [ ] Buy milk\n- [ ] Bake\n";
    assert_eq!(
        call(&mut plugins, &Gesture::Refresh, view(more)),
        Outcome::Follow(None, Vec::new(), false)
    );
    let texts: Vec<&str> = rows(&plugins).into_iter().map(|(text, _)| text).collect();
    assert_eq!(texts, ["Buy milk", "Bake"]);
    assert_eq!(
        call(&mut plugins, &Gesture::Run("hide".to_owned()), view(more)),
        Outcome::Follow(None, Vec::new(), false)
    );
    assert_eq!(plugins.panels().count(), 0);
}

#[test]
fn a_plugin_that_stops_is_dropped() {
    let fixture = Fixture::new();
    let mut plugins = fixture.running();
    assert_eq!(
        call(&mut plugins, &Gesture::Run("trap".to_owned()), view(HOME)),
        Outcome::Stopped
    );
    assert_eq!(plugins.names(), []);
    assert_eq!(plugins.commands(), []);
}

#[test]
fn answers_and_starts_from_a_vault_since_closed_are_passed_over() {
    let fixture = Fixture::new();
    let mut plugins = fixture.running();
    let handle = plugins.handle(&name("tasks")).unwrap();
    let late = |plugin: &str, run: u64| Answer {
        plugin: name(plugin),
        run,
        is_command: false,
        outcome: handle.answer(&Gesture::Refresh, view(HOME)),
    };
    // An answer of a plugin that is not running.
    let run = plugins.run();
    assert_eq!(plugins.answered(late("other", run)), Outcome::Stale);
    plugins.forget();
    assert_eq!(plugins.names(), []);
    assert_eq!(plugins.run(), run + 1);
    assert_eq!(plugins.answered(late("tasks", run)), Outcome::Stale);
    // Plugins started for the vault before are not taken in.
    let starts = fixture.start(&[("tasks", everything())], Limits::default());
    assert_eq!(plugins.started(run, starts.clone()), []);
    assert_eq!(plugins.names(), []);
    // A plugin of the same name started since gets no answer of the old.
    assert_eq!(plugins.started(plugins.run(), starts), []);
    assert_eq!(plugins.answered(late("tasks", run)), Outcome::Stale);
    assert_eq!(plugins.names(), [name("tasks")]);
}

#[test]
fn a_section_is_titled_by_its_panel_or_its_plugin_and_counts_rows_not_drawn() {
    let row = |number: usize| Row::Text(number.to_string());
    let mut panel = Panel {
        title: "Tasks".to_owned(),
        rows: (0..ROWS_DRAWN).map(row).collect(),
        rows_left_out: 0,
    };
    let tasks = name("tasks");
    assert_eq!(section_title(&tasks, &panel), "Tasks");
    assert_eq!(rows_not_drawn(&panel), 0);
    panel.title = "  ".to_owned();
    panel.rows.push(row(ROWS_DRAWN));
    panel.rows_left_out = 4;
    assert_eq!(section_title(&tasks, &panel), "tasks");
    assert_eq!(rows_not_drawn(&panel), 5);
}

#[test]
fn a_plugins_section_folds_and_opens() {
    let mut plugins = RunningPlugins::default();
    assert!(plugins.is_open(&name("tasks")));
    plugins.toggle_section(name("tasks"));
    assert!(!plugins.is_open(&name("tasks")));
    assert!(plugins.is_open(&name("other")));
    plugins.toggle_section(name("tasks"));
    assert!(plugins.is_open(&name("tasks")));
}
