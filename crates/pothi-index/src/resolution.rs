// SPDX-License-Identifier: MIT OR Apache-2.0

//! How a link's written target turns into file paths to look for: the
//! rules that decide which note `[[Plan]]` or `[label](../Plan.md)` points
//! to, and which image `![[Shot.png]]` shows (D55).

use pothi_vault::VaultPath;

/// The file paths `target` names when read from `folder` (`None` is the
/// vault's top), in the order they are tried: `.` and `..` applied, in the
/// case written, first as written and then with `.md` added when the last
/// part lacks it. So `Shot.png` names an image before a note `Shot.png.md`,
/// and `Plan` names the note `Plan.md`. Empty when the target climbs above
/// the vault or names nothing.
pub(crate) fn file_paths(folder: Option<&VaultPath>, target: &str) -> Vec<String> {
    let mut parts: Vec<&str> =
        folder.map_or_else(Vec::new, |folder| folder.as_str().split('/').collect());
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Vec::new();
                }
            }
            name => parts.push(name),
        }
    }
    as_written_then_note(&parts)
}

/// The ends of file paths that `target` names wherever the file sits, for
/// matching by name, in the order tried: its parts other than `.` and `..`,
/// as written and then with `.md` added when the last part lacks it. Empty
/// when it names nothing.
pub(crate) fn file_suffixes(target: &str) -> Vec<String> {
    let parts: Vec<&str> = target
        .split('/')
        .filter(|part| !matches!(*part, "" | "." | ".."))
        .collect();
    as_written_then_note(&parts)
}

fn as_written_then_note(parts: &[&str]) -> Vec<String> {
    let Some(last) = parts.last() else {
        return Vec::new();
    };
    let path = parts.join("/");
    if last.to_lowercase().ends_with(".md") {
        vec![path]
    } else {
        let note = format!("{path}.md");
        vec![path, note]
    }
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
/// `..` where the two part ways: the form [`file_paths`] reads back to
/// exactly `path` first.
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
