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
mod tests {
    use super::*;
    use cosmic::Application as _;
    use cosmic::iced::futures::{StreamExt, executor};
    use cosmic::iced::keyboard::key;
    use cosmic::iced::runtime;
    use cosmic::iced::{Point, Size};
    use iced_test::Simulator;
    use std::collections::VecDeque;
    use std::fs;
    use tempfile::TempDir;

    /// A vault folder with `plan.md` ("plan"), `projects/old.md` ("old")
    /// and a hidden `.obsidian` folder.
    fn notes() -> TempDir {
        let folder = TempDir::new().unwrap();
        fs::write(folder.path().join("plan.md"), "plan").unwrap();
        fs::create_dir_all(folder.path().join("projects")).unwrap();
        fs::write(folder.path().join("projects/old.md"), "old").unwrap();
        fs::create_dir_all(folder.path().join(".obsidian")).unwrap();
        folder
    }

    /// Runs `task` as the app runtime would: every message it produces goes
    /// back through `update`, until no work is left. Returns whether Pothi
    /// asked to exit.
    fn drive(pothi: &mut Pothi, task: Task<Message>) -> bool {
        let mut exited = false;
        let mut queue = VecDeque::from([task]);
        while let Some(task) = queue.pop_front() {
            let Some(stream) = runtime::task::into_stream(task) else {
                continue;
            };
            for action in executor::block_on(stream.collect::<Vec<_>>()) {
                match action {
                    runtime::Action::Output(cosmic::Action::App(message)) => {
                        queue.push_back(pothi.update(message));
                    }
                    runtime::Action::Exit => exited = true,
                    _ => {}
                }
            }
        }
        exited
    }

    /// Starts Pothi as the command line would, without a window, and lets
    /// its startup work finish.
    fn start(path: Option<PathBuf>) -> Pothi {
        let (mut pothi, task) = Pothi::init(Core::default(), Flags { path });
        drive(&mut pothi, task);
        pothi
    }

    /// Sends `message` and lets the work it starts finish; returns whether
    /// Pothi asked to exit.
    fn send(pothi: &mut Pothi, message: Message) -> bool {
        let task = pothi.update(message);
        drive(pothi, task)
    }

    /// Selects the navigation entry named `name`, as a click would.
    fn select(pothi: &mut Pothi, name: &str) {
        let id = pothi
            .nav
            .iter()
            .find(|&id| pothi.nav.text(id) == Some(name))
            .unwrap_or_else(|| panic!("{name} is listed"));
        let task = pothi.on_nav_select(id);
        drive(pothi, task);
    }

    fn listed(pothi: &Pothi) -> Vec<(String, u16)> {
        pothi
            .nav
            .iter()
            .map(|id| {
                let text = pothi.nav.text(id).unwrap_or_default().to_owned();
                (text, pothi.nav.indent(id).unwrap_or_default())
            })
            .collect()
    }

    fn type_text(pothi: &mut Pothi, text: &str) {
        send(pothi, Message::Edit(Action::Insert(text.into())));
    }

    fn ctrl_s() -> Message {
        Message::Key(keyboard::Event::KeyPressed {
            key: Key::Character("s".into()),
            modified_key: Key::Character("s".into()),
            physical_key: key::Physical::Code(key::Code::KeyS),
            location: keyboard::Location::Standard,
            modifiers: Modifiers::CTRL,
            text: None,
            repeat: false,
        })
    }

    /// Renders `element` headless at a desktop size.
    fn simulator(
        element: Element<'_, Message>,
    ) -> Simulator<'_, Message, cosmic::Theme, cosmic::Renderer> {
        Simulator::with_size(
            cosmic::iced::Settings::default(),
            Size::new(800.0, 600.0),
            element,
        )
    }

    #[test]
    fn without_a_path_the_welcome_note_shows_and_no_vault_is_open() {
        let pothi = start(None);
        assert_eq!(pothi.session.document().text(), WELCOME);
        assert!(pothi.nav_model().is_none());
        assert_eq!(pothi.title, "Welcome - Pothi");
    }

    #[test]
    fn a_folder_opens_as_the_vault_and_lists_its_top_level() {
        let folder = notes();
        let pothi = start(Some(folder.path().to_path_buf()));
        assert!(pothi.nav_model().is_some());
        assert_eq!(listed(&pothi), [("projects".into(), 0), ("plan".into(), 0)]);
        assert_eq!(pothi.session.document().text(), WELCOME);
    }

    #[test]
    fn a_note_opens_with_its_folder_as_the_vault() {
        let folder = notes();
        let pothi = start(Some(folder.path().join("plan.md")));
        assert_eq!(pothi.session.document().text(), "plan");
        assert_eq!(pothi.title, "\u{2068}plan\u{2069} - Pothi");
        let active = pothi.nav.active();
        assert_eq!(pothi.nav.text(active), Some("plan"));
    }

    #[test]
    fn a_note_that_is_missing_or_a_folder_that_will_not_open_is_reported() {
        let folder = notes();
        let pothi = start(Some(folder.path().join("missing.md")));
        assert!(
            pothi
                .session
                .error()
                .is_some_and(|error| error.contains("missing.md"))
        );
        assert_eq!(pothi.session.document().text(), WELCOME);
        assert!(pothi.vault.is_none(), "the parent is not opened as a vault");

        let pothi = start(Some(folder.path().join("nowhere/missing.md")));
        assert!(pothi.vault.is_none());
        assert!(pothi.session.error().is_some());

        // A relative note name resolves against the working directory.
        let pothi = start(Some(PathBuf::from("no-such-note-here.md")));
        assert!(pothi.session.error().is_some());
        assert!(pothi.vault.is_none());

        // A pipe would block a load forever, so it is refused up front.
        let pipe = folder.path().join("pipe.md");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        if made.is_ok_and(|status| status.success()) {
            let pothi = start(Some(pipe));
            assert!(
                pothi
                    .session
                    .error()
                    .is_some_and(|error| error.ends_with("is not a regular file"))
            );
        }
    }

    #[test]
    fn folders_expand_and_collapse_in_the_navigation_bar() {
        let folder = notes();
        let mut pothi = start(Some(folder.path().to_path_buf()));
        select(&mut pothi, "projects");
        assert_eq!(
            listed(&pothi),
            [
                ("projects".into(), 0),
                ("old".into(), 1),
                ("plan".into(), 0)
            ]
        );
        select(&mut pothi, "projects");
        assert_eq!(listed(&pothi), [("projects".into(), 0), ("plan".into(), 0)]);
    }

    #[test]
    fn selecting_notes_opens_them_and_ctrl_s_saves() {
        let folder = notes();
        let mut pothi = start(Some(folder.path().to_path_buf()));
        select(&mut pothi, "plan");
        assert_eq!(pothi.session.document().text(), "plan");
        type_text(&mut pothi, "my ");
        assert_eq!(pothi.title, "*\u{2068}plan\u{2069} - Pothi");

        send(&mut pothi, ctrl_s());
        assert_eq!(
            fs::read_to_string(folder.path().join("plan.md")).unwrap(),
            "my plan"
        );
        assert_eq!(pothi.title, "\u{2068}plan\u{2069} - Pothi");

        // Other keys, and S without Ctrl, do nothing.
        type_text(&mut pothi, "x");
        let Message::Key(keyboard::Event::KeyPressed { key, .. }) = ctrl_s() else {
            unreachable!()
        };
        assert!(!is_save_shortcut(&key, Modifiers::empty()));
        send(
            &mut pothi,
            Message::Key(keyboard::Event::ModifiersChanged(Modifiers::CTRL)),
        );
        assert!(pothi.session.is_dirty());
        send(&mut pothi, Message::Save);
        assert!(!pothi.session.is_dirty());
    }

    #[test]
    fn closing_with_unsaved_changes_asks_first() {
        let folder = notes();
        let mut pothi = start(Some(folder.path().join("plan.md")));
        type_text(&mut pothi, "my ");
        assert_eq!(
            pothi.on_app_exit().map(|message| send(&mut pothi, message)),
            Some(false)
        );
        assert_eq!(pothi.session.prompt(), Some(Prompt::UnsavedChanges));

        assert!(!send(&mut pothi, Message::Answer(Answer::Cancel)));
        assert!(!send(&mut pothi, Message::CloseRequested));
        assert!(send(&mut pothi, Message::Answer(Answer::Keep)));
        assert_eq!(
            fs::read_to_string(folder.path().join("plan.md")).unwrap(),
            "my plan"
        );
    }

    #[test]
    fn closing_a_clean_note_exits_at_once() {
        let folder = notes();
        let mut pothi = start(Some(folder.path().join("plan.md")));
        assert!(send(&mut pothi, Message::CloseRequested));
    }

    #[test]
    fn choosing_a_folder_opens_it_after_the_guard() {
        let folder = notes();
        let other = TempDir::new().unwrap();
        fs::write(other.path().join("elsewhere.md"), "").unwrap();
        let mut pothi = start(Some(folder.path().join("plan.md")));

        send(&mut pothi, Message::FolderChosen(None));
        assert_eq!(pothi.session.note().map(VaultPath::as_str), Some("plan.md"));

        send(
            &mut pothi,
            Message::FolderChosen(Some(other.path().to_path_buf())),
        );
        assert_eq!(listed(&pothi), [("elsewhere".into(), 0)]);
        assert_eq!(pothi.session.document().text(), WELCOME);

        // A folder that won't open leaves the current vault in place.
        send(
            &mut pothi,
            Message::FolderChosen(Some(other.path().join("missing"))),
        );
        assert_eq!(listed(&pothi), [("elsewhere".into(), 0)]);
        assert!(pothi.session.error().is_some());
        send(&mut pothi, Message::DismissError);
        assert_eq!(pothi.session.error(), None);
    }

    #[test]
    fn the_editor_and_a_failure_show_in_the_window() {
        let folder = notes();
        let missing = folder.path().join("missing.md");
        let pothi = start(Some(missing.clone()));
        let mut ui = simulator(pothi.view());
        let shown = format!(
            "{}: No such file or directory (os error 2)",
            missing.display()
        );
        assert!(ui.find(shown.as_str()).is_ok());
        ui.click(Point::new(400.0, 300.0)).ok();
        ui.typewrite("a");
        let messages: Vec<_> = ui.into_messages().collect();
        assert!(
            messages.iter().any(
                |message| matches!(message, Message::Edit(Action::Insert(text)) if text == "a")
            ),
            "{messages:?}"
        );
    }

    #[test]
    fn the_header_buttons_open_a_folder_and_save() {
        let folder = notes();
        let mut pothi = start(Some(folder.path().join("plan.md")));
        let click_first = |elements: Vec<Element<'_, Message>>| {
            let mut ui = simulator(cosmic::iced::widget::row(elements).into());
            ui.click(Point::new(12.0, 12.0)).ok();
            ui.into_messages().collect::<Vec<_>>()
        };
        let messages = click_first(pothi.header_start());
        assert!(
            matches!(messages.as_slice(), [Message::ChooseFolder]),
            "{messages:?}"
        );
        // Save is disabled while the note is clean.
        assert!(click_first(pothi.header_end()).is_empty());
        type_text(&mut pothi, "x");
        let messages = click_first(pothi.header_end());
        assert!(
            matches!(messages.as_slice(), [Message::Save]),
            "{messages:?}"
        );
    }

    /// The dialog's buttons, clicked by their labels, answer the prompt.
    fn answer_by_clicking(pothi: &Pothi, label: &str) -> Vec<Message> {
        let dialog = pothi.dialog().expect("a prompt is showing");
        let mut ui = simulator(dialog);
        ui.click(label)
            .unwrap_or_else(|_| panic!("{label} is shown"));
        ui.into_messages().collect()
    }

    #[test]
    fn each_prompt_offers_its_answers() {
        let folder = notes();
        let mut pothi = start(Some(folder.path().join("plan.md")));
        assert!(pothi.dialog().is_none());
        type_text(&mut pothi, "my ");
        send(&mut pothi, Message::CloseRequested);
        for (label, answer) in [
            ("Save", Answer::Keep),
            ("Don't save", Answer::Discard),
            ("Cancel", Answer::Cancel),
        ] {
            let messages = answer_by_clicking(&pothi, label);
            assert!(
                matches!(messages.as_slice(), [Message::Answer(given)] if *given == answer),
                "{label}: {messages:?}"
            );
        }

        // Changed on disk: overwrite or reload.
        send(&mut pothi, Message::Answer(Answer::Cancel));
        fs::write(folder.path().join("plan.md"), "theirs").unwrap();
        send(&mut pothi, Message::Save);
        assert_eq!(pothi.session.prompt(), Some(Prompt::ChangedOnDisk));
        assert!(!answer_by_clicking(&pothi, "Overwrite").is_empty());
        assert!(!answer_by_clicking(&pothi, "Reload").is_empty());
        // Closing now waits on the same question, and letting the changes
        // go means not saving them before closing.
        send(&mut pothi, Message::CloseRequested);
        assert!(!answer_by_clicking(&pothi, "Don't save").is_empty());
        let dialog = pothi.dialog().expect("a prompt is showing");
        assert!(simulator(dialog).find("Reload").is_err());
        send(&mut pothi, Message::Answer(Answer::Cancel));
        send(&mut pothi, Message::Save);
        send(&mut pothi, Message::Answer(Answer::Discard));
        assert_eq!(pothi.session.document().text(), "theirs");

        // Deleted on disk: save again, and nothing to discard towards.
        type_text(&mut pothi, "mine ");
        fs::remove_file(folder.path().join("plan.md")).unwrap();
        send(&mut pothi, Message::Save);
        assert_eq!(pothi.session.prompt(), Some(Prompt::DeletedOnDisk));
        assert!(!answer_by_clicking(&pothi, "Save again").is_empty());
        let dialog = pothi.dialog().expect("a prompt is showing");
        assert!(simulator(dialog).find("Don't save").is_err());
        send(&mut pothi, Message::Answer(Answer::Keep));
        assert_eq!(
            fs::read_to_string(folder.path().join("plan.md")).unwrap(),
            "mine theirs"
        );
    }

    #[test]
    fn text_typed_with_no_note_open_is_discarded_only_when_the_user_says_so() {
        let mut pothi = start(None);
        type_text(&mut pothi, "my idea ");
        assert!(!send(&mut pothi, Message::CloseRequested));
        assert_eq!(pothi.session.prompt(), Some(Prompt::UnsavedScratch));
        let dialog = pothi.dialog().expect("a prompt is showing");
        assert!(simulator(dialog).find("Save").is_err());
        for (label, answer) in [("Discard", Answer::Discard), ("Cancel", Answer::Cancel)] {
            let messages = answer_by_clicking(&pothi, label);
            assert!(
                matches!(messages.as_slice(), [Message::Answer(given)] if *given == answer),
                "{label}: {messages:?}"
            );
        }
        assert!(send(&mut pothi, Message::Answer(Answer::Discard)));
    }
}
