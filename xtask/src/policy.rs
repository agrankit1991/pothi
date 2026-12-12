// SPDX-License-Identifier: MIT OR Apache-2.0

//! The coverage policy (D14), kept in the root `Cargo.toml` under
//! `[workspace.metadata.coverage]` next to the lint bar it complements.

use std::{error::Error, fmt};
use toml_edit::{DocumentMut, Item, Table, Value};

/// The numbers and file lists the coverage gate applies.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CoveragePolicy {
    /// Whole-workspace line coverage may not fall below this. The gate raises
    /// it as coverage improves (a ratchet).
    pub(crate) total_floor: f64,
    /// Core line coverage may not fall below this. The gate raises it as
    /// coverage improves, up to `core_target`.
    pub(crate) core_floor: f64,
    /// The level core coverage is held at once reached.
    pub(crate) core_target: f64,
    /// The coverage a change's added lines must reach.
    pub(crate) new_code_floor: f64,
    /// Changes adding fewer coverable lines than this skip the new-code rule,
    /// because a percentage of a handful of lines is noise.
    pub(crate) new_code_exempt_below: usize,
    /// The imperative shell: UI and I/O glue, exercised by running the program
    /// rather than by unit tests. A path ending in `/` covers a directory.
    /// Every other file is core.
    pub(crate) shell_paths: Vec<String>,
    /// Code that tests cannot reach yet, so the new-code rule skips it; the
    /// workspace floor still holds it. Each entry is recorded, with the
    /// reason, in `docs/decisions.md`. Paths match as in `shell_paths`.
    pub(crate) untested_paths: Vec<String>,
}

impl CoveragePolicy {
    /// Reads the policy from the text of the root manifest.
    ///
    /// # Errors
    ///
    /// [`PolicyError`] when the manifest is not TOML, or a policy key is
    /// missing or holds the wrong kind of value.
    pub(crate) fn from_manifest(manifest: &str) -> Result<Self, PolicyError> {
        let document: DocumentMut = manifest.parse().map_err(PolicyError::Toml)?;
        let table = document
            .get("workspace")
            .and_then(|workspace| workspace.get("metadata"))
            .and_then(|metadata| metadata.get("coverage"))
            .and_then(Item::as_table)
            .ok_or_else(|| PolicyError::Missing(TABLE.to_owned()))?;
        Ok(Self {
            total_floor: number(table, "total-floor")?,
            core_floor: number(table, "core-floor")?,
            core_target: number(table, "core-target")?,
            new_code_floor: number(table, "new-code-floor")?,
            new_code_exempt_below: count(table, "new-code-exempt-below-lines")?,
            shell_paths: strings(table, "shell-paths")?,
            untested_paths: strings(table, "untested-paths")?,
        })
    }

    /// The ways this policy is looser than `base`, the one it replaces, each
    /// described for the user: a lower floor or target, a higher exemption
    /// threshold, or a path newly counted as shell or untested. Loosening
    /// the bar needs a recorded decision (D14), which the gate checks for.
    pub(crate) fn loosenings(&self, base: &Self) -> Vec<String> {
        let mut found = Vec::new();
        for (key, now, then) in [
            ("total-floor", self.total_floor, base.total_floor),
            ("core-floor", self.core_floor, base.core_floor),
            ("core-target", self.core_target, base.core_target),
            ("new-code-floor", self.new_code_floor, base.new_code_floor),
        ] {
            if now + 1e-9 < then {
                found.push(format!("`{key}` fell from {then} to {now}"));
            }
        }
        if self.new_code_exempt_below > base.new_code_exempt_below {
            found.push(format!(
                "`new-code-exempt-below-lines` rose from {} to {}",
                base.new_code_exempt_below, self.new_code_exempt_below
            ));
        }
        for (key, now, then) in [
            ("shell-paths", &self.shell_paths, &base.shell_paths),
            ("untested-paths", &self.untested_paths, &base.untested_paths),
        ] {
            for path in now.iter().filter(|path| !then.contains(path)) {
                found.push(format!("`{key}` gained {path}"));
            }
        }
        found
    }

    /// Whether the repository-relative `path` belongs to the imperative shell.
    pub(crate) fn is_shell(&self, path: &str) -> bool {
        matches_any(&self.shell_paths, path)
    }

    /// Whether the repository-relative `path` is code that tests cannot
    /// reach yet.
    pub(crate) fn is_untested(&self, path: &str) -> bool {
        matches_any(&self.untested_paths, path)
    }
}

/// Whether `path` matches a pattern: a pattern ending in `/` covers a
/// directory, any other names one file.
fn matches_any(patterns: &[String], path: &str) -> bool {
    patterns.iter().any(|pattern| {
        if pattern.ends_with('/') {
            path.starts_with(pattern.as_str())
        } else {
            path == pattern
        }
    })
}

/// Rewrites the two ratchet floors in the root manifest's text, keeping its
/// formatting and comments.
///
/// # Errors
///
/// [`PolicyError`] when the manifest is not TOML, or a floor is missing or is
/// not a plain value.
pub(crate) fn with_floors(
    manifest: &str,
    total_floor: f64,
    core_floor: f64,
) -> Result<String, PolicyError> {
    let mut document: DocumentMut = manifest.parse().map_err(PolicyError::Toml)?;
    let table = document
        .get_mut("workspace")
        .and_then(|workspace| workspace.get_mut("metadata"))
        .and_then(|metadata| metadata.get_mut("coverage"))
        .and_then(Item::as_table_mut)
        .ok_or_else(|| PolicyError::Missing(TABLE.to_owned()))?;
    set_number(table, "total-floor", total_floor)?;
    set_number(table, "core-floor", core_floor)?;
    Ok(document.to_string())
}

/// Why the policy could not be read or written.
#[derive(Debug)]
pub(crate) enum PolicyError {
    /// The manifest is not valid TOML.
    Toml(toml_edit::TomlError),
    /// A policy key or table is absent.
    Missing(String),
    /// A policy key holds the wrong kind of value.
    WrongType {
        /// The key.
        key: String,
        /// What the key must hold.
        expected: &'static str,
    },
}

impl fmt::Display for PolicyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Toml(_) => write!(formatter, "Cargo.toml is not valid TOML"),
            Self::Missing(key) => write!(formatter, "{TABLE} lacks `{key}`"),
            Self::WrongType { key, expected } => {
                write!(formatter, "`{key}` in {TABLE} must be {expected}")
            }
        }
    }
}

impl Error for PolicyError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Toml(error) => Some(error),
            Self::Missing(_) | Self::WrongType { .. } => None,
        }
    }
}

/// The manifest table the policy lives in, as written in messages.
const TABLE: &str = "[workspace.metadata.coverage]";

/// Reads a percentage; whole numbers such as `80` are accepted too.
fn number(table: &Table, key: &str) -> Result<f64, PolicyError> {
    let item = present(table, key)?;
    item.as_float()
        .or_else(|| {
            item.as_integer()
                .and_then(|whole| i32::try_from(whole).ok())
                .map(f64::from)
        })
        .ok_or_else(|| wrong_type(key, "a number"))
}

/// Reads a non-negative line count.
fn count(table: &Table, key: &str) -> Result<usize, PolicyError> {
    present(table, key)?
        .as_integer()
        .and_then(|whole| usize::try_from(whole).ok())
        .ok_or_else(|| wrong_type(key, "a non-negative whole number"))
}

/// Reads an array of strings.
fn strings(table: &Table, key: &str) -> Result<Vec<String>, PolicyError> {
    present(table, key)?
        .as_array()
        .and_then(|array| {
            array
                .iter()
                .map(|value| value.as_str().map(str::to_owned))
                .collect()
        })
        .ok_or_else(|| wrong_type(key, "an array of strings"))
}

/// Looks up a key that the policy requires.
fn present<'a>(table: &'a Table, key: &str) -> Result<&'a Item, PolicyError> {
    table
        .get(key)
        .ok_or_else(|| PolicyError::Missing(key.to_owned()))
}

/// Replaces a number in place, keeping the comments around it.
fn set_number(table: &mut Table, key: &str, number: f64) -> Result<(), PolicyError> {
    let value = table
        .get_mut(key)
        .ok_or_else(|| PolicyError::Missing(key.to_owned()))?
        .as_value_mut()
        .ok_or_else(|| wrong_type(key, "a number"))?;
    let decor = value.decor().clone();
    *value = Value::from(number);
    *value.decor_mut() = decor;
    Ok(())
}

/// Builds the error for a key holding the wrong kind of value.
fn wrong_type(key: &str, expected: &'static str) -> PolicyError {
    PolicyError::WrongType {
        key: key.to_owned(),
        expected,
    }
}

#[cfg(test)]
mod tests {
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
}
