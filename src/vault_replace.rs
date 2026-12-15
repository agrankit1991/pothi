// SPDX-License-Identifier: MIT OR Apache-2.0

//! Replacing text across the vault (D86): what the search's dialog holds
//! for it (the text to put in, the question asked before anything
//! changes, the report) and the replacement itself, carried out in the
//! background. A note on disk changes only through
//! [`Vault::rewrite_once_kept`], which refuses a note that changed since
//! it was read and writes nothing until the text it replaces is kept as
//! a version, so every replaced note can be taken back. The open note is
//! changed in the editor, as one step to undo.

use crate::background_run::{Run, RunTicket, Runs};
use crate::text_query::TextQuery;
use crate::vault_search::{Scope, VaultTally};
use pothi_editor::{Action, Document};
use pothi_index::Index;
use pothi_vault::{Tree, Vault, VaultPath};

/// What a replacement did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Replaced {
    /// How many places took the new text.
    pub(crate) places: usize,
    /// How many notes those places are in.
    pub(crate) notes: usize,
    /// How many notes hold the text and stay as they were: changed by
    /// another program since they were read, not to be written, or with
    /// no room for a version of their text.
    pub(crate) missed: usize,
    /// How many notes could not be read.
    pub(crate) unread: usize,
    /// Whether it was stopped before it reached every note.
    pub(crate) is_stopped: bool,
}

/// One replacement across the vault, for the app to carry out in the
/// background and hand back to [`VaultReplace::finished`] with its
/// ticket.
#[derive(Debug, Clone)]
pub(crate) struct Replacing {
    /// Names the replacement, and carries the flag that stops it.
    pub(crate) run: Run,
    query: TextQuery,
    scope: Scope,
    template: String,
    /// The note in the editor, which is left alone on disk, with the
    /// text it held before the replacement when that changed it there.
    open: Option<(VaultPath, Option<String>)>,
}

impl Replacing {
    /// Replaces what the query finds in every note of `tree`, the listing
    /// of `vault`, that the scope reads, one note after another, and
    /// tells what it did. A note's tags are those `index` holds.
    ///
    /// Each note is read, and written only when it holds the text, with
    /// [`Vault::rewrite_once_kept`]: a note that changed since it was
    /// read, or whose text can't be kept as a version, stays as it is
    /// and counts as missed. The open note is left alone on disk, since
    /// its replacement is made in the editor ([`VaultReplace::begin`]);
    /// the text it held before is kept as a version here. Asked to stop,
    /// it leaves the notes not yet reached untouched. It reads and
    /// writes the whole vault, so run it off the UI thread.
    pub(crate) fn carried_out(&self, vault: &Vault, tree: &Tree, index: &Index) -> Replaced {
        let open = self.open.as_ref().map(|(note, _)| note);
        if let Some((note, Some(before))) = &self.open
            && let Err(error) = vault.keep_version(note, before)
        {
            let error = vault.log_text(&error);
            tracing::warn!(target: "pothi::vault_replace", %error, "the open note's text was not kept as a version");
        }
        let mut replaced = Replaced::default();
        for note in self
            .scope
            .notes(tree, index, None)
            .into_iter()
            .filter(|note| Some(*note) != open)
        {
            if self.run.is_stopping() {
                replaced.is_stopped = true;
                break;
            }
            let Ok(read) = vault.read(note) else {
                replaced.unread += 1;
                continue;
            };
            let Some((text, places)) = replaced_text(&self.query, &read.text, &self.template)
            else {
                continue;
            };
            match vault.rewrite_once_kept(note, &text, read.fingerprint) {
                Ok(_) => {
                    replaced.places += places;
                    replaced.notes += 1;
                }
                Err(error) => {
                    let error = vault.log_text(&error);
                    tracing::warn!(target: "pothi::vault_replace", %error, "a note was not replaced");
                    replaced.missed += 1;
                }
            }
        }
        replaced
    }
}

/// `text`, a note's, with `template` in every place `query` finds, and
/// how many places those are; `None` when it holds none. Lines are told
/// apart as the editor tells them ([`pothi_editor::note_lines`]), so the
/// places are the ones a search of the note shows, and every line break
/// stays as written.
pub(crate) fn replaced_text(
    query: &TextQuery,
    text: &str,
    template: &str,
) -> Option<(String, usize)> {
    let mut replaced = String::with_capacity(text.len());
    let mut places = 0;
    for whole in text.split_inclusive('\n') {
        let line = whole
            .strip_suffix('\n')
            .map_or(whole, |line| line.strip_suffix('\r').unwrap_or(line));
        let mut copied = 0;
        for place in query.found_in(line) {
            replaced.push_str(&line[copied..place.start]);
            replaced.push_str(&query.replacement_at(line, &place, template));
            copied = place.end;
            places += 1;
        }
        replaced.push_str(&whole[copied..]);
    }
    (places > 0).then_some((replaced, places))
}

/// How a replacement stands in the search's dialog.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum ReplaceStage {
    /// Nothing is asked or under way.
    #[default]
    Idle,
    /// The user is asked whether to replace what the search found: this
    /// many lines in this many notes, and more when the search was cut.
    Asking {
        /// The lines the search found.
        lines: usize,
        /// The notes they are in.
        notes: usize,
        /// Whether the search stopped at its limit, so that more is
        /// replaced than it lists.
        is_cut: bool,
    },
    /// The notes are being rewritten.
    Replacing,
    /// The replacement ended, with what it did.
    Done(Replaced),
}

/// The replacing part of the vault search's dialog: whether it shows,
/// the text to put in, and the stage of a replacement, from the question
/// to the report.
#[derive(Debug, Default)]
pub(crate) struct VaultReplace {
    is_shown: bool,
    template: String,
    stage: ReplaceStage,
    runs: Runs,
    /// The replacement under way, with what it did in the editor.
    under_way: Option<(Run, Replaced)>,
}

impl VaultReplace {
    /// Whether the dialog shows the field and button that replace.
    pub(crate) fn is_shown(&self) -> bool {
        self.is_shown
    }

    /// Shows the field and button that replace, or puts them away; a
    /// question asked and a report shown go with them.
    pub(crate) fn set_shown(&mut self, is_shown: bool) {
        self.is_shown = is_shown;
        self.settle();
    }

    /// Shows the field and button when they are away, and puts them away
    /// when they show.
    pub(crate) fn toggle(&mut self) {
        self.set_shown(!self.is_shown);
    }

    /// The text that goes in every place found
    /// ([`TextQuery::replacement_at`] says how a pattern's groups are
    /// named in it).
    pub(crate) fn template(&self) -> &str {
        &self.template
    }

    /// Takes the text to put in as typed; a question asked about another
    /// text is taken back.
    pub(crate) fn set_template(&mut self, template: String) {
        self.template = template;
        self.settle();
    }

    /// How the replacement stands.
    pub(crate) fn stage(&self) -> ReplaceStage {
        self.stage
    }

    /// Takes back a question and puts away a report, when what the
    /// search looks for or the text to put in changed, or the dialog
    /// closed: both were about the search as it was. A replacement under
    /// way goes on.
    pub(crate) fn settle(&mut self) {
        if self.stage != ReplaceStage::Replacing {
            self.stage = ReplaceStage::Idle;
        }
    }

    /// The question to ask about what the search found, which `settled`
    /// tells ([`VaultSearch::settled_tally`](crate::vault_search::VaultSearch::settled_tally));
    /// `None` while the search is reading or found nothing, while the
    /// replacing part is away, and while a question is asked or a
    /// replacement under way.
    fn question(&self, settled: Option<VaultTally>) -> Option<ReplaceStage> {
        match (self.is_shown, self.stage, settled) {
            (
                true,
                ReplaceStage::Idle | ReplaceStage::Done(_),
                Some(VaultTally::Lines {
                    lines,
                    notes,
                    is_cut,
                }),
            ) => Some(ReplaceStage::Asking {
                lines,
                notes,
                is_cut,
            }),
            _ => None,
        }
    }

    /// Whether [`ask`](Self::ask) would ask: what the dialog's button
    /// goes by.
    pub(crate) fn can_ask(&self, settled: Option<VaultTally>) -> bool {
        self.question(settled).is_some()
    }

    /// Asks the user whether to replace what the search found, when
    /// there is a question to ask about it.
    pub(crate) fn ask(&mut self, settled: Option<VaultTally>) {
        if let Some(question) = self.question(settled) {
            self.stage = question;
        }
    }

    /// Brings a question asked up to date with what the search found on
    /// reading the vault again; with nothing found any more, the question
    /// is taken back.
    pub(crate) fn found_again(&mut self, settled: Option<VaultTally>) {
        if matches!(self.stage, ReplaceStage::Asking { .. }) {
            self.stage = ReplaceStage::Idle;
            self.ask(settled);
        }
    }

    /// Takes back the question; tells whether one was asked.
    pub(crate) fn cancel(&mut self) -> bool {
        let was_asking = matches!(self.stage, ReplaceStage::Asking { .. });
        if was_asking {
            self.stage = ReplaceStage::Idle;
        }
        was_asking
    }

    /// Starts the replacement the user agreed to: gives the work to carry
    /// out in the background, and the edit that replaces in the open
    /// note, for [`Document::perform`], when the search reads that note
    /// and it holds the text. `looked_for` is what the search looks for
    /// and where ([`VaultSearch::looked_for`](crate::vault_search::VaultSearch::looked_for));
    /// `open` is the note in the editor. `None`, and nothing starts,
    /// unless the question was asked and the search looks for something.
    pub(crate) fn begin(
        &mut self,
        looked_for: Option<(TextQuery, Scope)>,
        open: Option<(&VaultPath, &Document)>,
    ) -> Option<(Replacing, Option<Action>)> {
        if !self.cancel() {
            return None;
        }
        let (query, scope) = looked_for?;
        let in_editor = open.and_then(|(note, document)| {
            let before = document.text();
            let marks = query.marks_in(document);
            (!marks.is_empty() && scope.reads_open(note, &before)).then(|| {
                let edits = query.replacements(document, &marks, &self.template);
                (Action::ReplaceRanges(edits), marks.len(), before)
            })
        });
        let (edit, done_in_editor, before) = match in_editor {
            Some((edit, places, before)) => (
                Some(edit),
                Replaced {
                    places,
                    notes: 1,
                    ..Replaced::default()
                },
                Some(before),
            ),
            None => (None, Replaced::default(), None),
        };
        let run = self.runs.begin();
        self.under_way = Some((run.clone(), done_in_editor));
        self.stage = ReplaceStage::Replacing;
        let replacing = Replacing {
            run,
            query,
            scope,
            template: self.template.clone(),
            open: open.map(|(note, _)| (note.clone(), before)),
        };
        Some((replacing, edit))
    }

    /// Asks the replacement under way to stop: it leaves the notes it
    /// has not reached, and its report tells what it did until then.
    pub(crate) fn stop(&self) {
        if let Some((run, _)) = &self.under_way {
            run.ask_to_stop();
        }
    }

    /// Takes what the replacement `ticket` names did on disk and shows
    /// the report, what was replaced in the editor counted in. Tells
    /// whether it was the replacement under way; any other changes
    /// nothing.
    pub(crate) fn finished(&mut self, ticket: RunTicket, on_disk: Replaced) -> bool {
        let Some((_, in_editor)) = self.under_way.take_if(|(run, _)| run.ticket == ticket) else {
            return false;
        };
        self.stage = ReplaceStage::Done(Replaced {
            places: on_disk.places + in_editor.places,
            notes: on_disk.notes + in_editor.notes,
            ..on_disk
        });
        true
    }

    /// Forgets the vault, for when it is closed or locked: a replacement
    /// under way is asked to stop and its report will not show, and a
    /// question is taken back. What is typed stays.
    pub(crate) fn forget(&mut self) {
        if let Some((run, _)) = self.under_way.take() {
            run.ask_to_stop();
        }
        self.stage = ReplaceStage::Idle;
    }
}

#[cfg(test)]
mod tests;
