// SPDX-License-Identifier: MIT OR Apache-2.0

//! The sandbox against real plugins: the components `just plugin-fixtures`
//! builds from `fixture-plugin`. They prove what the unit tests cannot:
//! that a plugin's permissions are read from its imports, that it reaches
//! the vault only through what was granted, and that one that misbehaves is
//! stopped.

use std::collections::BTreeSet;
use std::sync::{Arc, LazyLock, Mutex};

use pothi_plugins::{
    Failure, Heading, Item, Limits, LineEdit, LoadError, Notes, Panel, Permission, Plugin,
    ROWS_SHOWN, Row, RunningPlugin, Sandbox, StartError, TEXT_BYTES, Task,
};
use pothi_vault::VaultPath;

/// The fixture built with its `edits` feature: it reads and changes notes.
const CHANGES_NOTES: &[u8] = include_bytes!("fixtures/changes-notes.wasm");

/// The fixture built without it: it only reads.
const READS_NOTES: &[u8] = include_bytes!("fixtures/reads-notes.wasm");

/// The fixture built for `wasm32-wasip2`, as a plugin's author might by
/// mistake: it imports WASI.
const BUILT_FOR_WASI: &[u8] = include_bytes!("fixtures/built-for-wasi.wasm");

/// Small limits, so a plugin that runs away is stopped at once.
static SANDBOX: LazyLock<Sandbox> = LazyLock::new(|| {
    let limits = Limits {
        fuel_per_call: 20_000_000,
        memory_bytes: 8 << 20,
    };
    Sandbox::new(limits).expect("a sandbox")
});

/// The plugins, compiled once for every test.
static CHANGES: LazyLock<Plugin> = LazyLock::new(|| SANDBOX.load(CHANGES_NOTES).expect("a plugin"));
static READS: LazyLock<Plugin> = LazyLock::new(|| SANDBOX.load(READS_NOTES).expect("a plugin"));

fn note(path: &str) -> VaultPath {
    VaultPath::new(path).expect("a path")
}

/// The rows of `panel` that the user presses.
fn items(panel: &Panel) -> Vec<&Item> {
    let rows = panel.rows.iter();
    rows.filter_map(|row| match row {
        Row::Item(item) => Some(item),
        Row::Heading(_) | Row::Text(_) => None,
    })
    .collect()
}

/// A vault of two notes that records the edits it took.
#[derive(Default, Clone)]
struct TwoNotes {
    edits: Arc<Mutex<Vec<LineEdit>>>,
}

impl TwoNotes {
    const HOME: &'static str = "- [ ] Buy milk\n";

    fn edits(&self) -> Vec<LineEdit> {
        self.edits.lock().expect("no test panicked").clone()
    }
}

impl Notes for TwoNotes {
    fn open_tasks(&mut self) -> Vec<Task> {
        vec![
            Task {
                note: note("home.md"),
                line: 0,
                text: "Buy milk".to_owned(),
            },
            Task {
                note: note("work/plan.md"),
                line: 2,
                text: "Write the host".to_owned(),
            },
        ]
    }

    fn note_text(&mut self, note: &VaultPath) -> Result<String, String> {
        if note.as_str() == "home.md" {
            Ok(Self::HOME.to_owned())
        } else {
            Err("no such note".to_owned())
        }
    }

    fn replace_on_line(&mut self, edit: LineEdit) -> Result<(), String> {
        if edit.note().as_str() != "home.md" || edit.applied_to(Self::HOME).is_none() {
            return Err("the line holds other text".to_owned());
        }
        self.edits.lock().expect("no test panicked").push(edit);
        Ok(())
    }
}

fn everything() -> BTreeSet<Permission> {
    Permission::ALL.into_iter().collect()
}

/// The plugin that changes notes, running over a vault whose edits the
/// test reads.
fn running() -> (RunningPlugin, TwoNotes) {
    let vault = TwoNotes::default();
    let plugin = CHANGES.start(&everything(), Box::new(vault.clone()));
    (plugin.expect("a running plugin"), vault)
}

fn title(plugin: &mut RunningPlugin) -> String {
    plugin.panel().expect("an answer").expect("a panel").title
}

#[test]
fn a_plugin_asks_for_what_it_imports() {
    assert_eq!(*CHANGES.asks_for(), everything());
    assert_eq!(*READS.asks_for(), BTreeSet::from([Permission::ReadNotes]));
}

#[test]
fn a_plugin_built_for_wasi_is_refused_by_what_it_asks_for() {
    let Err(LoadError::AsksForUnknown(asked)) = SANDBOX.load(BUILT_FOR_WASI).map(|_| ()) else {
        panic!("loaded, or refused for another reason");
    };
    assert!(asked.starts_with("wasi:"), "{asked}");
}

#[test]
fn bytes_that_are_no_plugin_are_refused() {
    let no_wasm: &[u8] = b"# A note, not a plugin";
    let empty_module: &[u8] = b"\0asm\x01\0\0\0";
    let empty_component: &[u8] = b"\0asm\x0d\0\x01\0";
    for bytes in [no_wasm, empty_module, empty_component, &[]] {
        let refused = SANDBOX.load(bytes).map(|_| ());
        assert!(
            matches!(refused, Err(LoadError::NotAPlugin(_))),
            "{refused:?}"
        );
    }
}

#[test]
fn a_plugin_does_not_start_without_what_it_asks_for() {
    let start = |granted: &[Permission]| {
        let granted = granted.iter().copied().collect();
        CHANGES
            .start(&granted, Box::new(TwoNotes::default()))
            .map(|_| ())
    };
    assert_eq!(start(&[]), Err(StartError::NotGranted(everything())));
    assert_eq!(
        start(&[Permission::ReadNotes]),
        Err(StartError::NotGranted(BTreeSet::from([
            Permission::ChangeNotes
        ])))
    );
    assert_eq!(start(&Permission::ALL), Ok(()));
}

#[test]
fn a_plugin_that_cannot_be_set_up_within_its_limits_does_not_start() {
    let cramped = Limits {
        memory_bytes: 1,
        ..Limits::default()
    };
    let plugin = Sandbox::new(cramped)
        .expect("a sandbox")
        .load(READS_NOTES)
        .expect("a plugin");
    let started = plugin.start(&everything(), Box::new(TwoNotes::default()));
    assert!(matches!(
        started.map(|_| ()),
        Err(StartError::Failed(reason)) if !reason.is_empty()
    ));
}

#[test]
fn the_default_limits_leave_a_plugin_room_to_work() {
    let limits = Limits::default();
    assert!(limits.fuel_per_call >= 100_000_000);
    assert!(limits.memory_bytes >= 16 << 20);
}

#[test]
fn commands_are_listed_without_the_one_that_has_no_id() {
    let (mut plugin, _) = running();
    let commands = plugin.commands().expect("an answer");
    let listed: Vec<(&str, &str)> = commands
        .iter()
        .map(|command| (command.id.as_str(), command.name.as_str()))
        .collect();
    assert_eq!(
        listed,
        [
            ("count", "Fixture: count a run"),
            ("hide", "Fixture: hide the panel")
        ]
    );
}

#[test]
fn the_panel_lists_the_vaults_open_tasks() {
    let (mut plugin, _) = running();
    let panel = plugin.panel().expect("an answer").expect("a panel");
    assert_eq!(panel.title, " (0)");
    assert_eq!(panel.rows_left_out, 0);
    let rows: Vec<(&str, Option<&str>, Option<bool>)> = items(&panel)
        .into_iter()
        .map(|row| (row.text.as_str(), row.caption.as_deref(), row.checked))
        .collect();
    assert_eq!(
        rows,
        [
            ("Buy milk", Some("home.md"), Some(false)),
            ("Write the host", Some("work/plan.md"), Some(false))
        ]
    );
}

#[test]
fn a_pressed_row_answers_with_its_tasks_place() {
    let (mut plugin, _) = running();
    let panel = plugin.panel().expect("an answer").expect("a panel");
    let place = plugin.pressed(&items(&panel)[1].id).expect("an answer");
    let place = place.expect("a place");
    assert_eq!((place.note.as_str(), place.line), ("work/plan.md", 2));
    assert_eq!(plugin.pressed("no such row"), Ok(None));
    assert_eq!(plugin.pressed("../outside.md\n0\ntext"), Ok(None));
}

#[test]
fn a_ticked_row_asks_the_vault_for_one_lines_edit() {
    let (mut plugin, vault) = running();
    let panel = plugin.panel().expect("an answer").expect("a panel");
    assert_eq!(plugin.toggled(&items(&panel)[0].id), Ok(()));
    let edits = vault.edits();
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0].note().as_str(), "home.md");
    assert_eq!(
        edits[0].applied_to(TwoNotes::HOME).as_deref(),
        Some("- [x] Buy milk\n")
    );
    assert_eq!(title(&mut plugin), "ticked (0)");
}

#[test]
fn an_edit_the_vault_refuses_is_told_to_the_plugin() {
    let (mut plugin, vault) = running();
    assert_eq!(plugin.toggled("work/plan.md\n2\nWrite the host"), Ok(()));
    assert_eq!(vault.edits(), []);
    assert_eq!(title(&mut plugin), "error: the line holds other text (0)");
}

#[test]
fn an_edit_that_is_not_one_notes_one_line_never_reaches_the_vault() {
    let (mut plugin, vault) = running();
    for row in [
        "home.md\n0\nBuy milk\n- [ ] and more",
        "../home.md\n0\nBuy milk",
        "shot.png\n0\nBuy milk",
    ] {
        assert_eq!(plugin.toggled(row), Ok(()));
        assert!(title(&mut plugin).starts_with("error: "));
    }
    assert_eq!(vault.edits(), []);
}

#[test]
fn a_plugin_that_only_reads_ticks_nothing() {
    let vault = TwoNotes::default();
    let granted = BTreeSet::from([Permission::ReadNotes]);
    let started = READS.start(&granted, Box::new(vault.clone()));
    let mut plugin = started.expect("a running plugin");
    let panel = plugin.panel().expect("an answer").expect("a panel");
    assert_eq!(panel.rows.len(), 2);
    assert_eq!(plugin.toggled(&items(&panel)[0].id), Ok(()));
    assert_eq!(vault.edits(), []);
}

#[test]
fn a_note_is_read_only_by_a_path_inside_the_vault() {
    let (mut plugin, _) = running();
    assert_eq!(plugin.run("read home.md"), Ok(None));
    assert_eq!(title(&mut plugin), "- [ ] Buy milk  (1)");
    for (command, told) in [
        ("read away.md", "error: no such note (2)"),
        ("read ../home.md", "error: not a note of the vault (3)"),
        ("read shot.png", "error: not a note of the vault (4)"),
    ] {
        assert_eq!(plugin.run(command), Ok(None));
        assert_eq!(title(&mut plugin), told);
    }
}

#[test]
fn a_command_answers_with_a_place_only_inside_the_vault() {
    let (mut plugin, _) = running();
    let place = plugin.run("go work/plan.md").expect("an answer");
    let place = place.expect("a place");
    assert_eq!((place.note.as_str(), place.line), ("work/plan.md", 3));
    assert_eq!(plugin.run("go ../plan.md"), Ok(None));
}

#[test]
fn what_a_plugin_keeps_lasts_between_calls_and_is_its_own() {
    let (mut plugin, _) = running();
    assert_eq!(plugin.run("count"), Ok(None));
    assert_eq!(plugin.run("count"), Ok(None));
    assert_eq!(title(&mut plugin), " (2)");
    let (mut another, _) = running();
    assert_eq!(title(&mut another), " (0)");
}

#[test]
fn a_plugin_may_have_no_panel() {
    let (mut plugin, _) = running();
    assert_eq!(plugin.run("hide"), Ok(None));
    assert_eq!(plugin.panel(), Ok(None));
}

#[test]
fn a_flood_of_rows_is_cut_to_what_pothi_takes() {
    let (mut plugin, _) = running();
    assert_eq!(plugin.run("flood"), Ok(None));
    let panel = plugin.panel().expect("an answer").expect("a panel");
    assert_eq!(panel.rows.len(), ROWS_SHOWN);
    // Two tasks, six odd rows and 2000 plain ones were given.
    assert_eq!(panel.rows_left_out, 2008 - ROWS_SHOWN);
    let long = items(&panel)[2];
    assert_eq!(long.id, "long");
    assert_eq!(long.text, "\u{e9}".repeat(TEXT_BYTES / 2));
    assert_eq!(long.caption.as_deref(), Some("one two three"));
    assert_eq!(
        panel.rows[3..6],
        [
            Row::Heading(Heading {
                text: "a heading".to_owned(),
                caption: Some("over rows".to_owned()),
            }),
            Row::Heading(Heading {
                text: "a bare heading".to_owned(),
                caption: None,
            }),
            Row::Text("a line of text".to_owned()),
        ]
    );
    assert_eq!(items(&panel)[3].text, "row 0");
}

#[test]
fn a_plugin_caught_in_a_loop_is_stopped() {
    let (mut plugin, _) = running();
    assert_eq!(plugin.run("spin"), Err(Failure::RanTooLong));
}

#[test]
fn a_plugin_that_takes_too_much_memory_is_stopped() {
    let (mut plugin, _) = running();
    let stopped = plugin.run("grow");
    assert!(matches!(stopped, Err(Failure::Stopped(_))), "{stopped:?}");
}

#[test]
fn a_plugin_that_panics_is_stopped_and_stays_stopped() {
    let (mut plugin, _) = running();
    let stopped = plugin.run("trap");
    assert!(matches!(stopped, Err(Failure::Stopped(_))), "{stopped:?}");
    let afterwards = plugin.commands();
    assert!(
        matches!(afterwards, Err(Failure::Stopped(_))),
        "{afterwards:?}"
    );
}
