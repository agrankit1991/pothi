// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `plugin_settings.rs`.

use super::*;
use crate::config_file::Config;

/// The `[plugins]` section of a config file holding `text`.
fn settings(text: &str) -> PluginSettings {
    toml::from_str::<Config>(text).unwrap().plugins
}

fn name(name: &str) -> PluginName {
    PluginName::new(name).unwrap()
}

#[test]
fn a_file_without_the_section_turns_no_plugin_on() {
    assert_eq!(settings("").granted(), (Granted::new(), Vec::new()));
}

#[test]
fn a_plugins_section_turns_it_on_with_what_it_allows() {
    let settings = settings(
        r#"
        [plugins.tasks]
        allow = ["read-notes", "change-notes", "read-notes"]

        [plugins.calendar]
        allow = ["read-notes"]

        [plugins.clock]
        "#,
    );
    let (granted, problems) = settings.granted();
    assert_eq!(problems, Vec::<String>::new());
    let all = BTreeSet::from(Permission::ALL);
    assert_eq!(granted.get(&name("tasks")), Some(&all));
    assert_eq!(
        granted.get(&name("calendar")),
        Some(&BTreeSet::from([Permission::ReadNotes]))
    );
    // A section alone turns the plugin on, allowed nothing.
    assert_eq!(granted.get(&name("clock")), Some(&BTreeSet::new()));
}

#[test]
fn what_cannot_be_used_is_told_and_grants_nothing() {
    let settings = settings(
        r#"
        [plugins."../Tasks"]
        allow = ["read-notes"]

        [plugins.tasks]
        allow = ["read-notes", "delete-notes"]
        "#,
    );
    let (granted, problems) = settings.granted();
    assert_eq!(
        granted,
        Granted::from([(name("tasks"), BTreeSet::from([Permission::ReadNotes]))])
    );
    assert_eq!(
        problems,
        [
            "plugins.\"../Tasks\": a plugin's name holds lowercase letters, digits and hyphens",
            "plugins.tasks.allow holds \"delete-notes\": use \"read-notes\" or \"change-notes\"",
        ]
    );
}

#[test]
fn every_permission_has_its_word() {
    assert_eq!(spelled(Permission::ReadNotes), "read-notes");
    assert_eq!(spelled(Permission::ChangeNotes), "change-notes");
    for permission in Permission::ALL {
        let settings = settings(&format!(
            "[plugins.one]\nallow = [\"{}\"]",
            spelled(permission)
        ));
        let expected = Granted::from([(name("one"), BTreeSet::from([permission]))]);
        assert_eq!(settings.granted(), (expected, Vec::new()));
    }
}
