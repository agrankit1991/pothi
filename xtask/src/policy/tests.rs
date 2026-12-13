// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `policy.rs`. As its child module they reach its
//! private items.

use super::*;

const MANIFEST: &str = r#"[package]
name = "demo"

# The coverage policy.
[workspace.metadata.coverage]
# Whole workspace.
total-floor = 40.5 # ratchet
core-floor = 90
core-target = 98.0
new-code-floor = 80.0
new-code-exempt-below-lines = 20
shell-paths = ["src/", "crates/x/src/widget.rs"]
untested-paths = ["tools/main.rs"]
"#;

fn policy() -> CoveragePolicy {
    CoveragePolicy::from_manifest(MANIFEST).unwrap()
}

#[test]
fn reads_every_key_and_accepts_whole_numbers() {
    assert_eq!(
        policy(),
        CoveragePolicy {
            total_floor: 40.5,
            core_floor: 90.0,
            core_target: 98.0,
            new_code_floor: 80.0,
            new_code_exempt_below: 20,
            shell_paths: vec!["src/".into(), "crates/x/src/widget.rs".into()],
            untested_paths: vec!["tools/main.rs".into()],
        }
    );
}

#[test]
fn shell_paths_match_directories_by_prefix_and_files_exactly() {
    let policy = policy();
    assert!(policy.is_shell("src/main.rs"));
    assert!(policy.is_shell("crates/x/src/widget.rs"));
    assert!(!policy.is_shell("crates/x/src/widget.rs.bak"));
    assert!(!policy.is_shell("crates/x/src/document.rs"));
}

#[test]
fn untested_paths_match_like_shell_paths() {
    let policy = policy();
    assert!(policy.is_untested("tools/main.rs"));
    assert!(!policy.is_untested("src/main.rs"));
}

#[test]
fn rewriting_floors_keeps_comments_and_layout() {
    let rewritten = with_floors(MANIFEST, 41.2, 98.0).unwrap();
    assert_eq!(
        rewritten,
        MANIFEST
            .replace(
                "total-floor = 40.5 # ratchet",
                "total-floor = 41.2 # ratchet"
            )
            .replace("core-floor = 90", "core-floor = 98.0")
    );
    let reread = CoveragePolicy::from_manifest(&rewritten).unwrap();
    assert!((reread.total_floor - 41.2).abs() < f64::EPSILON);
}

#[test]
fn errors_name_the_problem() {
    let missing_table = CoveragePolicy::from_manifest("[package]\n").unwrap_err();
    assert_eq!(
        missing_table.to_string(),
        "[workspace.metadata.coverage] lacks `[workspace.metadata.coverage]`"
    );
    assert!(missing_table.source().is_none());

    let missing_key = MANIFEST.replace("core-target = 98.0\n", "");
    assert_eq!(
        CoveragePolicy::from_manifest(&missing_key)
            .unwrap_err()
            .to_string(),
        "[workspace.metadata.coverage] lacks `core-target`"
    );

    for (from, to, message) in [
        (
            "core-target = 98.0",
            "core-target = \"high\"",
            "`core-target` in [workspace.metadata.coverage] must be a number",
        ),
        (
            "new-code-exempt-below-lines = 20",
            "new-code-exempt-below-lines = -1",
            "`new-code-exempt-below-lines` in [workspace.metadata.coverage] must be a non-negative whole number",
        ),
        (
            "shell-paths = [\"src/\", \"crates/x/src/widget.rs\"]",
            "shell-paths = [1]",
            "`shell-paths` in [workspace.metadata.coverage] must be an array of strings",
        ),
    ] {
        let error = CoveragePolicy::from_manifest(&MANIFEST.replace(from, to)).unwrap_err();
        assert_eq!(error.to_string(), message);
    }

    let not_toml = CoveragePolicy::from_manifest("[package").unwrap_err();
    assert_eq!(not_toml.to_string(), "Cargo.toml is not valid TOML");
    assert!(not_toml.source().is_some());
}

#[test]
fn rewriting_floors_reports_what_blocks_it() {
    assert_eq!(
        with_floors("[package", 1.0, 1.0).unwrap_err().to_string(),
        "Cargo.toml is not valid TOML"
    );
    assert_eq!(
        with_floors("[package]\n", 1.0, 1.0)
            .unwrap_err()
            .to_string(),
        "[workspace.metadata.coverage] lacks `[workspace.metadata.coverage]`"
    );
    let no_floor = MANIFEST.replace("core-floor = 90\n", "");
    assert_eq!(
        with_floors(&no_floor, 1.0, 1.0).unwrap_err().to_string(),
        "[workspace.metadata.coverage] lacks `core-floor`"
    );
    let table_floor = MANIFEST.replace(
        "core-floor = 90\n",
        "[workspace.metadata.coverage.core-floor]\n",
    );
    assert_eq!(
        with_floors(&table_floor, 1.0, 1.0).unwrap_err().to_string(),
        "`core-floor` in [workspace.metadata.coverage] must be a number"
    );
}

#[test]
fn every_way_of_loosening_the_policy_is_named() {
    let base = CoveragePolicy::from_manifest(MANIFEST).unwrap();
    assert_eq!(base.loosenings(&base), Vec::<String>::new());
    let mut looser = base.clone();
    looser.total_floor -= 1.0;
    looser.core_floor -= 1.0;
    looser.core_target -= 1.0;
    looser.new_code_floor -= 1.0;
    looser.new_code_exempt_below += 1;
    looser.shell_paths.push("src/new.rs".into());
    looser.untested_paths.push("src/other.rs".into());
    assert_eq!(
        looser.loosenings(&base).len(),
        7,
        "{:?}",
        looser.loosenings(&base)
    );
    // Tightening is never a loosening.
    assert_eq!(base.loosenings(&looser), Vec::<String>::new());
}
