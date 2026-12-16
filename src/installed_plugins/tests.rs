// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use pothi_plugins::Limits;
use std::fs;
use tempfile::TempDir;

/// The plugin the plugin host is tested with.
const FIXTURE: &[u8] =
    include_bytes!("../../crates/pothi-plugins/tests/fixtures/changes-notes.wasm");

/// The same built against WASI, which Pothi does not offer.
const BUILT_FOR_WASI: &[u8] =
    include_bytes!("../../crates/pothi-plugins/tests/fixtures/built-for-wasi.wasm");

fn name(name: &str) -> PluginName {
    PluginName::new(name).unwrap()
}

/// A plugins folder holding the fixture as `tasks.wasm`, another plugin
/// under the name of the todo list that ships inside Pothi, a file that
/// is no plugin and the fixture built for WASI.
fn folder() -> (TempDir, InstalledPlugins) {
    let folder = TempDir::new().unwrap();
    fs::write(folder.path().join("tasks.wasm"), FIXTURE).unwrap();
    fs::write(folder.path().join("todo.wasm"), FIXTURE).unwrap();
    fs::write(folder.path().join("text.wasm"), b"# A note").unwrap();
    fs::write(folder.path().join("wasi.wasm"), BUILT_FOR_WASI).unwrap();
    let installed = InstalledPlugins::new(Some(folder.path().to_path_buf()));
    (folder, installed)
}

#[test]
fn a_plugin_comes_from_inside_pothi_or_from_the_folder() {
    let (_folder, installed) = folder();
    assert_eq!(installed.component(&name("tasks")).unwrap(), FIXTURE);
    let todo = bundled_plugins::component(&name("todo")).unwrap();
    // A file under a bundled plugin's name does not take its place.
    assert_eq!(installed.component(&name("todo")).unwrap(), todo);
    assert_eq!(installed.component(&name("absent")), Err(Unread::Missing));
    // Without a folder the plugins inside Pothi are all there is.
    let bundled_only = InstalledPlugins::new(None);
    assert_eq!(bundled_only.component(&name("todo")).unwrap(), todo);
    assert_eq!(bundled_only.component(&name("tasks")), Err(Unread::Missing));
}

#[test]
fn a_plugin_that_cannot_be_used_says_why() {
    let (_folder, installed) = folder();
    let sandbox = Sandbox::new(Limits::default()).unwrap();
    assert!(installed.load(&sandbox, &name("tasks")).is_ok());
    let unusable = |plugin: &str| {
        let plugin = name(plugin);
        let unusable = installed.load(&sandbox, &plugin).err().expect("unusable");
        let reason = unusable.reason(&plugin);
        (unusable, reason.replace(['\u{2068}', '\u{2069}'], ""))
    };
    assert_eq!(
        unusable("absent"),
        (
            Unusable::Unread(Unread::Missing),
            "the plugins folder holds no file absent.wasm.".to_owned()
        )
    );
    assert_eq!(
        unusable("text"),
        (
            Unusable::NotAPlugin,
            "its file is not a Pothi plugin.".to_owned()
        )
    );
    let (asks, reason) = unusable("wasi");
    assert!(matches!(asks, Unusable::AsksForUnknown(asked) if asked.starts_with("wasi:")));
    assert!(
        reason.starts_with("it asks for something Pothi does not offer (wasi:"),
        "{reason}"
    );
    let unread = Unusable::Unread(Unread::TooLarge).reason(&name("huge"));
    assert_eq!(unread, "its file could not be read.");
}

#[test]
fn every_plugin_is_named_once_with_those_inside_pothi_first() {
    let (_folder, installed) = folder();
    let named = installed.names();
    let named: Vec<&str> = named.iter().map(PluginName::as_str).collect();
    assert_eq!(named, ["todo", "tasks", "text", "wasi"]);
    assert_eq!(InstalledPlugins::new(None).names(), [name("todo")]);
    assert_eq!(InstalledPlugins::new(None).folder(), None);
    assert!(installed.folder().is_some());
}
