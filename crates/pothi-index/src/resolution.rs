// SPDX-License-Identifier: MIT OR Apache-2.0

//! How a link's written target turns into note paths to look for: the rules
//! that decide which note `[[Plan]]` or `[label](../Plan.md)` points to.

use pothi_vault::VaultPath;

/// The note path `target` names when read from `folder` (`None` is the
/// vault's top): `.` and `..` applied, `.md` added when the last part lacks
/// it, in the case written. `None` when it climbs above the vault or names
/// nothing.
pub(crate) fn note_path(folder: Option<&VaultPath>, target: &str) -> Option<String> {
    let mut parts: Vec<&str> =
        folder.map_or_else(Vec::new, |folder| folder.as_str().split('/').collect());
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    with_md(&parts)
}

/// The end of a note path that `target` names wherever the note sits, for
/// matching by name: its parts other than `.` and `..`, with `.md` added
/// when the last part lacks it. `None` when it names nothing.
pub(crate) fn note_suffix(target: &str) -> Option<String> {
    let parts: Vec<&str> = target
        .split('/')
        .filter(|part| !matches!(*part, "" | "." | ".."))
        .collect();
    with_md(&parts)
}

fn with_md(parts: &[&str]) -> Option<String> {
    let last = parts.last()?;
    let mut path = parts.join("/");
    if !last.to_lowercase().ends_with(".md") {
        path.push_str(".md");
    }
    Some(path)
}

/// The final part of a note path, which notes are grouped by for lookup.
pub(crate) fn last_part(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Whether `path` is `suffix` or ends with `/suffix`, so `[[projects/Old]]`
/// matches `work/projects/Old.md` but not `work/myprojects/Old.md`.
pub(crate) fn ends_with_parts(path: &str, suffix: &str) -> bool {
    path.strip_suffix(suffix)
        .is_some_and(|rest| rest.is_empty() || rest.ends_with('/'))
}

/// `path` without a final `.md` in any letter case: how a link writes a
/// note's path.
pub(crate) fn without_md(path: &str) -> &str {
    let cut = path.len().saturating_sub(3);
    match path.get(cut..) {
        Some(extension) if extension.eq_ignore_ascii_case(".md") => &path[..cut],
        _ => path,
    }
}

/// `path` written from `folder` (`None` is the vault's top), climbing with
/// `..` where the two part ways: the form [`note_path`] reads back to
/// exactly `path`.
pub(crate) fn relative_path(folder: Option<&VaultPath>, path: &str) -> String {
    let from: Vec<&str> =
        folder.map_or_else(Vec::new, |folder| folder.as_str().split('/').collect());
    let to: Vec<&str> = path.split('/').collect();
    let shared = from
        .iter()
        .zip(&to)
        .take_while(|(one, other)| one == other)
        .count()
        .min(to.len().saturating_sub(1));
    let mut parts = vec![".."; from.len() - shared];
    parts.extend(&to[shared..]);
    parts.join("/")
}

#[cfg(test)]
mod tests;
