// SPDX-License-Identifier: MIT OR Apache-2.0

//! The vault's todo list (D97): the tasks not yet done in every note,
//! grouped by note, for the Context panel, and the edit that ticks one.
//! The tasks come from the index, so the list follows the notes as
//! saved. It is the first feature built from what a plugin will be
//! given: the index to read, a section of a panel, a command, and a
//! checked write to a note.

use pothi_index::Index;
use pothi_markdown::outline;
use pothi_vault::VaultPath;

/// How many tasks the list shows; the rest are counted.
pub(crate) const SHOWN_TASKS: usize = 200;

/// One note's tasks in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NoteTasks<'a> {
    /// The note.
    pub(crate) note: &'a VaultPath,
    /// Its tasks not yet done, in its order: each one's line, from 0,
    /// and its text as written.
    pub(crate) tasks: Vec<(usize, &'a str)>,
}

/// The vault's tasks not yet done, as the list shows them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TodoList<'a> {
    /// The first [`SHOWN_TASKS`] of them, note by note in path order.
    pub(crate) notes: Vec<NoteTasks<'a>>,
    /// How many more there are.
    pub(crate) more: usize,
}

/// The list for the tasks `index` holds.
pub(crate) fn todo_list(index: &Index) -> TodoList<'_> {
    let mut notes: Vec<NoteTasks<'_>> = Vec::new();
    let mut tasks = index.open_tasks();
    for task in tasks.by_ref().take(SHOWN_TASKS) {
        match notes.last_mut() {
            Some(last) if last.note == task.note => last.tasks.push((task.line, task.text)),
            _ => notes.push(NoteTasks {
                note: task.note,
                tasks: vec![(task.line, task.text)],
            }),
        }
    }
    TodoList {
        notes,
        more: tasks.count(),
    }
}

/// `text`, a note's, with the task on `line` ticked: its `[ ]` written
/// `[x]`, every other byte as it is. `None` unless that line still holds
/// a task not yet done that reads `task`, so a list drawn before the
/// note changed never ticks another line.
pub(crate) fn ticked(text: &str, line: usize, task: &str) -> Option<String> {
    let line_start = if line == 0 {
        0
    } else {
        text.match_indices('\n').nth(line - 1)?.0 + 1
    };
    let line_end = text[line_start..]
        .find('\n')
        .map_or(text.len(), |at| line_start + at);
    let found = outline(text).tasks.into_iter().find(|found| {
        !found.is_done
            && (line_start..line_end).contains(&found.checkbox.start)
            && found.text == task
    })?;
    let mut ticked = String::with_capacity(text.len());
    ticked.push_str(&text[..found.checkbox.start]);
    ticked.push_str("[x]");
    ticked.push_str(&text[found.checkbox.end..]);
    Some(ticked)
}

#[cfg(test)]
mod tests;
