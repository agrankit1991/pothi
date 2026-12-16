// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `plugin_name.rs`.

use super::*;

#[test]
fn a_name_holds_lowercase_letters_digits_and_hyphens() {
    let longest = "a".repeat(PluginName::MAX_BYTES);
    for name in ["tasks", "my-plugin2", "7days", longest.as_str()] {
        assert!(PluginName::new(name).is_some(), "{name}");
    }
    let too_long = "a".repeat(PluginName::MAX_BYTES + 1);
    for name in [
        "",
        "-tasks",
        "Tasks",
        "a/b",
        "../tasks",
        "a.b",
        "a b",
        "t\u{e2}che",
        too_long.as_str(),
    ] {
        assert_eq!(PluginName::new(name), None, "{name}");
    }
}

#[test]
fn a_name_gives_its_file_and_prints_as_written() {
    let name = PluginName::new("my-tasks").unwrap();
    assert_eq!(name.as_str(), "my-tasks");
    assert_eq!(name.to_string(), "my-tasks");
    assert_eq!(name.file_name(), "my-tasks.wasm");
}
