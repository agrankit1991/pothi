// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pothi's window: the COSMIC application around the [`Session`]. It turns
//! input into session calls, carries out the session's effects (note work
//! on a background thread, opening a vault, exiting), and lists the vault's
//! folders and notes in the navigation bar.

use crate::fl;
use crate::session::{Answer, Effect, Intent, Outcome, Prompt, Session};
use cosmic::app::{Core, Task};
use cosmic::iced::keyboard::{self, Key, Modifiers};
use cosmic::iced::{Subscription, window};
use cosmic::prelude::*;
use cosmic::widget::{self, button, icon, nav_bar, tooltip};
use pothi_editor::{Action, live_preview};
use pothi_vault::{Entry, EntryKind, Tree, Vault, VaultError, VaultPath};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The note Pothi shows when no note is open.
const WELCOME: &str = include_str!("../resources/welcome.md");

/// What Pothi starts with, taken from the command line.
pub(crate) struct Flags {
    /// A folder to open as the vault, or a note to open with its folder as
    /// the vault; `None` shows the welcome note.
    pub(crate) path: Option<PathBuf>,
}

/// Pothi's state.
pub(crate) struct Pothi {
    core: Core,
    session: Session,
    vault: Option<Vault>,
    tree: Tree,
    /// The folders open in the navigation bar.
    expanded: BTreeSet<VaultPath>,
    nav: nav_bar::Model,
    /// The window title last set, so it is sent only when it changes.
    title: String,
}

/// Everything that changes Pothi's state.
#[derive(Debug, Clone)]
pub(crate) enum Message {
    /// An edit the editor requested.
    Edit(Action),
    /// Save the open note.
    Save,
    /// The user answered the current prompt.
    Answer(Answer),
    /// Ask the user for a folder to open as the vault.
    ChooseFolder,
    /// The folder the user chose, or `None` when they cancelled.
    FolderChosen(Option<PathBuf>),
    /// Note work finished.
    Done(Outcome),
    /// A key press no widget used, for shortcuts.
    Key(keyboard::Event),
    /// The user asked to close Pothi.
    CloseRequested,
    /// The user has read the reported failure.
    DismissError,
}

impl cosmic::Application for Pothi {
    type Executor = cosmic::executor::Default;
    type Flags = Flags;
    type Message = Message;
    const APP_ID: &'static str = "io.github.agrankit1991.Pothi";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, flags: Flags) -> (Self, Task<Message>) {
        let mut pothi = Self {
            core,
            session: Session::new(WELCOME),
            vault: None,
            tree: Tree::default(),
            expanded: BTreeSet::new(),
            nav: nav_bar::Model::default(),
            title: String::new(),
        };
        let work = flags
            .path
            .map_or_else(Task::none, |path| pothi.start_at(&path));
        let title = pothi.refresh_title();
        (pothi, Task::batch([work, title]))
    }

    fn header_start(&self) -> Vec<Element<'_, Message>> {
        let open =
            button::icon(icon::from_name("folder-open-symbolic")).on_press(Message::ChooseFolder);
        vec![with_tooltip(open, fl!("open-folder"))]
    }

    fn header_end(&self) -> Vec<Element<'_, Message>> {
        let save = button::icon(icon::from_name("document-save-symbolic"))
            .on_press_maybe(self.session.is_dirty().then_some(Message::Save));
        vec![with_tooltip(save, fl!("save"))]
    }

    fn nav_model(&self) -> Option<&nav_bar::Model> {
        self.vault.as_ref().map(|_| &self.nav)
    }

    fn on_nav_select(&mut self, id: nav_bar::Id) -> Task<Message> {
        let Some(entry) = self.nav.data::<Entry>(id).cloned() else {
            return Task::none();
        };
        match entry.kind {
            EntryKind::Folder => {
                if !self.expanded.remove(&entry.path) {
                    self.expanded.insert(entry.path);
                }
                self.rebuild_nav();
                Task::none()
            }
            EntryKind::Note => {
                let effect = self.session.request(Intent::Open(entry.path));
                // Keep the open note selected until the new one has loaded.
                self.rebuild_nav();
                self.finish(effect)
            }
        }
    }

    fn on_app_exit(&mut self) -> Option<Message> {
        Some(Message::CloseRequested)
    }

    fn dialog(&self) -> Option<Element<'_, Message>> {
        let prompt = self.session.prompt()?;
        let note = self
            .session
            .note()
            .map_or_else(String::new, |path| path.stem().to_owned());
        let answer = |answer| Message::Answer(answer);
        let cancel = button::standard(fl!("cancel")).on_press(answer(Answer::Cancel));
        // Text typed with no note open has nowhere to be saved: the only
        // choices are to let it go or keep editing.
        if prompt == Prompt::UnsavedScratch {
            let dialog = widget::dialog()
                .title(fl!("scratch-title"))
                .body(fl!("scratch-body"))
                .primary_action(
                    button::destructive(fl!("discard")).on_press(answer(Answer::Discard)),
                )
                .secondary_action(cancel);
            return Some(dialog.into());
        }
        let (title, body, keep, discard) = match prompt {
            Prompt::UnsavedChanges | Prompt::UnsavedScratch => (
                fl!("unsaved-title", note = note),
                fl!("unsaved-body"),
                button::suggested(fl!("save")),
                fl!("dont-save"),
            ),
            Prompt::ChangedOnDisk => (
                fl!("changed-title", note = note),
                fl!("changed-body"),
                button::destructive(fl!("overwrite")),
                if self.session.has_waiting_request() {
                    fl!("dont-save")
                } else {
                    fl!("reload")
                },
            ),
            Prompt::DeletedOnDisk => (
                fl!("deleted-title", note = note),
                fl!("deleted-body"),
                button::suggested(fl!("save-again")),
                fl!("dont-save"),
            ),
        };
        let mut dialog = widget::dialog()
            .title(title)
            .body(body)
            .primary_action(keep.on_press(answer(Answer::Keep)))
            .secondary_action(cancel);
        if self.session.offers_discard() {
            dialog =
                dialog.tertiary_action(button::text(discard).on_press(answer(Answer::Discard)));
        }
        Some(dialog.into())
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            keyboard::listen().map(Message::Key),
            window::close_requests().map(|_| Message::CloseRequested),
        ])
    }

    fn view(&self) -> Element<'_, Message> {
        let editor = live_preview(self.session.document()).on_action(Message::Edit);
        match self.session.error() {
            Some(error) => cosmic::iced::widget::column![
                widget::warning(error).on_close(Message::DismissError),
                editor
            ]
            .into(),
            None => editor.into(),
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let effect = match message {
            Message::Edit(action) => {
                self.session.edit(action);
                None
            }
            Message::Save => self.session.save(),
            Message::Key(keyboard::Event::KeyPressed { key, modifiers, .. })
                if is_save_shortcut(&key, modifiers) =>
            {
                self.session.save()
            }
            Message::Key(_) | Message::FolderChosen(None) => None,
            Message::Answer(answer) => {
                let effect = self.session.answer(answer);
                self.rebuild_nav();
                effect
            }
            Message::ChooseFolder => return choose_folder(),
            Message::FolderChosen(Some(folder)) => self.session.request(Intent::OpenVault(folder)),
            Message::Done(outcome) => {
                let effect = self.session.finish(outcome);
                self.rebuild_nav();
                effect
            }
            Message::CloseRequested => self.session.request(Intent::Exit),
            Message::DismissError => {
                self.session.dismiss_error();
                None
            }
        };
        self.finish(effect)
    }
}

impl Pothi {
    /// Opens what the command line named: a folder as the vault, or a note
    /// with its folder as the vault.
    fn start_at(&mut self, path: &Path) -> Task<Message> {
        // A path that names nothing is reported rather than opening its
        // parent: a typo such as `pothi ~/nwe.md` would otherwise scan the
        // whole home folder as a vault.
        match std::fs::metadata(path) {
            Ok(found) if found.is_dir() => {
                self.open_vault(path);
                return Task::none();
            }
            Ok(found) if found.is_file() => {}
            Ok(_) => {
                let shown = path.display().to_string();
                self.session.fail(VaultError::NotAFile(shown).to_string());
                return Task::none();
            }
            Err(error) => {
                self.session.fail(format!("{}: {error}", path.display()));
                return Task::none();
            }
        }
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        let Some(folder) = path.parent() else {
            return Task::none();
        };
        self.open_vault(folder);
        let note = self.vault.as_ref().and_then(|vault| vault.locate(&path));
        match note {
            Some(note) => {
                let effect = self.session.request(Intent::Open(note));
                self.finish(effect)
            }
            None => Task::none(),
        }
    }

    /// Carries out the session's effect, if any, and keeps the title current.
    fn finish(&mut self, effect: Option<Effect>) -> Task<Message> {
        let work = match effect {
            Some(Effect::Note(work)) => match self.vault.clone() {
                Some(vault) => in_background(move || Message::Done(work.run(&vault))),
                None => Task::none(),
            },
            Some(Effect::OpenVault(folder)) => {
                self.open_vault(&folder);
                Task::none()
            }
            Some(Effect::Exit) => cosmic::iced::exit(),
            None => Task::none(),
        };
        Task::batch([work, self.refresh_title()])
    }

    /// Opens `folder` as the vault and lists it; a failure is reported and
    /// the current vault stays.
    fn open_vault(&mut self, folder: &Path) {
        match Vault::open(folder).and_then(|vault| vault.scan().map(|tree| (vault, tree))) {
            Ok((vault, tree)) => {
                self.session.reset(WELCOME);
                self.vault = Some(vault);
                self.tree = tree;
                self.expanded.clear();
                self.rebuild_nav();
            }
            Err(error) => self.session.fail(error.to_string()),
        }
    }

    /// Lists the visible part of the vault in the navigation bar, with the
    /// open note selected.
    fn rebuild_nav(&mut self) {
        self.nav.clear();
        for entry in self.tree.visible(&self.expanded) {
            let icon_name = match entry.kind {
                EntryKind::Folder if self.expanded.contains(&entry.path) => "folder-open-symbolic",
                EntryKind::Folder => "folder-symbolic",
                EntryKind::Note => "text-x-generic-symbolic",
            };
            let item = self
                .nav
                .insert()
                .text(entry.path.stem().to_owned())
                .icon(icon::from_name(icon_name))
                .indent(u16::try_from(entry.path.depth()).unwrap_or(u16::MAX))
                .data(entry.clone());
            if self.session.note() == Some(&entry.path) {
                item.activate();
            }
        }
    }

    /// Sets the window title when the session's title changed.
    fn refresh_title(&mut self) -> Task<Message> {
        let title = self.session.title();
        if title == self.title {
            return Task::none();
        }
        self.title.clone_from(&title);
        self.core
            .main_window_id()
            .map_or_else(Task::none, |id| self.set_window_title(title, id))
    }
}

/// Asks the desktop portal for a folder; the answer arrives as
/// [`Message::FolderChosen`].
fn choose_folder() -> Task<Message> {
    cosmic::task::future(async {
        let chosen = cosmic::dialog::file_chooser::open::Dialog::new()
            .title(fl!("choose-folder"))
            .open_folder()
            .await;
        let folder = chosen
            .ok()
            .and_then(|response| response.url().to_file_path().ok());
        Message::FolderChosen(folder)
    })
}

/// Runs blocking `work` on its own thread, so the disk never stalls the UI,
/// and delivers its message.
fn in_background(work: impl FnOnce() -> Message + Send + 'static) -> Task<Message> {
    cosmic::iced::runtime::task::blocking(move |mut sender| {
        // The receiver is gone only when Pothi is closing; the work is done
        // either way.
        sender.try_send(work()).ok();
    })
    .map(cosmic::Action::App)
}

/// An icon button with its label shown on hover.
fn with_tooltip<'a>(
    content: impl Into<Element<'a, Message>>,
    label: String,
) -> Element<'a, Message> {
    widget::tooltip(content, widget::text(label), tooltip::Position::Bottom).into()
}

/// Whether a key press is Ctrl+S (Cmd+S on macOS).
fn is_save_shortcut(key: &Key, modifiers: Modifiers) -> bool {
    modifiers.command() && key.as_ref() == Key::Character("s")
}

#[cfg(test)]
mod tests;
