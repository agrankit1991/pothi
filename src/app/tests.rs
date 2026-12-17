// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `app.rs`. As its child module they reach its
//! private items.

use super::*;
use crate::link_suggestions::Offered;
use cosmic::iced::advanced::renderer::Headless;
use cosmic::iced::futures::{StreamExt, executor};
use cosmic::iced::keyboard::{Modifiers, key};
use cosmic::iced::runtime;
use cosmic::iced::{Event, Rectangle, mouse};
use cosmic::iced::{Point, Size};
use iced_test::Simulator;
use iced_test::runtime::user_interface::{self, UserInterface};
use iced_test::selector::Candidate;
use pothi_editor::{RowChange, TableChange};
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
    start_with(path, Config::default(), None)
}

/// Starts Pothi at `path` with `config` read from the config file, and
/// `problem` as the reason the file couldn't be used.
fn start_with(path: Option<PathBuf>, config: Config, problem: Option<String>) -> Pothi {
    let flags = Flags {
        path,
        config,
        config_problem: problem,
        last_place: None,
        state_file: None,
        config_file: None,
        plugin_folder: None,
        keymap_preset: pothi_keymap::DEFAULT_PRESET,
    };
    let (mut pothi, task) = Pothi::init(Core::default(), flags);
    drive(&mut pothi, task);
    pothi
}

/// Starts Pothi as it starts with nothing on the command line or with
/// `path`: with `last_place` read from the state file at `state_file`.
fn start_remembering(
    path: Option<PathBuf>,
    last_place: Option<LastPlace>,
    state_file: Option<PathBuf>,
) -> Pothi {
    let flags = Flags {
        path,
        config: Config::default(),
        config_problem: None,
        last_place,
        state_file,
        config_file: None,
        plugin_folder: None,
        keymap_preset: pothi_keymap::DEFAULT_PRESET,
    };
    let (mut pothi, task) = Pothi::init(Core::default(), flags);
    drive(&mut pothi, task);
    pothi
}

/// Sends `message` and lets the work it starts finish; returns whether
/// Pothi asked to exit.
fn send(pothi: &mut Pothi, message: Message) -> bool {
    let task = pothi.update(message);
    drive(pothi, task)
}

/// The entry the file tree lists under the name `name`.
fn entry_named(pothi: &Pothi, name: &str) -> Entry {
    pothi
        .explorer
        .visible()
        .find(|entry| entry.path.stem() == name)
        .cloned()
        .unwrap_or_else(|| panic!("{name} is listed"))
}

/// Clicks the file tree's entry named `name`.
fn select(pothi: &mut Pothi, name: &str) {
    let entry = entry_named(pothi, name);
    send(pothi, Message::EntryClicked(entry));
}

/// The file tree's rows: each entry's name and depth.
fn listed(pothi: &Pothi) -> Vec<(String, usize)> {
    pothi
        .explorer
        .visible()
        .map(|entry| (entry.path.stem().to_owned(), entry.path.depth()))
        .collect()
}

/// The name of the entry the file tree highlights.
fn highlighted(pothi: &Pothi) -> Option<&str> {
    pothi
        .explorer
        .highlighted(pothi.session.note())
        .map(VaultPath::stem)
}

fn type_text(pothi: &mut Pothi, text: &str) {
    send(pothi, Message::Edit(Action::Insert(text.into())));
}

fn ctrl_s() -> Message {
    ctrl("s", key::Code::KeyS)
}

fn ctrl(letter: &str, code: key::Code) -> Message {
    Message::Key(keyboard::Event::KeyPressed {
        key: Key::Character(letter.into()),
        modified_key: Key::Character(letter.into()),
        physical_key: key::Physical::Code(code),
        location: keyboard::Location::Standard,
        modifiers: Modifiers::CTRL,
        text: None,
        repeat: false,
    })
}

/// Renders `element` headless at a desktop size.
fn simulator<M>(element: Element<'_, M>) -> Simulator<'_, M, cosmic::Theme, cosmic::Renderer> {
    Simulator::with_size(
        cosmic::iced::Settings::default(),
        Size::new(800.0, 600.0),
        element,
    )
}

/// Where `wanted` shows as plain text. Only text is inspected: reading a
/// libcosmic text input's text through a selector panics (`todo!()` in
/// its `operation::TextInput::text`), so text search by `find` or `click`
/// can't be used on a view that holds one.
fn text_at<M>(
    ui: &mut Simulator<'_, M, cosmic::Theme, cosmic::Renderer>,
    wanted: &str,
) -> Option<Rectangle> {
    ui.find(|candidate: Candidate<'_>| match candidate {
        Candidate::Text {
            content,
            visible_bounds,
            ..
        } if content == wanted => visible_bounds,
        _ => None,
    })
    .ok()
}

/// Presses and releases the left button at `point`. `click(point)` clicks
/// the centre of the first widget holding the point, which is often a
/// container.
fn press_at<M>(ui: &mut Simulator<'_, M, cosmic::Theme, cosmic::Renderer>, point: Point) {
    ui.point_at(point);
    ui.simulate([
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
    ]);
}

/// The header's buttons, by their place from the left.
const BACK: usize = 0;
const FORWARD: usize = 1;
const NEW_NOTE: usize = 2;
const FIND_NOTE: usize = 3;
const MENU_BAR: usize = 4;

/// The message picking `command` in the menu bar leads to; `None` while
/// its entry is greyed out. The menus open in a popup the simulator can't
/// search, so the pick is made on the entries themselves.
fn from_menu_bar(pothi: &Pothi, command: AppCommand) -> Option<Message> {
    let menus = main_menu::menus(pothi.menu_state(), pothi.session.document());
    let state = menus
        .iter()
        .flat_map(|menu| &menu.entries)
        .find_map(|entry| match entry {
            MenuEntry::Command {
                command: Command::App(each),
                state,
                ..
            } if *each == command => Some(*state),
            _ => None,
        })
        .expect("the menu bar offers the command");
    if state == EntryState::Disabled {
        return None;
    }
    match menu::Action::message(&Command::App(command)) {
        Message::Window(WindowEvent::Run(Command::App(picked))) => Some(pothi.message_for(picked)),
        other => panic!("a menu's entry runs its command, not {other:?}"),
    }
}

/// Clicks the `index`th of `buttons`, rendered alone.
fn click_button(buttons: Vec<Element<'_, Message>>, index: usize) -> Vec<Message> {
    let button = buttons.into_iter().nth(index).expect("the button exists");
    let mut ui = simulator(cosmic::iced::widget::row([button]).into());
    press_at(&mut ui, Point::new(12.0, 12.0));
    ui.into_messages().collect()
}

#[test]
fn without_a_path_the_welcome_note_shows_and_no_vault_is_open() {
    let pothi = start(None);
    assert_eq!(pothi.session.document().text(), WELCOME);
    assert!(!pothi.nav_bar_enabled());
    assert_eq!(pothi.title, "Welcome - Pothi");
}

#[test]
fn a_folder_opens_as_the_vault_and_lists_its_top_level() {
    let folder = notes();
    let pothi = start(Some(folder.path().to_path_buf()));
    assert!(pothi.nav_bar_enabled());
    assert_eq!(listed(&pothi), [("projects".into(), 0), ("plan".into(), 0)]);
    assert_eq!(pothi.session.document().text(), WELCOME);
}

#[test]
fn a_note_opens_with_its_folder_as_the_vault() {
    let folder = notes();
    let pothi = start(Some(folder.path().join("plan.md")));
    assert_eq!(pothi.session.document().text(), "plan");
    assert_eq!(pothi.title, "\u{2068}plan\u{2069} - Pothi");
    assert_eq!(highlighted(&pothi), Some("plan"));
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
    if cfg!(unix) && made.is_ok_and(|status| status.success()) {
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
    send(
        &mut pothi,
        chord(
            Key::Character("s".into()),
            key::Code::KeyS,
            Modifiers::empty(),
        ),
    );
    send(&mut pothi, ctrl("j", key::Code::KeyJ));
    send(
        &mut pothi,
        Message::Key(keyboard::Event::ModifiersChanged(Modifiers::CTRL)),
    );
    assert!(pothi.session.is_dirty());
    send(&mut pothi, Message::Save);
    assert!(!pothi.session.is_dirty());
}

#[test]
fn closing_saves_unsaved_changes_first() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().join("plan.md")));
    type_text(&mut pothi, "my ");
    assert_eq!(
        pothi.on_app_exit().map(|message| send(&mut pothi, message)),
        Some(true)
    );
    assert_eq!(pothi.session.prompt(), None);
    assert_eq!(
        fs::read_to_string(folder.path().join("plan.md")).unwrap(),
        "my plan"
    );
}

/// Makes `plan.md` in `folder` read-only, or writable again, so saving it
/// fails or works.
#[cfg(unix)]
fn lock_plan(folder: &TempDir, is_locked: bool) {
    use std::os::unix::fs::PermissionsExt as _;
    let mode = if is_locked { 0o444 } else { 0o644 };
    fs::set_permissions(
        folder.path().join("plan.md"),
        fs::Permissions::from_mode(mode),
    )
    .unwrap();
}

#[cfg(unix)]
#[test]
fn closing_when_the_save_fails_asks_and_names_the_reason() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().join("plan.md")));
    type_text(&mut pothi, "my ");
    lock_plan(&folder, true);
    assert!(!send(&mut pothi, Message::CloseRequested));
    assert_eq!(pothi.session.prompt(), Some(Prompt::SaveFailed));
    assert!(dialog_shows(
        &pothi,
        "\u{2068}plan.md is read-only\u{2069}. Try saving again, or let your changes go?"
    ));

    lock_plan(&folder, false);
    assert!(send(&mut pothi, Message::Answer(Answer::Keep)));
    assert_eq!(
        fs::read_to_string(folder.path().join("plan.md")).unwrap(),
        "my plan"
    );
}

#[test]
fn the_autosave_timer_runs_only_with_unsaved_changes_and_saves() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().join("plan.md")));
    let resting = subscription_sources(&pothi);
    type_text(&mut pothi, "my ");
    assert_eq!(subscription_sources(&pothi), resting + 1);
    send(&mut pothi, Message::AutosaveTick);
    assert!(pothi.session.is_dirty());
    send(&mut pothi, Message::AutosaveTick);
    assert!(!pothi.session.is_dirty());
    assert_eq!(subscription_sources(&pothi), resting);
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
    send(&mut pothi, Message::Dismiss(Notice::Error));
    assert_eq!(pothi.session.error(), None);
}

#[test]
fn the_editor_and_a_failure_show_in_the_window() {
    let folder = notes();
    let missing = folder.path().join("missing.md");
    let pothi = start(Some(missing.clone()));
    let mut ui = simulator(pothi.view());
    let shown = format!("{}: {}", missing.display(), no_such_file());
    assert!(ui.find(shown.as_str()).is_ok());
    ui.click(Point::new(400.0, 300.0)).ok();
    ui.typewrite("a");
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(
        messages
            .iter()
            .any(|message| matches!(message, Message::Edit(Action::Insert(text)) if text == "a")),
        "{messages:?}"
    );
}

#[test]
fn the_header_buttons_open_a_folder_and_save() {
    let folder = notes();
    let pothi = start(Some(folder.path().join("plan.md")));
    assert!(matches!(
        from_menu_bar(&pothi, AppCommand::OpenVault),
        Some(Message::ChooseFolder)
    ));
    assert!(matches!(
        from_menu_bar(&pothi, AppCommand::NewFolder),
        Some(Message::NewFolder)
    ));
    // Save lives in the status bar (D40).
    assert!(pothi.header_end().is_empty());
}

/// The dialog's buttons, clicked by their labels, answer the prompt.
fn answer_by_clicking(pothi: &Pothi, label: &str) -> Vec<Message> {
    let dialog = pothi.dialog().expect("a prompt is showing");
    let mut ui = simulator(dialog);
    ui.click(label)
        .unwrap_or_else(|_| panic!("{label} is shown"));
    ui.into_messages().collect()
}

#[cfg(unix)]
#[test]
fn each_prompt_offers_its_answers() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().join("plan.md")));
    assert!(pothi.dialog().is_none());
    type_text(&mut pothi, "my ");
    lock_plan(&folder, true);
    send(&mut pothi, Message::CloseRequested);
    for (label, answer) in [
        ("Try again", Answer::Keep),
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
    lock_plan(&folder, false);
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

// Tests never move an entry that exists to the trash: `task::blocking`
// starts its thread as soon as the task is made, so even a trash task that
// is never driven would reach the desktop's real trash. Trashing itself is
// tested in `pothi-vault`, with the trash redirected to a temporary folder.

/// Right-clicks the navigation entry named `name`, then picks `action` from
/// its menu.
fn from_menu(pothi: &mut Pothi, name: &str, action: EntryAction) {
    let entry = entry_named(pothi, name);
    send(pothi, Message::EntryMenu(entry));
    send(pothi, Message::Entry(action));
}

fn form_purpose(pothi: &Pothi) -> Option<&Purpose> {
    pothi.form.as_ref().map(FileForm::purpose)
}

/// Clicks `label` in the dialog showing and returns what it published.
fn click_in_dialog(pothi: &Pothi, label: &str) -> Vec<Message> {
    let dialog = pothi.dialog().expect("a dialog is showing");
    let mut ui = simulator(dialog);
    let bounds = text_at(&mut ui, label).unwrap_or_else(|| panic!("{label} is shown"));
    press_at(&mut ui, bounds.center());
    ui.into_messages().collect()
}

/// Whether the dialog showing has `wanted` as plain text.
fn dialog_shows(pothi: &Pothi, wanted: &str) -> bool {
    let dialog = pothi.dialog().expect("a dialog is showing");
    text_at(&mut simulator(dialog), wanted).is_some()
}

#[test]
fn a_new_note_from_the_header_is_created_listed_and_opened() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "projects");
    select(&mut pothi, "old");
    let messages = click_button(pothi.header_buttons(), NEW_NOTE);
    assert!(
        matches!(messages.as_slice(), [Message::NewNote]),
        "{messages:?}"
    );
    send(&mut pothi, Message::NewNote);
    assert_eq!(form_purpose(&pothi), Some(&Purpose::NewNote));
    // An empty name leaves Create disabled, with nothing to point out.
    assert!(click_in_dialog(&pothi, "Create").is_empty());
    send(&mut pothi, Message::FormName("ideas".into()));
    let messages = click_in_dialog(&pothi, "Create");
    assert!(
        matches!(messages.as_slice(), [Message::FormSubmit]),
        "{messages:?}"
    );
    send(&mut pothi, Message::FormSubmit);
    assert!(pothi.form.is_none());
    assert_eq!(
        fs::read_to_string(folder.path().join("projects/ideas.md")).unwrap(),
        ""
    );
    assert_eq!(
        pothi.session.note(),
        Some(&VaultPath::new("projects/ideas.md").unwrap())
    );
    assert_eq!(
        listed(&pothi),
        [
            ("projects".into(), 0),
            ("ideas".into(), 1),
            ("old".into(), 1),
            ("plan".into(), 0)
        ]
    );
    assert_eq!(highlighted(&pothi), Some("ideas"));
}

#[test]
fn the_keymap_starts_from_the_preset_pothi_was_started_with() {
    let cmd = |letter: &str, code: key::Code| {
        Message::Key(keyboard::Event::KeyPressed {
            key: Key::Character(letter.into()),
            modified_key: Key::Character(letter.into()),
            physical_key: key::Physical::Code(code),
            location: keyboard::Location::Standard,
            modifiers: Modifiers::LOGO,
            text: None,
            repeat: false,
        })
    };
    let start_on_a_mac = |config: Config| {
        let folder = notes();
        let flags = Flags {
            path: Some(folder.path().to_path_buf()),
            config,
            config_problem: None,
            last_place: None,
            state_file: None,
            config_file: None,
            plugin_folder: None,
            keymap_preset: pothi_keymap::MACOS_PRESET,
        };
        let (mut pothi, task) = Pothi::init(Core::default(), flags);
        drive(&mut pothi, task);
        (folder, pothi)
    };
    // Cmd runs the commands, and Ctrl is left alone.
    let (_folder, mut pothi) = start_on_a_mac(Config::default());
    send(&mut pothi, ctrl("n", key::Code::KeyN));
    assert!(pothi.form.is_none());
    send(&mut pothi, cmd("n", key::Code::KeyN));
    assert_eq!(form_purpose(&pothi), Some(&Purpose::NewNote));

    // A preset the config names stays.
    let config: Config = toml::from_str("[keymap]\npreset = \"pothi\"").unwrap();
    let (_folder, mut pothi) = start_on_a_mac(config);
    send(&mut pothi, cmd("n", key::Code::KeyN));
    assert!(pothi.form.is_none());
    send(&mut pothi, ctrl("n", key::Code::KeyN));
    assert_eq!(form_purpose(&pothi), Some(&Purpose::NewNote));
}

#[test]
fn ctrl_n_asks_for_a_note_and_escape_closes_the_dialog() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    send(&mut pothi, ctrl("n", key::Code::KeyN));
    assert_eq!(form_purpose(&pothi), Some(&Purpose::NewNote));
    let task = pothi.on_escape();
    drive(&mut pothi, task);
    assert!(pothi.form.is_none());
}

#[test]
fn without_a_vault_nothing_asks_for_a_name() {
    let mut pothi = start(None);
    send(&mut pothi, Message::NewNote);
    send(&mut pothi, Message::NewFolder);
    assert!(pothi.form.is_none());
    assert!(click_button(pothi.header_buttons(), NEW_NOTE).is_empty());
    assert!(from_menu_bar(&pothi, AppCommand::NewFolder).is_none());
}

#[test]
fn a_name_that_cannot_be_used_says_why_and_is_not_submitted() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    send(&mut pothi, Message::NewNote);
    for (typed, shown) in [
        ("plan", "That folder already has something with this name."),
        ("a/b", "A name can't contain /."),
        (".secret", "A name starting with . would hide it."),
        (
            "two\nlines",
            "A name can't contain line breaks or other control characters.",
        ),
    ] {
        send(&mut pothi, Message::FormName(typed.into()));
        assert!(dialog_shows(&pothi, shown), "{typed:?}");
        assert!(click_in_dialog(&pothi, "Create").is_empty(), "{typed:?}");
    }
    send(&mut pothi, Message::FormSubmit);
    assert!(pothi.form.is_some());
}

#[test]
fn a_folder_made_from_a_folders_menu_goes_inside_it() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    from_menu(&mut pothi, "projects", EntryAction::NewFolder);
    assert_eq!(form_purpose(&pothi), Some(&Purpose::NewFolder));
    send(&mut pothi, Message::FormName("archive".into()));
    send(&mut pothi, Message::FormSubmit);
    assert!(folder.path().join("projects/archive").is_dir());
    assert_eq!(
        listed(&pothi),
        [
            ("projects".into(), 0),
            ("archive".into(), 1),
            ("old".into(), 1),
            ("plan".into(), 0)
        ]
    );
    from_menu(&mut pothi, "archive", EntryAction::NewNote);
    send(&mut pothi, Message::FormName("idea".into()));
    send(&mut pothi, Message::FormSubmit);
    assert!(folder.path().join("projects/archive/idea.md").is_file());
}

#[test]
fn the_menu_is_offered_and_acts_on_the_entry_right_clicked() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    assert!(
        entry_menu(EntryKind::Folder, false).len() > entry_menu(EntryKind::Note, false).len(),
        "a folder's menu also creates in it"
    );
    // The menu's items render in a popup that the simulator's search can't
    // see, so the right-click and the pick are sent as libcosmic sends
    // them; showing the menu is a manual check.
    from_menu(&mut pothi, "plan", EntryAction::Rename);
    assert!(
        matches!(form_purpose(&pothi), Some(Purpose::Rename(entry)) if entry.path.as_str() == "plan.md")
    );
    send(&mut pothi, Message::FormCancel);
    from_menu(&mut pothi, "plan", EntryAction::NewNote);
    let form = pothi.form.as_ref().expect("the dialog is showing");
    assert_eq!(form.folder_index(pothi.explorer.tree()), Some(0));
}

#[test]
fn renaming_the_open_note_into_a_folder_keeps_it_open() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().join("plan.md")));
    type_text(&mut pothi, "my ");
    from_menu(&mut pothi, "plan", EntryAction::Rename);
    let form = pothi.form.as_ref().expect("the dialog is showing");
    assert_eq!(form.name(), "plan");
    // Nothing changed yet: Rename stays disabled.
    assert!(click_in_dialog(&pothi, "Rename").is_empty());
    send(&mut pothi, Message::FormName("goals".into()));
    send(&mut pothi, Message::FormFolder(1));
    send(&mut pothi, Message::FormSubmit);
    assert!(!folder.path().join("plan.md").exists());
    let moved = VaultPath::new("projects/goals.md").unwrap();
    assert_eq!(pothi.session.note(), Some(&moved));
    assert!(pothi.session.is_dirty());
    send(&mut pothi, ctrl_s());
    assert_eq!(
        fs::read_to_string(folder.path().join("projects/goals.md")).unwrap(),
        "my plan"
    );
    assert_eq!(highlighted(&pothi), Some("goals"));
}

#[test]
fn trashing_asks_first_and_reports_a_failure() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    from_menu(&mut pothi, "projects", EntryAction::Trash);
    {
        let dialog = pothi.dialog().expect("the question is showing");
        let mut ui = simulator(dialog);
        assert!(text_at(&mut ui, "Move \u{2068}projects\u{2069} to the trash?").is_some());
        assert!(
            text_at(
                &mut ui,
                "Everything in this folder goes with it. You can restore it from the trash."
            )
            .is_some()
        );
    }
    from_menu(&mut pothi, "plan", EntryAction::Trash);
    let messages = click_in_dialog(&pothi, "Move to trash");
    assert!(
        matches!(messages.as_slice(), [Message::FormSubmit]),
        "{messages:?}"
    );
    // Gone from disk before the answer: the vault refuses before the
    // trash is reached, and the listing catches up.
    fs::remove_file(folder.path().join("plan.md")).unwrap();
    send(&mut pothi, Message::FormSubmit);
    assert!(
        pothi
            .session
            .error()
            .is_some_and(|error| error.starts_with("plan.md: ")),
        "{:?}",
        pothi.session.error()
    );
    assert_eq!(listed(&pothi), [("projects".into(), 0)]);
}

#[cfg(unix)]
#[test]
fn escape_cancels_a_question_before_a_file_dialog() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().join("plan.md")));
    type_text(&mut pothi, "my ");
    lock_plan(&folder, true);
    send(&mut pothi, Message::NewNote);
    send(&mut pothi, Message::CloseRequested);
    assert_eq!(pothi.session.prompt(), Some(Prompt::SaveFailed));
    assert!(dialog_shows(&pothi, "Don't save"));
    let task = pothi.on_escape();
    drive(&mut pothi, task);
    assert_eq!(pothi.session.prompt(), None);
    assert_eq!(form_purpose(&pothi), Some(&Purpose::NewNote));
}

#[test]
fn a_stale_or_failed_listing_is_handled() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    let overtaken = pothi.explorer.request_scan().expect("a scan to start");
    // The vault changes while that scan runs, so its listing is dropped.
    assert_eq!(pothi.explorer.request_scan(), None);
    send(&mut pothi, Message::Scanned(overtaken, Ok(Tree::default())));
    assert_eq!(listed(&pothi).len(), 2);

    let failing = pothi.explorer.request_scan().expect("a scan to start");
    send(
        &mut pothi,
        Message::Scanned(failing, Err("unreadable".into())),
    );
    assert_eq!(pothi.session.error(), Some("unreadable"));
    assert_eq!(listed(&pothi).len(), 2);
}

/// The messages `task` produces, for a test to count before it sends them
/// on.
fn produced(task: Task<Message>) -> Vec<Message> {
    let Some(stream) = runtime::task::into_stream(task) else {
        return Vec::new();
    };
    executor::block_on(stream.collect::<Vec<_>>())
        .into_iter()
        .filter_map(|action| match action {
            runtime::Action::Output(cosmic::Action::App(message)) => Some(message),
            _ => None,
        })
        .collect()
}

/// How many listings and how many index reads are among `messages`.
fn scans_among(messages: &[Message]) -> (usize, usize) {
    let count = |wanted: fn(&Message) -> bool| messages.iter().filter(|&m| wanted(m)).count();
    (
        count(|message| matches!(message, Message::Scanned(..))),
        count(|message| matches!(message, Message::Indexed(..))),
    )
}

#[test]
fn files_changing_fast_start_one_more_scan_and_never_one_each() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));

    // The first signal starts a listing and a read of the index.
    let first = produced(pothi.update(Message::FilesChanged));
    assert_eq!(scans_among(&first), (1, 1));
    // More files change while those run, as during an import: nothing
    // more starts.
    fs::write(folder.path().join("late.md"), "").unwrap();
    for _ in 0..5 {
        let during = produced(pothi.update(Message::FilesChanged));
        assert_eq!(scans_among(&during), (0, 0));
    }

    // Each job ends and runs once more, for all five signals together.
    let mut following = Vec::new();
    for message in first {
        following.extend(produced(pothi.update(message)));
    }
    assert_eq!(scans_among(&following), (1, 1));
    let mut after = Vec::new();
    for message in following {
        after.extend(produced(pothi.update(message)));
    }
    assert_eq!(scans_among(&after), (0, 0));
    assert!(listed_paths(&pothi).contains(&"late.md".to_owned()));
    assert!(
        pothi
            .index
            .resolve("late", &VaultPath::new("plan.md").unwrap())
            .is_some()
    );
}

#[test]
fn opening_another_vault_closes_the_file_dialog() {
    let folder = notes();
    let other = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    send(&mut pothi, Message::NewFolder);
    send(
        &mut pothi,
        Message::FolderChosen(Some(other.path().to_path_buf())),
    );
    assert!(pothi.form.is_none());
    send(&mut pothi, Message::Entry(EntryAction::Rename));
    assert!(pothi.form.is_none());
}

#[test]
fn a_slow_vault_never_replaces_one_chosen_after_it() {
    let first = notes();
    let slow = notes();
    let chosen = notes();
    fs::write(chosen.path().join("chosen.md"), "").unwrap();
    let mut pothi = start(Some(first.path().to_path_buf()));
    let Some(Effect::OpenVault { ticket: late, .. }) = pothi
        .session
        .request(Intent::OpenVault(slow.path().to_path_buf()))
    else {
        panic!("the slow vault starts opening")
    };
    send(
        &mut pothi,
        Message::FolderChosen(Some(chosen.path().to_path_buf())),
    );
    assert_eq!(listed(&pothi).len(), 3);
    let vault = Vault::open(slow.path()).unwrap();
    let tree = vault.scan().unwrap();
    let opened = OpenedVault {
        vault,
        tree,
        note: None,
        recovery_key: None,
    };
    send(
        &mut pothi,
        Message::VaultOpened(late, Opening::Opened(opened)),
    );
    assert!(listed(&pothi).iter().any(|(name, _)| name == "chosen"));
    for stale in [
        Opening::Failed("late".into()),
        Opening::Refused,
        Opening::Locked(slow.path().to_path_buf()),
    ] {
        send(&mut pothi, Message::VaultOpened(late, stale));
    }
    assert!(pothi.password_form.is_none());
    assert_eq!(pothi.session.error(), None);
}

/// The folder the open file dialog puts its entry in, as the vault path's
/// text; "" is the vault's top level.
fn form_folder(pothi: &Pothi) -> String {
    let form = pothi.form.as_ref().expect("the dialog is showing");
    let tree = pothi.explorer.tree();
    let index = form.folder_index(tree).expect("the folder is listed");
    form.folder_choices(tree)[index]
        .as_ref()
        .map_or_else(String::new, |folder| folder.as_str().to_owned())
}

#[test]
fn new_entries_go_where_the_user_is_working() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    // Nothing open or selected: the top of the vault.
    send(&mut pothi, ctrl("n", key::Code::KeyN));
    assert_eq!(form_folder(&pothi), "");
    send(&mut pothi, Message::FormCancel);

    // A clicked folder is selected and highlighted, open or closed.
    select(&mut pothi, "projects");
    assert_eq!(highlighted(&pothi), Some("projects"));
    send(&mut pothi, Message::NewFolder);
    assert_eq!(form_folder(&pothi), "projects");
    send(&mut pothi, Message::FormCancel);
    select(&mut pothi, "projects");
    send(&mut pothi, Message::NewNote);
    assert_eq!(form_folder(&pothi), "projects");
    send(&mut pothi, Message::FormCancel);

    // Opening a note moves the selection to it: its folder is used.
    select(&mut pothi, "plan");
    assert_eq!(highlighted(&pothi), Some("plan"));
    send(&mut pothi, Message::NewNote);
    assert_eq!(form_folder(&pothi), "");
}

#[test]
fn changes_made_elsewhere_show_in_the_tree_and_the_open_note() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "plan");
    fs::write(folder.path().join("plan.md"), "theirs").unwrap();
    fs::write(folder.path().join("added.md"), "").unwrap();
    send(&mut pothi, Message::FilesChanged);
    assert_eq!(pothi.session.document().text(), "theirs");
    assert_eq!(
        listed(&pothi),
        [
            ("projects".into(), 0),
            ("added".into(), 0),
            ("plan".into(), 0)
        ]
    );

    // A selected folder deleted elsewhere no longer takes new entries.
    select(&mut pothi, "projects");
    fs::remove_dir_all(folder.path().join("projects")).unwrap();
    send(&mut pothi, Message::FilesChanged);
    send(&mut pothi, Message::NewNote);
    assert_eq!(form_folder(&pothi), "");
}

#[test]
fn a_watch_that_cannot_start_is_reported() {
    let folder = TempDir::new().unwrap();
    let vault = Vault::open(folder.path()).unwrap();
    drop(folder);
    let mut changes = Box::pin(watch_changes(&vault));
    let Some(Message::WatchFailed(error)) = executor::block_on(changes.next()) else {
        panic!("expected the watch to fail");
    };
    let mut pothi = start(None);
    send(&mut pothi, Message::WatchFailed(error.clone()));
    assert_eq!(pothi.session.error(), Some(error.as_str()));
}

#[test]
fn the_watch_reports_a_note_written_by_another_program() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    let folder = notes();
    let vault = Vault::open(folder.path()).unwrap();
    let mut changes = Box::pin(watch_changes(&vault));
    // The watch starts on the stream's first poll, so the other program
    // keeps writing until the stream has seen a change.
    let seen = Arc::new(AtomicBool::new(false));
    let writer = {
        let seen = Arc::clone(&seen);
        let root = folder.path().to_path_buf();
        std::thread::spawn(move || {
            for index in 0..100 {
                if seen.load(Ordering::Relaxed) {
                    break;
                }
                fs::write(root.join(format!("new {index}.md")), "").unwrap();
                std::thread::sleep(Duration::from_millis(100));
            }
        })
    };
    let first = executor::block_on(changes.next());
    seen.store(true, Ordering::Relaxed);
    writer.join().unwrap();
    assert!(matches!(first, Some(Message::FilesChanged)));
}

#[test]
fn a_followed_link_opens_its_note_once_the_vault_is_indexed() {
    let folder = notes();
    fs::write(folder.path().join("plan.md"), "See [[old]].").unwrap();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "plan");
    send(&mut pothi, Message::Follow(Position::new(0, 6)));
    assert_eq!(
        pothi.session.note(),
        Some(&VaultPath::new("projects/old.md").unwrap())
    );
    assert_eq!(pothi.session.document().text(), "old");
}

#[test]
fn an_index_read_for_a_vault_since_closed_is_dropped() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    let run = pothi.indexing.request().expect("a read to start");
    pothi.forget_vault();
    let stale = Arc::new(Index::new([(VaultPath::new("stale.md").unwrap(), "")]));
    send(&mut pothi, Message::Indexed(run, Some(stale)));
    assert_eq!(
        pothi
            .index
            .resolve("stale", &VaultPath::new("plan.md").unwrap()),
        None
    );
}

#[test]
fn an_index_read_while_the_vault_changed_is_taken_in_and_read_once_more() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    let plan = VaultPath::new("plan.md").unwrap();
    let run = pothi.indexing.request().expect("a read to start");
    assert_eq!(pothi.indexing.request(), None);
    let early = Arc::new(Index::new([(VaultPath::new("early.md").unwrap(), "")]));

    let following = pothi.update(Message::Indexed(run, Some(early)));

    // What it read is used until the read that follows arrives.
    assert!(pothi.index.resolve("early", &plan).is_some());
    drive(&mut pothi, following);
    assert_eq!(pothi.index.resolve("early", &plan), None);
    assert!(pothi.index.resolve("old", &plan).is_some());
}

#[test]
fn a_link_to_a_missing_note_asks_for_it_with_its_name_and_folder_filled_in() {
    let folder = notes();
    fs::write(
        folder.path().join("projects/old.md"),
        "Next: [[New idea]] and [[old]]",
    )
    .unwrap();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "projects");
    select(&mut pothi, "old");
    // A link to the open note itself does nothing.
    send(&mut pothi, Message::Follow(Position::new(0, 25)));
    assert!(pothi.form.is_none());

    send(&mut pothi, Message::Follow(Position::new(0, 8)));
    assert_eq!(form_purpose(&pothi), Some(&Purpose::NewNote));
    assert_eq!(pothi.form.as_ref().map(FileForm::name), Some("New idea"));
    assert_eq!(form_folder(&pothi), "projects");
    send(&mut pothi, Message::FormSubmit);
    assert_eq!(
        pothi.session.note(),
        Some(&VaultPath::new("projects/New idea.md").unwrap())
    );
    assert!(folder.path().join("projects/New idea.md").is_file());
}

#[test]
fn following_with_no_note_open_does_nothing() {
    let mut pothi = start(None);
    send(&mut pothi, Message::Follow(Position::new(0, 0)));
    assert!(pothi.form.is_none());
    assert_eq!(pothi.session.note(), None);
}

#[test]
fn the_context_panel_docks_and_the_status_bar_toggles_it() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    assert!(!pothi.core.window.context_is_overlay);
    assert!(pothi.context_drawer().is_enabled());
    assert!(!pothi.core.show_context());
    for shown in [true, false] {
        let messages = click_in_footer(&pothi, "Context");
        assert!(
            matches!(messages.as_slice(), [Message::ShowContext(show)] if *show == shown),
            "{messages:?}"
        );
        send(&mut pothi, Message::ShowContext(shown));
        assert_eq!(pothi.core.show_context(), shown);
    }
}

/// Clicks `label` in the status bar and returns what it published.
fn click_in_footer(pothi: &Pothi, label: &str) -> Vec<Message> {
    let mut ui = simulator(pothi.footer().expect("the status bar shows"));
    let bounds = text_at(&mut ui, label).unwrap_or_else(|| panic!("{label} is shown"));
    press_at(&mut ui, bounds.center());
    ui.into_messages().collect()
}

/// Whether the status bar holds `wanted` as plain text.
fn footer_shows(pothi: &Pothi, wanted: &str) -> bool {
    text_at(
        &mut simulator(pothi.footer().expect("the status bar shows")),
        wanted,
    )
    .is_some()
}

#[test]
fn the_status_bar_tells_the_save_state_caret_words_and_backlinks() {
    let folder = notes();
    fs::write(folder.path().join("top.md"), "See [[plan]].").unwrap();
    fs::write(folder.path().join("plan.md"), "One two\nthree").unwrap();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "plan");
    for shown in [
        "Saved",
        "Ln \u{2068}1\u{2069}, Col \u{2068}1\u{2069}",
        "\u{2068}3\u{2069} words",
        "Context",
    ] {
        assert!(footer_shows(&pothi, shown), "{shown} is shown");
    }
    assert_eq!(pothi.context_hint(), "\u{2068}1\u{2069} backlink");
    type_text(&mut pothi, "x");
    send(
        &mut pothi,
        Message::Edit(Action::Move {
            motion: pothi_editor::Motion::LineEnd,
            select: true,
        }),
    );
    for shown in [
        "Unsaved changes",
        "Ln \u{2068}1\u{2069}, Col \u{2068}9\u{2069}",
        "\u{2068}2\u{2069} words selected",
    ] {
        assert!(footer_shows(&pothi, shown), "{shown} is shown");
    }
    // Autosave (D47) leaves no Save button to press.
    assert!(!footer_shows(&pothi, "Save"));
    let messages = click_in_footer(&pothi, "Context");
    assert!(
        matches!(messages.as_slice(), [Message::ShowContext(true)]),
        "{messages:?}"
    );
}

#[test]
fn with_no_note_open_the_context_hint_names_the_panel() {
    let folder = notes();
    let pothi = start(Some(folder.path().to_path_buf()));
    assert_eq!(pothi.context_hint(), "Context");
}

#[test]
fn without_a_vault_the_context_panel_is_off_and_asks_for_a_note() {
    let pothi = start(None);
    assert!(!footer_shows(&pothi, "Context"));
    assert!(footer_shows(
        &pothi,
        "Ln \u{2068}1\u{2069}, Col \u{2068}1\u{2069}"
    ));
    let mut ui = simulator(pothi.context_panel());
    assert!(text_at(&mut ui, "Open a note to see which notes link to it.").is_some());
}

#[test]
fn a_note_nothing_links_to_says_so() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "plan");
    let mut ui = simulator(pothi.context_panel());
    assert!(text_at(&mut ui, "No other note links here.").is_some());
}

#[test]
fn the_backlinks_panel_lists_each_linking_note_and_a_click_opens_it() {
    let folder = notes();
    fs::write(
        folder.path().join("projects/old.md"),
        "See [[plan]] here.\nAnd [[plan]] again.",
    )
    .unwrap();
    fs::write(folder.path().join("top.md"), "[[plan]]").unwrap();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "plan");
    let mut ui = simulator(pothi.context_panel());
    for line in [
        "old",
        "projects",
        "See [[plan]] here.",
        "And [[plan]] again.",
        "top",
        "[[plan]]",
    ] {
        assert!(text_at(&mut ui, line).is_some(), "{line} is shown");
    }
    let mention = text_at(&mut ui, "And [[plan]] again.").unwrap();
    press_at(&mut ui, mention.center());
    let messages: Vec<_> = ui.into_messages().collect();
    let old = VaultPath::new("projects/old.md").unwrap();
    assert!(
        matches!(messages.as_slice(), [Message::OpenNote(note)] if *note == old),
        "{messages:?}"
    );
    for message in messages {
        send(&mut pothi, message);
    }
    assert_eq!(pothi.session.note(), Some(&old));
}

/// A press of `named` with no modifiers, as the window delivers it.
fn named_key(named: key::Named) -> Event {
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Named(named),
        modified_key: Key::Named(named),
        physical_key: key::Physical::Code(key::Code::ArrowDown),
        location: keyboard::Location::Standard,
        modifiers: Modifiers::empty(),
        text: None,
        repeat: false,
    })
}

#[test]
fn keys_a_dialog_leaves_alone_never_reach_the_note_under_it() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "plan");
    let mut ui = simulator(pothi.view());
    ui.simulate([named_key(key::Named::ArrowDown)]);
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(
        matches!(messages.as_slice(), [Message::Edit(_)]),
        "with no dialog the note takes the key: {messages:?}"
    );
    send(&mut pothi, Message::NewNote);
    let mut ui = simulator(pothi.view());
    ui.simulate([named_key(key::Named::ArrowDown)]);
    assert_eq!(ui.into_messages().count(), 0);
}

/// A press of an arrow key, as `keyboard::listen` hands it to the app.
fn arrow(named: key::Named) -> Message {
    match named_key(named) {
        Event::Keyboard(event) => Message::Key(event),
        _ => unreachable!("named_key makes key events"),
    }
}

/// `notes()` plus `top.md`, opened in Pothi with `plan.md` open.
fn three_notes() -> (TempDir, Pothi) {
    let folder = notes();
    fs::write(folder.path().join("top.md"), "top").unwrap();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "plan");
    (folder, pothi)
}

fn open_note(pothi: &Pothi) -> Option<&str> {
    pothi.session.note().map(VaultPath::as_str)
}

#[test]
fn the_switcher_needs_a_vault_opens_with_ctrl_o_and_escape_closes_it() {
    let mut pothi = start(None);
    send(&mut pothi, Message::OpenSwitcher);
    assert!(pothi.switcher.is_none());

    let (_folder, mut pothi) = three_notes();
    let messages = click_button(pothi.header_buttons(), FIND_NOTE);
    assert!(
        matches!(messages.as_slice(), [Message::OpenSwitcher]),
        "{messages:?}"
    );
    send(&mut pothi, ctrl("o", key::Code::KeyO));
    assert!(pothi.switcher.is_some());
    let task = pothi.on_escape();
    drive(&mut pothi, task);
    assert!(pothi.switcher.is_none());
}

#[test]
fn enter_in_the_switcher_opens_the_best_match() {
    let (_folder, mut pothi) = three_notes();
    send(&mut pothi, Message::OpenSwitcher);
    send(
        &mut pothi,
        Message::Switcher(SwitcherEvent::Query("old".into())),
    );
    send(&mut pothi, Message::Switcher(SwitcherEvent::Submit));
    assert!(pothi.switcher.is_none());
    assert_eq!(open_note(&pothi), Some("projects/old.md"));
    // The open note needs nothing when picked again.
    send(&mut pothi, Message::OpenSwitcher);
    send(
        &mut pothi,
        Message::Switcher(SwitcherEvent::Query("old".into())),
    );
    send(&mut pothi, Message::Switcher(SwitcherEvent::Submit));
    assert_eq!(open_note(&pothi), Some("projects/old.md"));
}

#[test]
fn the_arrow_keys_move_the_switchers_selection_and_never_the_caret() {
    let (_folder, mut pothi) = three_notes();
    send(&mut pothi, arrow(key::Named::ArrowDown));
    send(&mut pothi, Message::OpenSwitcher);
    // With nothing typed: projects/old.md, then top.md (plan.md is open).
    for named in [
        key::Named::ArrowDown,
        key::Named::ArrowDown,
        key::Named::ArrowUp,
    ] {
        send(&mut pothi, arrow(named));
    }
    let mut ui = simulator(pothi.view());
    ui.simulate([named_key(key::Named::ArrowDown)]);
    assert_eq!(ui.into_messages().count(), 0);
    send(&mut pothi, Message::Switcher(SwitcherEvent::Submit));
    assert_eq!(open_note(&pothi), Some("top.md"));
}

#[test]
fn a_click_on_a_choice_opens_it() {
    let (_folder, mut pothi) = three_notes();
    send(&mut pothi, Message::OpenSwitcher);
    let mut ui = simulator(pothi.dialog().expect("the switcher shows"));
    assert!(text_at(&mut ui, "projects").is_some());
    let top = text_at(&mut ui, "top").expect("top is offered");
    press_at(&mut ui, top.center());
    let messages: Vec<_> = ui.into_messages().collect();
    // The switcher reports the press as its own before the choice takes it.
    assert!(
        matches!(
            messages.as_slice(),
            [
                Message::Switcher(SwitcherEvent::PressedInside),
                Message::Switcher(SwitcherEvent::Pick(1))
            ]
        ),
        "{messages:?}"
    );
    for message in messages {
        send(&mut pothi, message);
    }
    assert_eq!(open_note(&pothi), Some("top.md"));
}

#[test]
fn a_name_no_note_has_is_asked_for_with_the_working_folder() {
    let (_folder, mut pothi) = three_notes();
    select(&mut pothi, "projects");
    send(&mut pothi, Message::OpenSwitcher);
    send(
        &mut pothi,
        Message::Switcher(SwitcherEvent::Query("Fresh idea".into())),
    );
    assert!(dialog_shows(&pothi, "Create \u{2068}Fresh idea\u{2069}"));
    send(&mut pothi, Message::Switcher(SwitcherEvent::Submit));
    assert!(pothi.switcher.is_none());
    assert_eq!(form_purpose(&pothi), Some(&Purpose::NewNote));
    assert_eq!(pothi.form.as_ref().map(FileForm::name), Some("Fresh idea"));
    assert_eq!(form_folder(&pothi), "projects");
}

#[test]
fn with_no_choices_the_switcher_says_so_and_stays_open() {
    let (_folder, mut pothi) = three_notes();
    send(&mut pothi, Message::OpenSwitcher);
    send(
        &mut pothi,
        Message::Switcher(SwitcherEvent::Query("zzz/".into())),
    );
    assert!(dialog_shows(&pothi, "No note matches."));
    send(&mut pothi, Message::Switcher(SwitcherEvent::Submit));
    send(&mut pothi, Message::Switcher(SwitcherEvent::Pick(4)));
    assert!(pothi.switcher.is_some());
    assert_eq!(open_note(&pothi), Some("plan.md"));
}

/// The labels of the notes offered while a link is typed.
fn offered(pothi: &Pothi) -> Vec<String> {
    pothi
        .links
        .items(pothi.session.document())
        .iter()
        .map(|item| item.label.clone())
        .collect()
}

/// Types `text` one character at a time, as the editor sends it.
fn type_each(pothi: &mut Pothi, text: &str) {
    for character in text.chars() {
        type_text(pothi, &character.to_string());
    }
}

#[test]
fn a_note_is_found_by_its_alias_in_the_switcher_and_in_a_link() {
    let folder = notes();
    fs::write(
        folder.path().join("plan.md"),
        "---\naliases: [Road map]\n---\nplan",
    )
    .unwrap();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "projects");
    select(&mut pothi, "old");

    // The switcher shows the alias, with the note it names, and opens it.
    send(&mut pothi, Message::OpenSwitcher);
    send(
        &mut pothi,
        Message::Switcher(SwitcherEvent::Query("road".into())),
    );
    assert!(dialog_shows(&pothi, "Road map"));
    assert!(dialog_shows(&pothi, "plan"));
    send(&mut pothi, Message::Switcher(SwitcherEvent::Submit));
    assert_eq!(open_note(&pothi), Some("plan.md"));

    // A link typed by the alias names the note and shows the alias.
    select(&mut pothi, "old");
    type_each(&mut pothi, "See [[road");
    assert_eq!(
        pothi.links.offered(0),
        Some(&Offered::Alias(
            VaultPath::new("plan.md").unwrap(),
            "Road map".to_owned()
        ))
    );
    send(&mut pothi, Message::Suggestion(SuggestionEvent::Picked(0)));
    assert_eq!(pothi.session.document().text(), "See [[plan|Road map]]old");
}

#[test]
fn typing_a_link_offers_notes_and_a_pick_writes_the_shortest_link() {
    let folder = notes();
    fs::write(folder.path().join("plan.md"), "").unwrap();
    fs::write(folder.path().join("projects/plan.md"), "").unwrap();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "projects");
    select(&mut pothi, "old");
    type_each(&mut pothi, "See [[");
    // Nothing typed yet: every note but the open one, by path.
    assert_eq!(offered(&pothi), ["plan", "plan"]);
    type_each(&mut pothi, "pla");
    // projects/plan.md sits beside the open note, so its name alone reaches
    // it; the vault's top plan.md takes a path from the top's folder.
    let at_top = pothi.links.offered(0).cloned();
    assert_eq!(
        at_top,
        Some(Offered::Note(VaultPath::new("plan.md").unwrap()))
    );
    send(&mut pothi, Message::Suggestion(SuggestionEvent::Picked(0)));
    assert_eq!(pothi.session.document().text(), "See [[../plan]]old");
    assert_eq!(offered(&pothi), Vec::<String>::new());
}

#[test]
fn a_pick_of_a_uniquely_named_note_writes_its_name_alone() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "plan");
    type_each(&mut pothi, "[[ol");
    assert_eq!(offered(&pothi), ["old"]);
    send(&mut pothi, Message::Suggestion(SuggestionEvent::Picked(0)));
    assert_eq!(pothi.session.document().text(), "[[old]]plan");
}

#[test]
fn dismissed_suggestions_stay_away_and_another_note_shows_none() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "plan");
    type_each(&mut pothi, "[[o");
    assert_eq!(offered(&pothi), ["old"]);
    send(&mut pothi, Message::Suggestion(SuggestionEvent::Dismissed));
    type_each(&mut pothi, "l");
    assert_eq!(offered(&pothi), Vec::<String>::new());
    send(&mut pothi, Message::Edit(Action::Insert("]] [[o".into())));
    assert_eq!(offered(&pothi), ["old"]);
    // Opening another note leaves the suggestions behind with the old text.
    send(&mut pothi, Message::Save);
    select(&mut pothi, "projects");
    select(&mut pothi, "old");
    assert_eq!(offered(&pothi), Vec::<String>::new());
}

#[test]
fn a_pick_with_nothing_offered_there_changes_nothing() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "plan");
    send(&mut pothi, Message::Suggestion(SuggestionEvent::Picked(3)));
    assert_eq!(pothi.session.document().text(), "plan");
}

/// What `task` writes to the clipboard, run as the runtime would.
fn clipboard_writes(task: Task<Message>) -> Vec<String> {
    let Some(stream) = runtime::task::into_stream(task) else {
        return Vec::new();
    };
    executor::block_on(stream.collect::<Vec<_>>())
        .into_iter()
        .filter_map(|action| match action {
            runtime::Action::Clipboard(runtime::clipboard::Action::Write { contents, .. }) => {
                Some(contents)
            }
            _ => None,
        })
        .collect()
}

/// Right-clicks the entry named `name` and returns the task its menu's
/// `action` starts, without running it.
fn menu_task(pothi: &mut Pothi, name: &str, action: EntryAction) -> Task<Message> {
    let entry = entry_named(pothi, name);
    send(pothi, Message::EntryMenu(entry));
    pothi.update(Message::Entry(action))
}

#[test]
fn the_menu_copies_an_entrys_full_and_relative_paths() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "projects");
    let root = pothi.vault.as_ref().unwrap().root().to_path_buf();
    let task = menu_task(&mut pothi, "old", EntryAction::CopyFullPath);
    assert_eq!(
        clipboard_writes(task),
        [root.join("projects/old.md").to_string_lossy().into_owned()]
    );
    let task = menu_task(&mut pothi, "projects", EntryAction::CopyRelativePath);
    assert_eq!(clipboard_writes(task), ["projects"]);
}

#[test]
fn showing_an_entry_gone_from_disk_says_why_without_asking_the_desktop() {
    // Only entries that can't be handed over are tried: a test must never
    // open the real file manager.
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    fs::remove_file(folder.path().join("plan.md")).unwrap();
    let task = menu_task(&mut pothi, "plan", EntryAction::ShowInFolder);
    drive(&mut pothi, task);
    let error = pothi.session.error().unwrap_or_default().to_owned();
    assert!(
        error.starts_with("Couldn't open the containing folder"),
        "{error}"
    );
    send(&mut pothi, Message::DesktopAnswered(Ok(())));
    assert_eq!(pothi.session.error(), Some(error.as_str()));
}

#[cfg(unix)]
#[test]
fn a_link_in_place_of_an_entry_is_never_handed_to_the_desktop() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    fs::remove_file(folder.path().join("plan.md")).unwrap();
    std::os::unix::fs::symlink(
        folder.path().join("projects"),
        folder.path().join("plan.md"),
    )
    .unwrap();
    let task = menu_task(&mut pothi, "plan", EntryAction::ShowInFolder);
    drive(&mut pothi, task);
    assert_eq!(
        pothi.session.error(),
        Some("Couldn't open the containing folder: \u{2068}it is not a note or a folder\u{2069}")
    );
}

#[test]
fn without_a_vault_the_menu_copies_and_shows_nothing() {
    let mut pothi = start(None);
    pothi.menu_entry = Some(Entry {
        path: VaultPath::new("plan.md").unwrap(),
        kind: EntryKind::Note,
        modified: None,
    });
    for action in [EntryAction::CopyFullPath, EntryAction::ShowInFolder] {
        let task = pothi.update(Message::Entry(action));
        assert_eq!(clipboard_writes(task), Vec::<String>::new());
    }
}

/// A key press with `modifiers` held and no text, as the keyboard sends a
/// shortcut.
fn chord(key: Key, code: key::Code, modifiers: Modifiers) -> Message {
    Message::Key(keyboard::Event::KeyPressed {
        modified_key: key.clone(),
        key,
        physical_key: key::Physical::Code(code),
        location: keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    })
}

fn alt_left() -> Message {
    chord(
        Key::Named(key::Named::ArrowLeft),
        key::Code::ArrowLeft,
        Modifiers::ALT,
    )
}

fn alt_right() -> Message {
    chord(
        Key::Named(key::Named::ArrowRight),
        key::Code::ArrowRight,
        Modifiers::ALT,
    )
}

#[test]
fn back_and_forward_retrace_the_notes_by_button_and_by_key() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().join("plan.md")));
    assert!(click_button(pothi.header_buttons(), BACK).is_empty());
    select(&mut pothi, "projects");
    select(&mut pothi, "old");
    let messages = click_button(pothi.header_buttons(), BACK);
    assert!(
        matches!(messages.as_slice(), [Message::Go(Direction::Back)]),
        "{messages:?}"
    );
    assert!(click_button(pothi.header_buttons(), FORWARD).is_empty());
    send(&mut pothi, alt_left());
    assert_eq!(pothi.session.note().map(VaultPath::as_str), Some("plan.md"));
    let messages = click_button(pothi.header_buttons(), FORWARD);
    assert!(
        matches!(messages.as_slice(), [Message::Go(Direction::Forward)]),
        "{messages:?}"
    );
    send(&mut pothi, alt_right());
    assert_eq!(
        pothi.session.note().map(VaultPath::as_str),
        Some("projects/old.md")
    );
}

#[test]
fn the_mouse_side_buttons_go_back_and_forward() {
    let id = window::Id::unique();
    let pressed = |button| Event::Mouse(mouse::Event::ButtonPressed(button));
    assert!(matches!(
        mouse_navigation(pressed(mouse::Button::Back), event::Status::Ignored, id),
        Some(Message::Go(Direction::Back))
    ));
    assert!(matches!(
        mouse_navigation(pressed(mouse::Button::Forward), event::Status::Ignored, id),
        Some(Message::Go(Direction::Forward))
    ));
    assert!(mouse_navigation(pressed(mouse::Button::Left), event::Status::Ignored, id).is_none());
}

#[test]
fn a_note_deleted_by_another_program_leaves_the_way_back() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().join("plan.md")));
    select(&mut pothi, "projects");
    select(&mut pothi, "old");
    fs::remove_file(folder.path().join("plan.md")).unwrap();
    let task = pothi.rescan();
    drive(&mut pothi, task);
    assert!(!pothi.session.navigation().can_go(Direction::Back));
}

#[test]
fn shortcuts_follow_the_users_keymap() {
    let folder = notes();
    let mut config = Config::default();
    config
        .keymap
        .commands
        .insert("note.save".into(), vec!["Ctrl+Shift+S".into()]);
    config
        .keymap
        .commands
        .insert("context-panel.toggle".into(), vec!["Ctrl+Alt+C".into()]);
    let mut pothi = start_with(Some(folder.path().join("plan.md")), config, None);
    assert_eq!(pothi.session.error(), None);
    send(&mut pothi, Message::Edit(Action::Insert("x".into())));
    send(&mut pothi, ctrl_s());
    assert!(pothi.session.is_dirty(), "Ctrl+S is no longer bound");
    send(
        &mut pothi,
        chord(
            Key::Character("s".into()),
            key::Code::KeyS,
            Modifiers::CTRL | Modifiers::SHIFT,
        ),
    );
    assert!(!pothi.session.is_dirty());
    assert!(!pothi.core.show_context());
    send(
        &mut pothi,
        chord(
            Key::Character("c".into()),
            key::Code::KeyC,
            Modifiers::CTRL | Modifiers::ALT,
        ),
    );
    assert!(pothi.core.show_context());
}

#[test]
fn every_app_command_has_its_message() {
    let folder = notes();
    let pothi = start(Some(folder.path().to_path_buf()));
    let messages: Vec<String> = AppCommand::ALL
        .into_iter()
        .map(|command| format!("{:?}", pothi.message_for(command)))
        .collect();
    assert_eq!(
        messages,
        [
            "Save",
            "NewNote",
            "NewFolder",
            "ChooseFolder",
            "EncryptedVault(New)",
            "EncryptedVault(Lock)",
            "EncryptedVault(EncryptFolder)",
            "Import(ChooseFiles)",
            "Import(ChooseFolder)",
            "Export(ChooseForVault)",
            "OpenSwitcher",
            "ShowContext(true)",
            "Go(Back)",
            "Go(Forward)",
            "Window(ToggleFileTree)",
            "Window(ShowAbout(true))",
            "CloseRequested",
            "Window(ShowSettings(true))",
            "Search(Show { replaces: false })",
            "Search(Show { replaces: true })",
            "Search(Step(Next))",
            "Search(Step(Previous))",
            "VaultSearch(Show)",
            "VaultSearch(Replace(Show))",
            "Tab(CloseShown)",
            "Tab(Step(true))",
            "Tab(Step(false))",
            "Switcher(ShowCommands)",
            "Template(OpenToday)",
            "Template(Choose)",
            "Tab(ToggleSplit)",
            "Tab(FocusOther)",
            "Window(SortFileTree(AToZ))",
            "Window(SortFileTree(ZToA))",
            "Window(SortFileTree(NewestFirst))",
            "Window(SortFileTree(OldestFirst))",
        ]
    );
}

#[test]
fn tooltips_name_the_shortcut_that_runs_the_button() {
    let pothi = start(None);
    assert_eq!(
        pothi.hint("Back".into(), AppCommand::GoBack),
        "Back (Alt+Left)"
    );
    assert_eq!(
        pothi.hint("Open folder".into(), AppCommand::OpenVault),
        "Open folder"
    );
}

#[test]
fn settings_that_cant_be_used_are_reported_and_the_rest_apply() {
    let mut config = Config::default();
    config
        .keymap
        .commands
        .insert("no.such".into(), vec!["Ctrl+Q".into()]);
    let pothi = start_with(None, config, None);
    let error = pothi.session.error().expect("the problem shows");
    assert!(error.contains("no.such"), "{error}");
    assert_eq!(
        pothi.hint("Back".into(), AppCommand::GoBack),
        "Back (Alt+Left)"
    );

    let pothi = start_with(None, Config::default(), Some("config.toml: bad".into()));
    let error = pothi.session.error().expect("the problem shows");
    assert!(error.contains("config.toml: bad"), "{error}");
}

/// The file tree as libcosmic shows it, in a simulator.
fn tree(pothi: &Pothi) -> Simulator<'_, cosmic::Action<Message>, cosmic::Theme, cosmic::Renderer> {
    simulator(pothi.nav_bar())
}

/// The app messages a click on the file tree's row named `name` publishes.
fn click_row(pothi: &Pothi, name: &str) -> Vec<Message> {
    let mut ui = tree(pothi);
    let bounds = text_at(&mut ui, name).unwrap_or_else(|| panic!("{name} is listed"));
    press_at(&mut ui, bounds.center());
    ui.into_messages()
        .filter_map(|action| match action {
            cosmic::Action::App(message) => Some(message),
            _ => None,
        })
        .collect()
}

/// The name the file tree's header shows for the vault opened at `folder`.
fn vault_name(folder: &Path) -> String {
    let folder = folder.canonicalize().unwrap();
    folder.file_name().unwrap().to_string_lossy().into_owned()
}

#[test]
fn the_file_tree_is_headed_by_its_vaults_name_and_its_buttons() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    let name = vault_name(folder.path());
    assert!(text_at(&mut tree(&pothi), &name).is_some(), "{name}");

    let messages = click_button(pothi.tree_buttons(), 0);
    assert!(
        matches!(messages.as_slice(), [Message::NewNote]),
        "{messages:?}"
    );
    let messages = click_button(pothi.tree_buttons(), 1);
    assert!(
        matches!(messages.as_slice(), [Message::NewFolder]),
        "{messages:?}"
    );
    // With every folder closed there is nothing to close.
    assert!(click_button(pothi.tree_buttons(), 2).is_empty());
    select(&mut pothi, "projects");
    assert_eq!(listed(&pothi).len(), 3);
    let messages = click_button(pothi.tree_buttons(), 2);
    assert!(
        matches!(
            messages.as_slice(),
            [Message::Window(WindowEvent::CollapseFolders)]
        ),
        "{messages:?}"
    );
    send(&mut pothi, Message::Window(WindowEvent::CollapseFolders));
    assert_eq!(listed(&pothi), [("projects".into(), 0), ("plan".into(), 0)]);
    assert!(click_button(pothi.tree_buttons(), 2).is_empty());
}

#[test]
fn an_encrypted_vaults_name_follows_a_padlock() {
    let folder = notes();
    let plain = start(Some(folder.path().to_path_buf()));
    let name = vault_name(folder.path());
    let plain_name = text_at(&mut tree(&plain), &name).expect("the name shows");

    let (_home, folder, _key) = encrypted_notes();
    let encrypted = unlocked(&folder);
    let name = text_at(&mut tree(&encrypted), "private").expect("the name shows");
    assert!(name.x > plain_name.x + 16.0, "{name:?} and {plain_name:?}");
}

#[test]
fn an_empty_vault_says_how_to_start() {
    const HINT: &str = "No notes here yet. The New note button above starts one.";
    let folder = TempDir::new().unwrap();
    let empty = start(Some(folder.path().to_path_buf()));
    assert!(text_at(&mut tree(&empty), HINT).is_some());

    let folder = notes();
    let pothi = start(Some(folder.path().to_path_buf()));
    assert!(text_at(&mut tree(&pothi), HINT).is_none());
}

#[test]
fn the_file_tree_keeps_its_width_inside_the_window() {
    use cosmic::ApplicationExt as _;
    let folder = notes();
    let pothi = start(Some(folder.path().to_path_buf()));
    // libcosmic lays the tree out in a container that shrinks to its
    // content, where a widget that fills its row has no width of its own.
    let mut ui = simulator(pothi.view_main());
    let row = text_at(&mut ui, "plan").expect("the row shows in the window");
    assert!(row.width > 150.0, "{row:?}");
    let name = text_at(&mut ui, &vault_name(folder.path())).expect("the vault's name shows");
    assert!(name.width > 100.0, "{name:?}");
}

#[test]
fn a_click_on_a_row_opens_its_note_or_its_folder() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    let messages = click_row(&pothi, "plan");
    assert!(matches!(
        &messages[..],
        [Message::TreeDrag(TreeDrag::Pressed(pressed)), Message::EntryClicked(clicked)]
            if pressed.as_str() == "plan.md" && clicked.path.as_str() == "plan.md"
    ));
    for message in messages {
        send(&mut pothi, message);
    }
    assert_eq!(pothi.session.note().map(VaultPath::as_str), Some("plan.md"));
    // A folder can't be linked, so pressing it starts no drag.
    let messages = click_row(&pothi, "projects");
    assert!(matches!(
        &messages[..],
        [Message::EntryClicked(clicked)] if clicked.path.as_str() == "projects"
    ));
    for message in messages {
        send(&mut pothi, message);
    }
    assert_eq!(
        listed(&pothi),
        [
            ("projects".into(), 0),
            ("old".into(), 1),
            ("plan".into(), 0)
        ]
    );
    assert_eq!(highlighted(&pothi), Some("projects"));
}

#[test]
fn without_a_vault_the_tree_shows_nothing() {
    let pothi = start(None);
    let mut ui = tree(&pothi);
    assert!(text_at(&mut ui, "plan").is_none());
}

/// Presses the note at `note` in the file tree and moves the pointer far
/// enough to drag it.
fn drag(pothi: &mut Pothi, note: &str) {
    send(
        pothi,
        Message::TreeDrag(TreeDrag::Pressed(VaultPath::new(note).unwrap())),
    );
    send(pothi, Message::TreeDrag(TreeDrag::Moved(10.0, 10.0)));
    send(
        pothi,
        Message::TreeDrag(TreeDrag::Moved(10.0, 10.0 + crate::file_drag::THRESHOLD)),
    );
}

#[test]
fn a_note_dragged_into_the_open_note_is_linked_where_it_lands() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().join("plan.md")));
    drag(&mut pothi, "projects/old.md");
    send(
        &mut pothi,
        Message::TreeDrag(TreeDrag::Dropped(Position::new(0, 4))),
    );
    assert_eq!(pothi.session.document().text(), "plan[[old]]");
    assert!(pothi.file_drag.is_none());
    assert_eq!(pothi.title, "*\u{2068}plan\u{2069} - Pothi");
    // The release that ended the drop changes nothing more.
    send(&mut pothi, Message::TreeDrag(TreeDrag::Released));
    assert_eq!(pothi.session.document().text(), "plan[[old]]");
}

#[test]
fn an_image_dragged_into_the_open_note_is_embedded_and_shown() {
    let folder = notes();
    fs::write(folder.path().join("shot.png"), png(4)).unwrap();
    let mut pothi = start(Some(folder.path().join("plan.md")));
    // A press on an image's row starts watching for a drag, as on a note's.
    let messages = click_row(&pothi, "shot.png");
    assert!(
        matches!(
            &messages[..],
            [Message::TreeDrag(TreeDrag::Pressed(pressed)), Message::EntryClicked(_)]
                if pressed.as_str() == "shot.png"
        ),
        "{messages:?}"
    );
    drag(&mut pothi, "shot.png");
    send(
        &mut pothi,
        Message::TreeDrag(TreeDrag::Dropped(Position::new(0, 4))),
    );
    assert_eq!(pothi.session.document().text(), "plan![[shot.png]]");
    assert_eq!(embeds_shown(&pothi), ["4x1"]);
}

#[test]
fn the_open_notes_editor_takes_the_drop_only_while_a_note_is_dragged() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().join("plan.md")));
    let release = |pothi: &Pothi| {
        let mut ui = simulator(pothi.view());
        // In the note, under the strip of tabs.
        ui.point_at(Point::new(700.0, 200.0));
        ui.simulate([Event::Mouse(mouse::Event::ButtonReleased(
            mouse::Button::Left,
        ))]);
        ui.into_messages().collect::<Vec<_>>()
    };
    send(
        &mut pothi,
        Message::TreeDrag(TreeDrag::Pressed(VaultPath::new("plan.md").unwrap())),
    );
    assert!(release(&pothi).is_empty(), "a press is not yet a drag");
    drag(&mut pothi, "projects/old.md");
    assert!(matches!(
        &release(&pothi)[..],
        [Message::TreeDrag(TreeDrag::Dropped(_))]
    ));
}

#[test]
fn a_press_that_hardly_moves_stays_a_click() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().join("plan.md")));
    send(
        &mut pothi,
        Message::TreeDrag(TreeDrag::Pressed(
            VaultPath::new("projects/old.md").unwrap(),
        )),
    );
    send(&mut pothi, Message::TreeDrag(TreeDrag::Moved(10.0, 10.0)));
    send(&mut pothi, Message::TreeDrag(TreeDrag::Moved(12.0, 12.0)));
    send(
        &mut pothi,
        Message::TreeDrag(TreeDrag::Dropped(Position::new(0, 0))),
    );
    assert_eq!(pothi.session.document().text(), "plan");
    select(&mut pothi, "projects");
    select(&mut pothi, "old");
    assert_eq!(
        pothi.session.note().map(VaultPath::as_str),
        Some("projects/old.md")
    );
}

#[test]
fn a_drag_let_go_on_its_own_row_opens_nothing() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().join("plan.md")));
    select(&mut pothi, "projects");
    drag(&mut pothi, "projects/old.md");
    let old = entry_named(&pothi, "old");
    send(&mut pothi, Message::EntryClicked(old));
    assert_eq!(pothi.session.note().map(VaultPath::as_str), Some("plan.md"));
    assert!(pothi.file_drag.is_none());
}

#[test]
fn escape_or_letting_go_elsewhere_ends_a_drag_without_linking() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().join("plan.md")));
    drag(&mut pothi, "projects/old.md");
    let task = pothi.on_escape();
    drive(&mut pothi, task);
    assert!(pothi.file_drag.is_none());
    drag(&mut pothi, "projects/old.md");
    send(&mut pothi, Message::TreeDrag(TreeDrag::Released));
    assert!(pothi.file_drag.is_none());
    send(
        &mut pothi,
        Message::TreeDrag(TreeDrag::Dropped(Position::new(0, 0))),
    );
    assert_eq!(pothi.session.document().text(), "plan");
}

#[test]
fn a_note_dropped_with_no_note_open_links_nothing() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    drag(&mut pothi, "plan.md");
    send(
        &mut pothi,
        Message::TreeDrag(TreeDrag::Dropped(Position::new(0, 0))),
    );
    assert_eq!(pothi.session.document().text(), WELCOME);
}

#[test]
fn the_pointer_is_followed_and_the_release_reported_while_a_note_is_pressed() {
    let at = Point::new(3.0, 4.0);
    assert!(matches!(
        file_drag_pointer(
            Event::Mouse(mouse::Event::CursorMoved { position: at }),
            event::Status::Ignored,
            window::Id::NONE
        ),
        Some(Message::TreeDrag(TreeDrag::Moved(3.0, 4.0)))
    ));
    assert!(matches!(
        file_drag_pointer(
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            event::Status::Captured,
            window::Id::NONE
        ),
        Some(Message::TreeDrag(TreeDrag::Released))
    ));
    assert!(
        file_drag_pointer(
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            event::Status::Ignored,
            window::Id::NONE
        )
        .is_none()
    );
}

#[test]
fn a_right_click_on_a_row_opens_the_menu_for_that_entry() {
    let folder = notes();
    let pothi = start(Some(folder.path().to_path_buf()));
    let mut ui = tree(&pothi);
    let bounds = text_at(&mut ui, "plan").expect("plan is listed");
    ui.point_at(bounds.center());
    ui.simulate([
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right)),
    ]);
    let opened: Vec<_> = ui
        .into_messages()
        .filter_map(|action| match action {
            cosmic::Action::App(Message::EntryMenu(entry)) => Some(entry.path),
            _ => None,
        })
        .collect();
    assert_eq!(opened, [VaultPath::new("plan.md").unwrap()]);
}

#[test]
fn a_drop_without_a_press_links_nothing() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().join("plan.md")));
    send(
        &mut pothi,
        Message::TreeDrag(TreeDrag::Dropped(Position::new(0, 0))),
    );
    assert_eq!(pothi.session.document().text(), "plan");
}

/// How far below the top of the tree's list the row named `name` lies, as
/// the list reports the pointer over it.
fn row_offset(pothi: &Pothi, name: &str) -> f32 {
    let rows = pothi.explorer.visible().map(|entry| entry.path.stem());
    let index = rows
        .into_iter()
        .position(|stem| stem == name)
        .unwrap_or_else(|| panic!("{name} is listed"));
    let index = u16::try_from(index).unwrap();
    f32::from(index) * (ROW_HEIGHT + 4.0) + ROW_HEIGHT / 2.0
}

#[test]
fn a_file_let_go_over_a_folder_moves_there_and_links_follow() {
    let folder = notes();
    fs::write(folder.path().join("a.md"), "see [[projects/old]]").unwrap();
    let mut pothi = start(Some(folder.path().join("plan.md")));
    drag(&mut pothi, "plan.md");
    let over_projects = row_offset(&pothi, "projects");
    send(
        &mut pothi,
        Message::TreeDrag(TreeDrag::OverRows(over_projects)),
    );
    send(&mut pothi, Message::TreeDrag(TreeDrag::Released));
    assert!(pothi.file_drag.is_none());
    assert!(folder.path().join("projects/plan.md").is_file());
    assert!(!folder.path().join("plan.md").exists());
    assert_eq!(
        pothi.session.note().map(VaultPath::as_str),
        Some("projects/plan.md"),
        "the open note is followed to its new folder"
    );

    // Under the rows is the vault's top level; a link written with the
    // folder is pointed at the note's new place.
    select(&mut pothi, "projects");
    drag(&mut pothi, "projects/old.md");
    send(&mut pothi, Message::TreeDrag(TreeDrag::OverRows(10_000.0)));
    send(&mut pothi, Message::TreeDrag(TreeDrag::Released));
    assert!(folder.path().join("old.md").is_file());
    assert!(!folder.path().join("projects/old.md").exists());
    assert_eq!(
        fs::read_to_string(folder.path().join("a.md")).unwrap(),
        "see [[old]]"
    );
    assert_eq!(pothi.session.error(), None);
}

#[test]
fn a_file_let_go_on_a_file_row_goes_to_that_files_folder() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "projects");
    drag(&mut pothi, "plan.md");
    let over_old = row_offset(&pothi, "old");
    send(&mut pothi, Message::TreeDrag(TreeDrag::OverRows(over_old)));
    send(&mut pothi, Message::TreeDrag(TreeDrag::Released));
    assert!(folder.path().join("projects/plan.md").is_file());
}

#[test]
fn a_file_let_go_away_from_the_tree_or_on_a_taken_name_stays() {
    let folder = notes();
    fs::write(folder.path().join("projects/plan.md"), "other").unwrap();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    let over_projects = row_offset(&pothi, "projects");

    drag(&mut pothi, "plan.md");
    send(
        &mut pothi,
        Message::TreeDrag(TreeDrag::OverRows(over_projects)),
    );
    send(&mut pothi, Message::TreeDrag(TreeDrag::LeftTree));
    send(&mut pothi, Message::TreeDrag(TreeDrag::Released));
    assert!(folder.path().join("plan.md").is_file());
    assert_eq!(pothi.session.error(), None);

    drag(&mut pothi, "plan.md");
    send(
        &mut pothi,
        Message::TreeDrag(TreeDrag::OverRows(over_projects)),
    );
    send(&mut pothi, Message::TreeDrag(TreeDrag::Released));
    assert_eq!(
        fs::read_to_string(folder.path().join("plan.md")).unwrap(),
        "plan"
    );
    assert_eq!(
        fs::read_to_string(folder.path().join("projects/plan.md")).unwrap(),
        "other"
    );
    assert_eq!(
        pothi.session.error(),
        Some(
            "\u{2068}projects\u{2069} already has something named \
             \u{2068}plan.md\u{2069}, so it was not moved."
        )
    );

    // The pointer over the tree without a press, or after the release,
    // changes nothing.
    send(
        &mut pothi,
        Message::TreeDrag(TreeDrag::OverRows(over_projects)),
    );
    send(&mut pothi, Message::TreeDrag(TreeDrag::LeftTree));
    assert!(pothi.file_drag.is_none());
}

/// The tree drag steps the tree publishes for `events`, with the pointer
/// put at `point` first.
fn tree_drag_steps(pothi: &Pothi, point: Point, events: Vec<Event>) -> Vec<TreeDrag> {
    let mut ui = tree(pothi);
    ui.point_at(point);
    ui.simulate(events);
    ui.into_messages()
        .filter_map(|action| match action {
            cosmic::Action::App(Message::TreeDrag(step)) => Some(step),
            _ => None,
        })
        .collect()
}

#[test]
fn the_tree_tells_where_the_pointer_is_over_it_only_while_a_file_is_pressed() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    let row = {
        let mut ui = tree(&pothi);
        text_at(&mut ui, "plan").expect("plan is listed").center()
    };
    let moved = |position| Event::Mouse(mouse::Event::CursorMoved { position });
    assert!(tree_drag_steps(&pothi, row, vec![moved(row)]).is_empty());

    send(
        &mut pothi,
        Message::TreeDrag(TreeDrag::Pressed(VaultPath::new("plan.md").unwrap())),
    );
    let steps = tree_drag_steps(&pothi, row, vec![moved(row)]);
    let [TreeDrag::OverRows(offset)] = steps.as_slice() else {
        panic!("one place over the rows, got {steps:?}");
    };
    assert_eq!(
        pothi
            .explorer
            .entry_at(*offset, ROW_HEIGHT + 4.0)
            .map(|entry| entry.path.as_str()),
        Some("plan.md"),
        "the place reported is on the row under the pointer"
    );
}

#[test]
fn the_tree_tells_when_the_pointer_leaves_it() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    send(
        &mut pothi,
        Message::TreeDrag(TreeDrag::Pressed(VaultPath::new("plan.md").unwrap())),
    );
    let inside = Point::new(40.0, 40.0);
    let mut ui = tree(&pothi);
    ui.point_at(inside);
    ui.simulate([Event::Mouse(mouse::Event::CursorMoved { position: inside })]);
    let outside = Point::new(900.0, 40.0);
    ui.point_at(outside);
    ui.simulate([Event::Mouse(mouse::Event::CursorMoved {
        position: outside,
    })]);
    let steps: Vec<_> = ui
        .into_messages()
        .filter_map(|action| match action {
            cosmic::Action::App(Message::TreeDrag(step)) => Some(step),
            _ => None,
        })
        .collect();
    assert!(
        matches!(steps.last(), Some(TreeDrag::LeftTree)),
        "leaving is the last step told, got {steps:?}"
    );
    // The window's edge is told by the pointer listener.
    assert!(matches!(
        file_drag_pointer(
            Event::Mouse(mouse::Event::CursorLeft),
            event::Status::Ignored,
            window::Id::unique()
        ),
        Some(Message::TreeDrag(TreeDrag::LeftTree))
    ));
}

#[test]
fn a_dragged_file_shows_beside_the_pointer_and_shades_the_folder_it_would_move_into() {
    let folder = notes();
    let images = TempDir::new().unwrap();
    let plain = images.path().join("plain");
    let held = images.path().join("held");
    let mut pothi = start(Some(folder.path().to_path_buf()));
    assert!(
        tree_matches(&pothi, &plain, None),
        "the first render is kept"
    );
    send(
        &mut pothi,
        Message::TreeDrag(TreeDrag::Pressed(VaultPath::new("plan.md").unwrap())),
    );
    send(&mut pothi, Message::TreeDrag(TreeDrag::Moved(10.0, 10.0)));
    assert!(
        tree_matches(&pothi, &plain, None),
        "a press alone shows nothing"
    );
    drag(&mut pothi, "plan.md");
    assert!(
        !tree_matches(&pothi, &plain, None),
        "the dragged file's name shows beside the pointer"
    );
    assert!(tree_matches(&pothi, &held, None));
    let over_projects = row_offset(&pothi, "projects");
    send(
        &mut pothi,
        Message::TreeDrag(TreeDrag::OverRows(over_projects)),
    );
    assert!(
        !tree_matches(&pothi, &held, None),
        "the folder under the pointer is shaded"
    );
    send(&mut pothi, Message::TreeDrag(TreeDrag::LeftTree));
    send(&mut pothi, Message::TreeDrag(TreeDrag::Released));
    assert!(
        tree_matches(&pothi, &plain, None),
        "letting go takes the name away"
    );
}

/// How many sources Pothi's subscription is built from.
fn subscription_sources(pothi: &Pothi) -> usize {
    iced_test::futures::subscription::into_recipes(pothi.subscription()).len()
}

#[test]
fn the_pointer_is_listened_to_only_while_a_note_is_pressed() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().join("plan.md")));
    let resting = subscription_sources(&pothi);
    send(
        &mut pothi,
        Message::TreeDrag(TreeDrag::Pressed(VaultPath::new("plan.md").unwrap())),
    );
    assert_eq!(subscription_sources(&pothi), resting + 1);
    send(&mut pothi, Message::TreeDrag(TreeDrag::Released));
    assert_eq!(subscription_sources(&pothi), resting);
}

/// The file tree rendered to `path`, with the pointer at `pointer` when
/// given; returns whether it matches what was rendered there before (the
/// first render is written, and matches).
fn tree_matches(pothi: &Pothi, path: &Path, pointer: Option<Point>) -> bool {
    let mut ui = tree(pothi);
    if let Some(point) = pointer {
        ui.point_at(point);
        ui.simulate([Event::Mouse(mouse::Event::CursorMoved { position: point })]);
    }
    ui.snapshot(&cosmic::Theme::dark())
        .expect("the tree renders")
        .matches_image(path)
        .expect("the snapshot is compared")
}

#[test]
fn the_highlighted_and_the_hovered_rows_are_shaded() {
    let folder = notes();
    let images = TempDir::new().unwrap();
    let plain = images.path().join("plain");
    let mut pothi = start(Some(folder.path().to_path_buf()));
    assert!(
        tree_matches(&pothi, &plain, None),
        "the first render is kept"
    );
    let row = {
        let mut ui = tree(&pothi);
        text_at(&mut ui, "plan").expect("plan is listed").center()
    };
    assert!(
        !tree_matches(&pothi, &plain, Some(row)),
        "the hovered row is shaded"
    );
    select(&mut pothi, "plan");
    assert!(
        !tree_matches(&pothi, &plain, None),
        "the open note's row is shaded"
    );
}

#[test]
fn with_a_window_the_rows_menus_belong_to_it() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    pothi.core.set_main_window_id(Some(window::Id::unique()));
    let mut ui = tree(&pothi);
    assert!(text_at(&mut ui, "plan").is_some());
}

#[test]
fn a_press_outside_the_switcher_closes_it_and_one_inside_keeps_it() {
    let (_folder, mut pothi) = three_notes();
    send(&mut pothi, Message::OpenSwitcher);
    // The switcher reports a press on it before the window's listener does.
    send(&mut pothi, Message::Switcher(SwitcherEvent::PressedInside));
    send(&mut pothi, Message::Switcher(SwitcherEvent::Pressed));
    assert!(pothi.switcher.is_some());
    send(&mut pothi, Message::Switcher(SwitcherEvent::Pressed));
    assert!(pothi.switcher.is_none());
    // With the switcher closed, presses change nothing.
    send(&mut pothi, Message::Switcher(SwitcherEvent::PressedInside));
    send(&mut pothi, Message::Switcher(SwitcherEvent::Pressed));
    assert!(pothi.switcher.is_none());
}

#[test]
fn the_switcher_reports_a_press_inside_it() {
    let (_folder, mut pothi) = three_notes();
    send(&mut pothi, Message::OpenSwitcher);
    send(
        &mut pothi,
        Message::Switcher(SwitcherEvent::Query("zzz/".into())),
    );
    let mut ui = simulator(pothi.dialog().expect("the switcher shows"));
    let bounds = text_at(&mut ui, "No note matches.").expect("the message shows");
    press_at(&mut ui, bounds.center());
    let messages: Vec<Message> = ui.into_messages().collect();
    assert!(
        matches!(
            messages.as_slice(),
            [Message::Switcher(SwitcherEvent::PressedInside)]
        ),
        "{messages:?}"
    );
}

#[test]
fn presses_are_watched_only_while_the_switcher_shows() {
    let (_folder, mut pothi) = three_notes();
    let resting = subscription_sources(&pothi);
    send(&mut pothi, Message::OpenSwitcher);
    assert_eq!(subscription_sources(&pothi), resting + 1);
    let task = pothi.on_escape();
    drive(&mut pothi, task);
    assert_eq!(subscription_sources(&pothi), resting);
}

#[test]
fn every_press_and_touch_is_reported_and_nothing_else() {
    let id = window::Id::unique();
    let position = Point::new(1.0, 1.0);
    for event in [
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
        Event::Touch(cosmic::iced::touch::Event::FingerPressed {
            id: cosmic::iced::touch::Finger(0),
            position,
        }),
    ] {
        assert!(matches!(
            pointer_press(event, event::Status::Captured, id),
            Some(Message::Switcher(SwitcherEvent::Pressed))
        ));
    }
    for event in [
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        Event::Mouse(mouse::Event::CursorMoved { position }),
    ] {
        assert!(pointer_press(event, event::Status::Ignored, id).is_none());
    }
}

/// The place of `note` (if any) in the vault in `folder`.
/// How this system words a file that is not there.
fn no_such_file() -> String {
    std::io::Error::from_raw_os_error(2).to_string()
}

/// A path outside any vault as this system shows it, from one written with
/// `/` between its parts.
fn shown_path(path: &str) -> String {
    path.replace('/', std::path::MAIN_SEPARATOR_STR)
}

fn place_in(folder: &Path, note: Option<&str>) -> LastPlace {
    LastPlace {
        // As the state file holds it: with links resolved, which is also
        // the long name of a folder Windows or macOS names in two ways.
        vault: fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf()),
        note: note.map(|note| VaultPath::new(note).unwrap()),
        tabs: Vec::new(),
    }
}

#[test]
fn the_last_runs_tabs_come_back_with_the_note_that_showed() {
    let folder = notes();
    fs::write(folder.path().join("top.md"), "top").unwrap();
    let tab = |note: &str| VaultPath::new(note).unwrap();
    let place = LastPlace {
        // One of them is gone since, and one is no note.
        tabs: vec![
            tab("top.md"),
            tab("gone.md"),
            tab("projects"),
            tab("projects/old.md"),
            tab("plan.md"),
        ],
        ..place_in(folder.path(), Some("projects/old.md"))
    };
    let mut pothi = start_remembering(None, Some(place), None);
    assert_eq!(open_note(&pothi), Some("projects/old.md"));
    let tabs: Vec<&str> = pothi.session.tabs().iter().map(VaultPath::as_str).collect();
    assert_eq!(tabs, ["top.md", "projects/old.md", "plan.md"]);
    // A tab that was not read yet shows its note when pressed.
    send(&mut pothi, Message::OpenNote(tab("top.md")));
    assert_eq!(pothi.session.document().text(), "top");
    assert_eq!(pothi.session.tabs().len(), 3);
}

#[test]
fn the_last_place_reopens_with_its_note() {
    let folder = notes();
    let place = place_in(folder.path(), Some("projects/old.md"));
    let pothi = start_remembering(None, Some(place), None);
    assert!(pothi.vault.is_some());
    assert_eq!(open_note(&pothi), Some("projects/old.md"));
    assert_eq!(pothi.session.error(), None);
}

#[test]
fn a_gone_note_leaves_the_vault_open_without_a_word() {
    let folder = notes();
    let place = place_in(folder.path(), Some("gone.md"));
    let pothi = start_remembering(None, Some(place), None);
    assert!(pothi.vault.is_some());
    assert_eq!(open_note(&pothi), None);
    assert_eq!(pothi.session.error(), None);
}

#[test]
fn a_gone_vault_is_reported_and_the_welcome_note_stays() {
    let folder = notes();
    let gone = no_such_file();
    for (vault, reason) in [
        (folder.path().join("unplugged"), gone.as_str()),
        (folder.path().join("plan.md"), "is not a folder"),
    ] {
        let place = place_in(&vault, None);
        let pothi = start_remembering(None, Some(place), None);
        assert!(pothi.vault.is_none());
        let error = pothi.session.error().expect("the problem is reported");
        assert!(error.contains("couldn't be reopened"), "{error}");
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn a_folder_on_the_command_line_wins_over_the_last_place() {
    let remembered = notes();
    let named = TempDir::new().unwrap();
    fs::write(named.path().join("named.md"), "named").unwrap();
    let place = place_in(remembered.path(), Some("plan.md"));
    let pothi = start_remembering(Some(named.path().to_path_buf()), Some(place), None);
    assert_eq!(listed(&pothi), [("named".into(), 0)]);
    assert_eq!(open_note(&pothi), None);
}

#[test]
fn the_open_vault_and_note_are_remembered_as_they_change() {
    let folder = notes();
    let state = TempDir::new().unwrap();
    let file = state.path().join("pothi/state.toml");
    // Nothing is remembered while no vault is open.
    start_remembering(None, None, Some(file.clone()));
    assert!(!file.exists());

    let mut pothi = start_remembering(Some(folder.path().to_path_buf()), None, Some(file.clone()));
    let root = pothi.vault.as_ref().unwrap().root().to_path_buf();
    assert_eq!(state_file::load(&file), Some(place_in(&root, None)));
    select(&mut pothi, "plan");
    let plan = VaultPath::new("plan.md").unwrap();
    let with_its_tab = LastPlace {
        tabs: vec![plan.clone()],
        ..place_in(&root, Some("plan.md"))
    };
    assert_eq!(state_file::load(&file), Some(with_its_tab));
    // The same place is not written again.
    fs::remove_file(&file).unwrap();
    send(&mut pothi, Message::Dismiss(Notice::Error));
    assert!(!file.exists());
    // A tab closed is a change of place.
    send(&mut pothi, Message::Tab(TabEvent::Close(plan)));
    assert_eq!(state_file::load(&file), Some(place_in(&root, None)));
}

#[test]
fn a_place_that_cant_be_remembered_bothers_no_one() {
    let folder = notes();
    let state = TempDir::new().unwrap();
    // A folder in the file's place makes every save fail.
    let file = state.path().join("state.toml");
    fs::create_dir(&file).unwrap();
    fs::write(file.join("inside"), "").unwrap();
    let pothi = start_remembering(Some(folder.path().to_path_buf()), None, Some(file));
    assert!(pothi.vault.is_some());
    assert_eq!(pothi.session.error(), None);
}

#[test]
fn the_status_bar_shows_a_save_on_its_way() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().join("plan.md")));
    type_text(&mut pothi, "my ");
    // The save is asked for but not yet carried out.
    assert!(pothi.session.save().is_some());
    assert!(footer_shows(&pothi, "Saving"));
}

#[test]
fn the_new_folder_dialog_says_what_it_makes() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    send(&mut pothi, Message::NewFolder);
    assert!(dialog_shows(&pothi, "New folder"));
}

#[test]
fn the_runtime_reaches_the_apps_own_core() {
    let mut pothi = start(None);
    pothi.core_mut().set_show_context(true);
    assert!(pothi.core().show_context());
    assert!(pothi.core.show_context());
}

/// Puts a version of `plan.md` holding `text` into the vault at `folder`,
/// kept at 10:05 UTC on 2024-10-04.
fn plant_plan_version(folder: &TempDir, text: &str) {
    let versions = folder.path().join(".pothi/versions/plan.md");
    fs::create_dir_all(&versions).unwrap();
    fs::write(versions.join("2024-10-04T10-05-00.000Z.md"), text).unwrap();
}

/// How the version planted by [`plant_plan_version`] is named in India's
/// time zone; Fluent sets each argument apart with isolation marks.
const PLANTED_LABEL: &str = "\u{2068}2024-10-04\u{2069}, \u{2068}15:35\u{2069}";

/// Pothi on `folder` with `plan.md` open, the Context panel showing, and
/// versions dated in India's time zone.
fn with_versions_shown(folder: &TempDir) -> Pothi {
    let mut pothi = start(Some(folder.path().to_path_buf()));
    pothi.time_zone = TimeZone::fixed(jiff::tz::Offset::from_seconds(5 * 3600 + 1800).unwrap());
    select(&mut pothi, "plan");
    send(&mut pothi, Message::ShowContext(true));
    pothi
}

/// Clicks the text `wanted` in the Context panel and sends what the click
/// published.
fn click_in_panel(pothi: &mut Pothi, wanted: &str) {
    let mut ui = simulator(pothi.context_panel());
    let place = text_at(&mut ui, wanted).unwrap_or_else(|| panic!("{wanted} is shown"));
    press_at(&mut ui, place.center());
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(!messages.is_empty(), "a click on {wanted} does something");
    for message in messages {
        send(pothi, message);
    }
}

#[test]
fn the_context_panel_lists_versions_and_restores_one() {
    let folder = notes();
    plant_plan_version(&folder, "old plan\nkept");
    let mut pothi = with_versions_shown(&folder);
    click_in_panel(&mut pothi, PLANTED_LABEL);
    let mut ui = simulator(pothi.context_panel());
    let heading = format!("Version from \u{2068}{PLANTED_LABEL}\u{2069}");
    for line in [
        heading.as_str(),
        "Restoring it brings back \u{2068}\u{2068}2\u{2069} lines\u{2069} and removes \u{2068}\u{2068}1\u{2069} line\u{2069}.",
        "- plan",
        "+ old plan",
        "+ kept",
        "Restore this version",
    ] {
        assert!(text_at(&mut ui, line).is_some(), "{line} is shown");
    }
    drop(ui);
    click_in_panel(&mut pothi, "Restore this version");
    assert_eq!(
        fs::read_to_string(folder.path().join("plan.md")).unwrap(),
        "old plan\nkept"
    );
    assert_eq!(pothi.session.document().text(), "old plan\nkept");
    // The text the restore replaced is a version too, and the panel is back
    // on the list.
    assert_eq!(pothi.history.opened(), None);
    assert_eq!(pothi.history.versions().len(), 2);
}

#[test]
fn an_opened_version_goes_back_to_the_list_and_says_when_it_matches() {
    let folder = notes();
    plant_plan_version(&folder, "plan");
    let mut pothi = with_versions_shown(&folder);
    click_in_panel(&mut pothi, PLANTED_LABEL);
    let mut ui = simulator(pothi.context_panel());
    assert!(text_at(&mut ui, "This version is the same as the note now.").is_some());
    assert!(text_at(&mut ui, "Restore this version").is_none());
    drop(ui);
    click_in_panel(&mut pothi, "All versions");
    assert_eq!(pothi.history.opened(), None);
    // Restoring with nothing restorable changes nothing.
    send(&mut pothi, Message::History(HistoryEvent::Restore));
    assert_eq!(pothi.session.document().text(), "plan");
}

#[test]
fn the_versions_section_tells_when_there_are_none_or_they_cant_be_read() {
    let folder = notes();
    let mut pothi = with_versions_shown(&folder);
    let mut ui = simulator(pothi.context_panel());
    assert!(text_at(&mut ui, "Versions").is_some());
    assert!(
        text_at(
            &mut ui,
            "No earlier versions yet. Pothi keeps one when you start editing after a pause."
        )
        .is_some()
    );
    drop(ui);
    fs::write(folder.path().join(".pothi"), "in the way").unwrap();
    send(&mut pothi, Message::ShowContext(true));
    assert!(pothi.history.failure().is_some());
    let mut ui = simulator(pothi.context_panel());
    let failed = ui.find(|candidate: Candidate<'_>| match candidate {
        Candidate::Text { content, .. } if content.starts_with("Versions couldn't be read") => {
            Some(())
        }
        _ => None,
    });
    assert!(failed.is_ok());
}

#[test]
fn versions_follow_saves_while_the_panel_shows_and_rest_while_it_hides() {
    let folder = notes();
    let mut pothi = with_versions_shown(&folder);
    type_text(&mut pothi, "!");
    send(&mut pothi, ctrl_s());
    assert_eq!(pothi.history.versions().len(), 1);
    send(&mut pothi, Message::ShowContext(false));
    pothi
        .vault
        .as_ref()
        .unwrap()
        .keep_version(&VaultPath::new("plan.md").unwrap(), "more")
        .unwrap();
    type_text(&mut pothi, "?");
    send(&mut pothi, ctrl_s());
    assert_eq!(pothi.history.versions().len(), 1);
    send(&mut pothi, Message::ShowContext(true));
    assert_eq!(pothi.history.versions().len(), 2);
}

#[test]
fn a_version_that_cant_be_read_says_so() {
    let folder = notes();
    plant_plan_version(&folder, "old");
    let mut pothi = with_versions_shown(&folder);
    fs::remove_dir_all(folder.path().join(".pothi")).unwrap();
    click_in_panel(&mut pothi, PLANTED_LABEL);
    let mut ui = simulator(pothi.context_panel());
    let failed = ui.find(|candidate: Candidate<'_>| match candidate {
        Candidate::Text { content, .. } if content.starts_with("This version couldn't be read") => {
            Some(())
        }
        _ => None,
    });
    assert!(failed.is_ok());
}

#[test]
fn opening_another_vault_forgets_the_versions_shown() {
    let folder = notes();
    plant_plan_version(&folder, "old");
    let mut pothi = with_versions_shown(&folder);
    assert_eq!(pothi.history.versions().len(), 1);
    let other = notes();
    send(
        &mut pothi,
        Message::FolderChosen(Some(other.path().to_path_buf())),
    );
    assert_eq!(pothi.history.versions(), []);
}

#[test]
fn comparisons_show_context_counts_and_tinted_changes() {
    let now = "a\nb\nc\nd\ne\nf\ng\nh";
    let version = "a\nb\nc\nd\nE\nf\ng\nh";
    let comparison = Comparison::of(now, version);
    let mut ui = simulator(comparison_rows(&comparison));
    for line in [
        "\u{2068}2\u{2069} unchanged lines",
        "  c",
        "- e",
        "+ E",
        "  g",
        "\u{2068}1\u{2069} unchanged line",
    ] {
        assert!(text_at(&mut ui, line).is_some(), "{line} is shown");
    }
    // Drawing runs the tints' styles.
    ui.snapshot(&cosmic::Theme::dark()).unwrap();

    let long: Vec<String> = (0..500).map(|n| format!("line {n}")).collect();
    let comparison = Comparison::of("", &long.join("\n"));
    assert_eq!(comparison.rows_left_out, 100);
    let mut ui = simulator(comparison_rows(&comparison));
    // Far below the window, so searched by its text alone.
    let more = ui.find(|candidate: Candidate<'_>| match candidate {
        Candidate::Text {
            content: "and \u{2068}100\u{2069} more lines",
            ..
        } => Some(()),
        _ => None,
    });
    assert!(more.is_ok());
}

#[test]
fn versions_are_named_by_day_and_say_while_they_are_read() {
    let folder = notes();
    plant_plan_version(&folder, "old");
    let mut pothi = with_versions_shown(&folder);
    let now = SystemTime::now();
    let day = Duration::from_hours(24);
    assert!(pothi.version_label(now, now).starts_with("Today, "));
    assert!(
        pothi
            .version_label(now - day, now)
            .starts_with("Yesterday, ")
    );
    let far = SystemTime::UNIX_EPOCH + day * 365 * 9_000;
    assert_eq!(pothi.version_label(far, now), "At an unknown time");

    // A listing on its way, with nothing listed yet.
    pothi.history.forget();
    pothi.history.list(pothi.session.note());
    let mut ui = simulator(pothi.context_panel());
    assert!(text_at(&mut ui, "Reading versions").is_some());
    drop(ui);
    // A version opened and still being read.
    send(&mut pothi, Message::ShowContext(true));
    pothi.history.open(0, String::new());
    let mut ui = simulator(pothi.context_panel());
    assert!(text_at(&mut ui, "Reading versions").is_some());
}

/// The main view's text that starts with `start`, if any.
fn view_text_starting(pothi: &Pothi, start: &str) -> Option<String> {
    let mut ui = simulator(pothi.view());
    ui.find(|candidate: Candidate<'_>| match candidate {
        Candidate::Text { content, .. } if content.starts_with(start) => Some(content.to_owned()),
        _ => None,
    })
    .ok()
}

#[test]
fn a_rename_tells_which_links_it_updated_and_which_it_could_not() {
    let folder = notes();
    fs::write(folder.path().join("a.md"), "see [[plan]]").unwrap();
    for note in ["b1", "b2", "b3", "b4"] {
        fs::write(
            folder.path().join(format!("{note}.md")),
            "[r][x]\n\n[x]: plan.md\n",
        )
        .unwrap();
    }
    let mut pothi = start(Some(folder.path().to_path_buf()));
    from_menu(&mut pothi, "plan", EntryAction::Rename);
    send(&mut pothi, Message::FormName("goals".into()));
    send(&mut pothi, Message::FormSubmit);
    assert_eq!(
        fs::read_to_string(folder.path().join("a.md")).unwrap(),
        "see [[goals]]"
    );
    assert!(footer_shows(
        &pothi,
        "Links updated in \u{2068}1\u{2069} note"
    ));
    assert_eq!(
        view_text_starting(&pothi, "Some links in").as_deref(),
        Some(
            "Some links in \u{2068}4\u{2069} notes could not be updated: \
             \u{2068}\u{2068}b1.md, b2.md, b3.md\u{2069} and \u{2068}1\u{2069} more\u{2069}. \
             They changed on disk, can't be written, or hold links Pothi can't rewrite."
        )
    );
    send(&mut pothi, Message::Dismiss(Notice::LinkReport));
    assert_eq!(view_text_starting(&pothi, "Some links in"), None);
    assert!(!footer_shows(
        &pothi,
        "Links updated in \u{2068}1\u{2069} note"
    ));
}

/// A one-pixel-tall PNG `width` pixels wide.
fn png(width: u32) -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image::RgbaImage::new(width, 1))
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}

/// What each embed in the open note shows: a picture's size, or how the
/// editor is told to show it.
fn embeds_shown(pothi: &Pothi) -> Vec<String> {
    pothi
        .session
        .document()
        .embeds()
        .map(
            |embed| match pothi.images.view(embed, pothi.session.note(), &pothi.index) {
                pothi_editor::EmbedView::Image(picture) => {
                    format!("{}x{}", picture.width, picture.height)
                }
                other => format!("{other:?}"),
            },
        )
        .collect()
}

#[test]
fn images_a_note_embeds_are_read_in_the_background_and_shown() {
    let folder = TempDir::new().unwrap();
    fs::write(folder.path().join("shots.md"), "![[a.png]]\n").unwrap();
    fs::write(folder.path().join("a.png"), png(3)).unwrap();
    fs::write(folder.path().join("b.png"), png(5)).unwrap();
    let mut pothi = start(Some(folder.path().join("shots.md")));
    assert_eq!(embeds_shown(&pothi), ["3x1"]);

    // An embed typed into the note is read as soon as it is written.
    type_text(&mut pothi, "![[b.png]]\n");
    assert_eq!(embeds_shown(&pothi), ["5x1", "3x1"]);

    // Another note drops them (`note_images` tests check the dropping);
    // coming back reads them again.
    fs::write(folder.path().join("other.md"), "").unwrap();
    send(
        &mut pothi,
        Message::OpenNote(VaultPath::new("other.md").unwrap()),
    );
    assert_eq!(embeds_shown(&pothi), Vec::<String>::new());
    send(
        &mut pothi,
        Message::OpenNote(VaultPath::new("shots.md").unwrap()),
    );
    assert_eq!(embeds_shown(&pothi), ["5x1", "3x1"]);

    // A vault that locks or closes takes its pictures with it (D65).
    pothi.forget_vault();
    let shown = embeds_shown(&pothi);
    assert!(
        shown.len() == 2 && shown.iter().all(|embed| embed.starts_with("Notice")),
        "{shown:?}"
    );
}

/// A vault whose `guide.md` has headings on lines 0, 3, 6 and 9, with
/// `guide` open and the Context panel shown.
fn with_outline_shown() -> (TempDir, Pothi) {
    let folder = notes();
    fs::write(
        folder.path().join("guide.md"),
        "# Guide\nintro\n\n## Setup\nsteps\n\n### Details\nmore\n\n## Use\nend",
    )
    .unwrap();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "guide");
    send(&mut pothi, Message::ShowContext(true));
    (folder, pothi)
}

/// Whether the Context panel shows the text `wanted`.
fn panel_shows(pothi: &Pothi, wanted: &str) -> bool {
    let mut ui = simulator(pothi.context_panel());
    text_at(&mut ui, wanted).is_some()
}

#[test]
fn the_context_panel_lists_the_vaults_tags_and_opens_a_tags_notes() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    send(&mut pothi, Message::ShowContext(true));
    assert!(panel_shows(&pothi, "Tags"));
    assert!(panel_shows(&pothi, "No note of this vault carries a tag."));

    fs::write(folder.path().join("plan.md"), "#work on the plan").unwrap();
    fs::write(
        folder.path().join("projects/old.md"),
        "---\ntags: [Work/urgent, idea]\n---\nold",
    )
    .unwrap();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "plan");
    send(&mut pothi, Message::ShowContext(true));
    // A tag is named as the first note that carries it writes it, and
    // counts the notes of the tags nested in it.
    for shown in ["#idea", "#work", "#Work/urgent"] {
        assert!(panel_shows(&pothi, shown), "{shown} is shown");
    }
    let mut ui = simulator(pothi.context_panel());
    let (tag, count) = (
        text_at(&mut ui, "#work").unwrap(),
        text_at(&mut ui, "2").unwrap(),
    );
    assert!(count.x > tag.x && count.y < tag.y + tag.height);
    drop(ui);

    // Its notes show under a tag once it is pressed.
    assert!(!panel_shows(&pothi, "projects"));
    click_in_panel(&mut pothi, "#idea");
    assert!(panel_shows(&pothi, "old"));
    assert!(panel_shows(&pothi, "projects"));
    click_in_panel(&mut pothi, "old");
    assert_eq!(open_note(&pothi), Some("projects/old.md"));
    // A second press puts them away.
    click_in_panel(&mut pothi, "#idea");
    assert!(!panel_shows(&pothi, "projects"));

    // The section folds like the others, and a closed vault's tags go.
    click_in_panel(&mut pothi, "#work");
    click_in_panel(&mut pothi, "Tags");
    assert!(!panel_shows(&pothi, "#work"));
    click_in_panel(&mut pothi, "Tags");
    assert!(panel_shows(&pothi, "plan"));
    let index = Arc::clone(&pothi.index);
    assert!(
        pothi
            .tags
            .rows(&index)
            .iter()
            .any(|row| row.opened.is_some())
    );
    pothi.forget_vault();
    assert!(
        pothi
            .tags
            .rows(&index)
            .iter()
            .all(|row| row.opened.is_none())
    );
}

#[test]
fn the_context_panel_lists_the_open_notes_headings() {
    let (_folder, pothi) = with_outline_shown();
    for shown in ["Outline", "Guide", "Setup", "Details", "Use", "Backlinks"] {
        assert!(panel_shows(&pothi, shown), "{shown} is shown");
    }
    // Deeper headings are set in further.
    let mut ui = simulator(pothi.context_panel());
    let left = |ui: &mut _, text: &str| text_at(ui, text).unwrap().x;
    let (guide, setup, details, usage) = (
        left(&mut ui, "Guide"),
        left(&mut ui, "Setup"),
        left(&mut ui, "Details"),
        left(&mut ui, "Use"),
    );
    assert!(guide < setup && setup < details);
    assert!((setup - usage).abs() < 0.5);
}

#[test]
fn a_click_on_a_heading_in_the_outline_goes_to_it() {
    let (_folder, mut pothi) = with_outline_shown();
    assert_eq!(pothi.reveal, None);
    click_in_panel(&mut pothi, "Details");
    assert_eq!(pothi.session.document().head(), Position::new(6, 0));
    let first = pothi.reveal.expect("the editor is asked to show the line");
    // The same heading picked again asks again, so a note scrolled away
    // comes back to it.
    click_in_panel(&mut pothi, "Details");
    assert_ne!(pothi.reveal, Some(first));
    assert!(
        !pothi.session.is_dirty(),
        "going to a heading edits nothing"
    );
}

#[test]
fn a_heading_folded_away_shows_when_picked_in_the_outline() {
    let (_folder, mut pothi) = with_outline_shown();
    send(&mut pothi, Message::Edit(Action::ToggleFold { line: 0 }));
    assert!(pothi.session.document().is_hidden(9));
    assert!(panel_shows(&pothi, "Use"), "folded headings stay listed");
    click_in_panel(&mut pothi, "Use");
    assert_eq!(pothi.session.document().head(), Position::new(9, 0));
    assert!(!pothi.session.document().is_hidden(9));
}

#[test]
fn the_outline_follows_what_is_typed_before_it_is_saved() {
    let (_folder, mut pothi) = with_outline_shown();
    send(
        &mut pothi,
        Message::Edit(Action::Move {
            motion: pothi_editor::Motion::DocumentEnd,
            select: false,
        }),
    );
    send(
        &mut pothi,
        Message::Edit(Action::Insert("\n\n## Fresh\n#".into())),
    );
    assert!(panel_shows(&pothi, "Fresh"));
    assert!(panel_shows(&pothi, "Untitled heading"));
    // Another note shows its own headings, or says it has none.
    select(&mut pothi, "plan");
    assert!(!panel_shows(&pothi, "Setup"));
    assert!(panel_shows(&pothi, "This note has no headings."));
}

#[test]
fn the_outline_is_read_only_while_it_shows() {
    let (_folder, mut pothi) = with_outline_shown();
    // Text typed at the note's end: the outline read before is of other
    // text, and only a panel that shows reads it again.
    let type_at_the_end = |pothi: &mut Pothi| {
        send(
            pothi,
            Message::Edit(Action::Move {
                motion: pothi_editor::Motion::DocumentEnd,
                select: false,
            }),
        );
        send(pothi, Message::Edit(Action::Insert(" more".into())));
    };
    send(&mut pothi, Message::ShowContext(false));
    type_at_the_end(&mut pothi);
    assert_eq!(
        pothi.outline.entries(pothi.session.document()),
        [],
        "a hidden panel reads no outline"
    );
    send(&mut pothi, Message::ShowContext(true));
    assert_eq!(pothi.outline.entries(pothi.session.document()).len(), 4);
    // A folded Outline section reads none either.
    click_in_panel(&mut pothi, "Outline");
    type_at_the_end(&mut pothi);
    assert_eq!(pothi.outline.entries(pothi.session.document()), []);
    click_in_panel(&mut pothi, "Outline");
    assert!(panel_shows(&pothi, "Setup"));
}

#[test]
fn each_section_of_the_context_panel_folds_away_on_its_own() {
    let (_folder, mut pothi) = with_outline_shown();
    assert!(panel_shows(&pothi, "No other note links here."));
    click_in_panel(&mut pothi, "Backlinks");
    assert!(!panel_shows(&pothi, "No other note links here."));
    assert!(panel_shows(&pothi, "Backlinks"), "its title stays");
    assert!(panel_shows(&pothi, "Setup"), "the outline stays open");
    click_in_panel(&mut pothi, "Outline");
    assert!(!panel_shows(&pothi, "Setup"));
    click_in_panel(&mut pothi, "Versions");
    assert!(!panel_shows(
        &pothi,
        "No earlier versions yet. Pothi keeps one when you start editing after a pause."
    ));
    click_in_panel(&mut pothi, "Backlinks");
    assert!(panel_shows(&pothi, "No other note links here."));
}

#[test]
fn the_heading_the_caret_is_under_is_marked_in_the_outline() {
    let (_folder, mut pothi) = with_outline_shown();
    let images = TempDir::new().unwrap();
    let at_top = images.path().join("caret-at-top");
    // The first render is written and matches; a second one matches it.
    let looks_like_at_top = |pothi: &Pothi| {
        simulator(pothi.context_panel())
            .snapshot(&cosmic::Theme::dark())
            .expect("the panel renders")
            .matches_image(&at_top)
            .expect("the snapshot is compared")
    };
    assert!(looks_like_at_top(&pothi));
    assert!(looks_like_at_top(&pothi));
    send(
        &mut pothi,
        Message::Edit(Action::MoveTo {
            position: Position::new(7, 1),
            select: false,
        }),
    );
    assert!(
        !looks_like_at_top(&pothi),
        "the mark moved from Guide to Details"
    );
}

/// Types `text` in `field` of the password dialog.
fn type_secret(pothi: &mut Pothi, field: Field, text: &str) {
    let typed = PasswordEvent::Typed(field, text.to_owned().into());
    send(
        pothi,
        Message::EncryptedVault(EncryptedVaultEvent::Password(typed)),
    );
}

fn submit_password(pothi: &mut Pothi) {
    send(
        pothi,
        Message::EncryptedVault(EncryptedVaultEvent::Password(PasswordEvent::Submit)),
    );
}

/// What the password dialog tells the user is wrong, if it shows.
fn password_problem(pothi: &Pothi) -> Option<password_form::Problem> {
    pothi.password_form.as_ref().and_then(PasswordForm::problem)
}

/// An encrypted vault in a new folder, locked under "correct horse" with
/// next to no stretching and holding `Diary.md` ("secret words"), with its
/// recovery key.
fn encrypted_notes() -> (TempDir, PathBuf, String) {
    let home = TempDir::new().unwrap();
    let folder = home.path().join("private");
    let password = pothi_vault::Password::new("correct horse".to_owned());
    let (vault, key) = Vault::create_encrypted(&folder, &password, Stretching::Minimal).unwrap();
    let diary = VaultPath::new("Diary.md").unwrap();
    vault.create_note(&diary).unwrap();
    vault.overwrite(&diary, "secret words").unwrap();
    (home, folder, key.written().to_string())
}

/// Starts Pothi on the encrypted vault at `folder` and unlocks it.
fn unlocked(folder: &Path) -> Pothi {
    let mut pothi = start(Some(folder.to_path_buf()));
    pothi.stretching = Stretching::Minimal;
    type_secret(&mut pothi, Field::Password, "correct horse");
    submit_password(&mut pothi);
    assert!(pothi.has_encrypted_vault(), "the vault unlocks");
    pothi
}

/// Every file under `folder`, with its bytes.
fn files_under(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let bytes = fs::read(&path).unwrap();
                files.push((path, bytes));
            }
        }
    }
    files
}

fn holds(bytes: &[u8], wanted: &str) -> bool {
    bytes
        .windows(wanted.len())
        .any(|window| window == wanted.as_bytes())
}

#[test]
fn a_copied_recovery_key_leaves_the_clipboard_when_its_time_is_up() {
    let home = TempDir::new().unwrap();
    let mut pothi = start(None);
    pothi.stretching = Stretching::Minimal;
    let folder = Some(home.path().join("private"));
    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::FolderChosen(folder)),
    );
    type_secret(&mut pothi, Field::Password, "correct horse");
    type_secret(&mut pothi, Field::Confirmation, "correct horse");
    submit_password(&mut pothi);
    let key = pothi.recovery_key.clone().expect("the key shows");
    let event = |event| Message::EncryptedVault(event);
    let seconds = copied_secret::HOLD.as_secs();
    let notice = fl!("recovery-key-copied", seconds = seconds);

    // Nothing counts down, and the dialog says nothing, before a copy.
    let timers = subscription_sources(&pothi);
    assert!(!dialog_shows(&pothi, &notice));
    let copy = click_in_dialog(&pothi, &fl!("recovery-key-copy"));
    assert!(matches!(
        copy[..],
        [Message::EncryptedVault(
            EncryptedVaultEvent::CopyRecoveryKey
        )]
    ));
    send(&mut pothi, event(EncryptedVaultEvent::CopyRecoveryKey));
    assert!(dialog_shows(&pothi, &notice));
    assert!(dialog_shows(&pothi, key.as_str()), "the key still shows");
    assert_eq!(subscription_sources(&pothi), timers + 1);

    // The count goes on after the dialog closes.
    send(&mut pothi, event(EncryptedVaultEvent::RecoveryKeyKept));
    assert!(pothi.dialog().is_none());
    let soon = Instant::now() + copied_secret::HOLD / 2;
    send(&mut pothi, event(EncryptedVaultEvent::ClipboardTick(soon)));
    assert!(pothi.copied_secret.is_held());
    let late = Instant::now() + copied_secret::HOLD;
    // The clipboard read this starts answers only in a window: run here,
    // it would wait for ever, so it is dropped unrun.
    drop(pothi.update(event(EncryptedVaultEvent::ClipboardTick(late))));
    assert_eq!(subscription_sources(&pothi), timers, "the timer is over");
    // The clipboard still holds the key: it is emptied, once.
    send(
        &mut pothi,
        event(EncryptedVaultEvent::ClipboardRead(Some(key.clone()))),
    );
    assert!(!pothi.copied_secret.checked(Some(&key)));

    // With no key showing there is nothing to copy.
    send(&mut pothi, event(EncryptedVaultEvent::CopyRecoveryKey));
    assert!(!pothi.copied_secret.is_held());
}

#[test]
fn a_new_encrypted_vault_is_made_shows_its_recovery_key_once_and_seals_its_notes() {
    let home = TempDir::new().unwrap();
    let folder = home.path().join("private");
    let mut pothi = start(None);
    pothi.stretching = Stretching::Minimal;
    assert!(matches!(
        from_menu_bar(&pothi, AppCommand::NewEncryptedVault),
        Some(Message::EncryptedVault(EncryptedVaultEvent::New))
    ));
    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::FolderChosen(None)),
    );
    assert!(pothi.password_form.is_none());

    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::FolderChosen(Some(folder.clone()))),
    );
    let purpose = pothi.password_form.as_ref().map(PasswordForm::purpose);
    assert_eq!(purpose, Some(password_form::Purpose::Create));
    assert!(dialog_shows(&pothi, &fl!("new-vault-body")));
    submit_password(&mut pothi);
    assert!(pothi.vault.is_none(), "nothing is typed yet");

    type_secret(&mut pothi, Field::Password, "short");
    type_secret(&mut pothi, Field::Confirmation, "short");
    submit_password(&mut pothi);
    assert_eq!(
        password_problem(&pothi),
        Some(password_form::Problem::TooShort)
    );
    assert!(dialog_shows(
        &pothi,
        &fl!(
            "problem-password-short",
            count = password_form::MIN_PASSWORD_CHARS
        )
    ));
    assert!(
        !folder.exists(),
        "nothing is made before the password is good"
    );

    type_secret(&mut pothi, Field::Password, "correct horse");
    submit_password(&mut pothi);
    assert_eq!(
        password_problem(&pothi),
        Some(password_form::Problem::Mismatch)
    );
    assert!(dialog_shows(&pothi, &fl!("problem-password-mismatch")));
    type_secret(&mut pothi, Field::Confirmation, "correct horse");
    submit_password(&mut pothi);
    assert!(pothi.has_encrypted_vault());
    assert!(pothi.password_form.is_none());
    let key = pothi.recovery_key.clone().expect("the key shows");
    assert!(key.as_str().starts_with("AGE-SECRET-KEY-PQ-1"));
    assert!(dialog_shows(&pothi, key.as_str()));

    // Only its own button closes the key.
    let task = pothi.on_escape();
    drive(&mut pothi, task);
    assert!(pothi.recovery_key.is_some());
    let kept = click_in_dialog(&pothi, &fl!("recovery-key-kept"));
    assert!(matches!(
        kept[..],
        [Message::EncryptedVault(
            EncryptedVaultEvent::RecoveryKeyKept
        )]
    ));
    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::RecoveryKeyKept),
    );
    assert!(pothi.recovery_key.is_none() && pothi.dialog().is_none());

    // A note made and written in the vault reaches the disk sealed.
    send(&mut pothi, Message::NewNote);
    send(&mut pothi, Message::FormName("Diary".into()));
    send(&mut pothi, Message::FormSubmit);
    assert_eq!(
        pothi.session.note().map(VaultPath::as_str),
        Some("Diary.md")
    );
    type_text(&mut pothi, "secret words");
    send(&mut pothi, Message::Save);
    assert!(!pothi.session.is_dirty());
    let files = files_under(&folder);
    assert!(files.len() >= 3, "two key files and the note");
    for (path, bytes) in &files {
        let shown = path.display().to_string();
        assert!(!shown.contains("Diary.md"), "{shown}");
        assert!(
            !holds(bytes, "secret words") && !holds(bytes, "Diary.md"),
            "{shown}"
        );
    }
    assert!(
        matches!(
            from_menu_bar(&pothi, AppCommand::LockVault),
            Some(Message::EncryptedVault(EncryptedVaultEvent::Lock))
        ),
        "an encrypted vault can be locked from the menu"
    );
}

#[test]
fn an_encrypted_folder_asks_for_its_password_and_opens_with_it() {
    let (home, folder, _) = encrypted_notes();
    let state_file = home.path().join("state/state.toml");
    let mut pothi = start_remembering(Some(folder.clone()), None, Some(state_file.clone()));
    assert!(pothi.vault.is_none());
    let purpose = pothi.password_form.as_ref().map(PasswordForm::purpose);
    assert_eq!(purpose, Some(password_form::Purpose::Unlock));
    assert!(dialog_shows(&pothi, &fl!("unlock-body")));
    assert_eq!(pothi.session.document().text(), WELCOME);
    assert!(
        from_menu_bar(&pothi, AppCommand::LockVault).is_none(),
        "nothing to lock yet"
    );

    type_secret(&mut pothi, Field::Password, "battery staple");
    submit_password(&mut pothi);
    assert_eq!(
        password_problem(&pothi),
        Some(password_form::Problem::WrongPassword)
    );
    assert!(dialog_shows(&pothi, &fl!("problem-wrong-password")));
    assert!(pothi.vault.is_none());
    assert_eq!(pothi.session.error(), None, "the dialog says it");

    let shown = click_in_dialog(&pothi, &fl!("cancel"));
    assert!(matches!(
        shown[..],
        [Message::EncryptedVault(EncryptedVaultEvent::Password(
            PasswordEvent::Cancel
        ))]
    ));
    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::Password(PasswordEvent::ToggleShown)),
    );
    assert!(pothi.password_form.as_ref().unwrap().shows_typed());

    type_secret(&mut pothi, Field::Password, "correct horse");
    submit_password(&mut pothi);
    assert!(pothi.has_encrypted_vault());
    assert!(pothi.password_form.is_none() && pothi.recovery_key.is_none());
    assert_eq!(listed(&pothi), [("Diary".into(), 0)]);

    select(&mut pothi, "Diary");
    assert_eq!(pothi.session.document().text(), "secret words");
    // The state file remembers the vault and never its note.
    let remembered = fs::read_to_string(&state_file).unwrap();
    assert!(remembered.contains("private"), "{remembered}");
    assert!(!remembered.contains("Diary"), "{remembered}");
    // Its entries lie under random names, so the menu offers no way to
    // the file.
    assert_eq!(
        entry_menu(EntryKind::Note, true).len() + 2,
        entry_menu(EntryKind::Note, false).len()
    );
}

#[test]
fn a_forgotten_password_is_replaced_with_the_recovery_key() {
    let (_home, folder, key) = encrypted_notes();
    let mut pothi = start(Some(folder.clone()));
    pothi.stretching = Stretching::Minimal;
    let toggled = click_in_dialog(&pothi, &fl!("use-recovery-key"));
    assert!(matches!(
        toggled[..],
        [Message::EncryptedVault(EncryptedVaultEvent::Password(
            PasswordEvent::ToggleRecovery
        ))]
    ));
    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::Password(PasswordEvent::ToggleRecovery)),
    );
    assert!(dialog_shows(&pothi, &fl!("recover-body")));
    assert!(dialog_shows(&pothi, &fl!("use-password")));

    type_secret(&mut pothi, Field::RecoveryKey, "not a key");
    type_secret(&mut pothi, Field::Password, "new words here");
    type_secret(&mut pothi, Field::Confirmation, "new words here");
    submit_password(&mut pothi);
    assert_eq!(
        password_problem(&pothi),
        Some(password_form::Problem::NotARecoveryKey)
    );
    assert!(dialog_shows(&pothi, &fl!("problem-not-a-recovery-key")));
    let other = pothi_vault::RecoveryKey::generate().written().to_string();
    type_secret(&mut pothi, Field::RecoveryKey, &other);
    submit_password(&mut pothi);
    assert_eq!(
        password_problem(&pothi),
        Some(password_form::Problem::WrongRecoveryKey)
    );
    assert!(dialog_shows(&pothi, &fl!("problem-wrong-recovery-key")));
    assert!(pothi.vault.is_none());

    type_secret(&mut pothi, Field::RecoveryKey, &key.to_lowercase());
    submit_password(&mut pothi);
    assert!(pothi.has_encrypted_vault());
    assert_eq!(listed(&pothi), [("Diary".into(), 0)]);
    let password = |text: &str| pothi_vault::Password::new(text.to_owned());
    assert!(Vault::unlock(&folder, &password("new words here")).is_ok());
    assert!(
        Vault::unlock(&folder, &password("correct horse"))
            .unwrap_err()
            .is_wrong_password()
    );
}

#[test]
fn locking_saves_the_note_forgets_the_vault_and_asks_for_the_password_again() {
    let (_home, folder, _) = encrypted_notes();
    let mut pothi = unlocked(&folder);
    select(&mut pothi, "Diary");
    type_text(&mut pothi, "more ");

    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::Lock),
    );
    assert!(pothi.vault.is_none());
    assert_eq!(listed(&pothi), []);
    assert_eq!(pothi.session.note(), None);
    assert_eq!(pothi.session.document().text(), WELCOME);
    assert_eq!(
        pothi
            .index
            .backlinks(&VaultPath::new("Diary.md").unwrap())
            .len(),
        0
    );
    let form = pothi
        .password_form
        .as_ref()
        .expect("the password is asked for");
    assert_eq!(form.purpose(), password_form::Purpose::Unlock);
    assert_eq!(form.folder(), fs::canonicalize(&folder).unwrap());

    // The edit was saved before the vault locked.
    let password = pothi_vault::Password::new("correct horse".to_owned());
    let vault = Vault::unlock(&folder, &password).unwrap();
    let diary = vault.read(&VaultPath::new("Diary.md").unwrap()).unwrap();
    assert_eq!(diary.text, "more secret words");

    // The same password opens it again; closing the dialog leaves Pothi
    // with no vault.
    type_secret(&mut pothi, Field::Password, "correct horse");
    submit_password(&mut pothi);
    assert!(pothi.has_encrypted_vault());
    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::Lock),
    );
    let task = pothi.on_escape();
    drive(&mut pothi, task);
    assert!(pothi.password_form.is_none() && pothi.vault.is_none());
    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::Lock),
    );
    assert!(pothi.password_form.is_none(), "nothing is open to lock");
    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::Password(PasswordEvent::Submit)),
    );
}

#[test]
fn an_encrypted_vault_left_alone_locks_itself_and_a_plain_one_never_does() {
    let (_home, folder, _) = encrypted_notes();
    let mut config = Config::default();
    config.encrypted_vaults.lock_after_minutes = Some(1);
    let mut pothi = start_with(Some(folder.clone()), config, None);
    let plain_sources = subscription_sources(&pothi);
    type_secret(&mut pothi, Field::Password, "correct horse");
    submit_password(&mut pothi);
    assert!(pothi.has_encrypted_vault());
    assert!(
        subscription_sources(&pothi) > plain_sources + 1,
        "the idle timer and the activity listener run, beside the watch"
    );

    let began = Instant::now() + Duration::from_secs(10);
    let after = |seconds| began + Duration::from_secs(seconds);
    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::Activity(began)),
    );
    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::IdleTick(after(59))),
    );
    assert!(pothi.has_encrypted_vault());
    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::Activity(after(59))),
    );
    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::IdleTick(after(61))),
    );
    assert!(pothi.has_encrypted_vault(), "the count started again");
    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::IdleTick(after(119))),
    );
    assert!(pothi.vault.is_none() && pothi.password_form.is_some());

    let notes = notes();
    let mut plain = start(Some(notes.path().to_path_buf()));
    send(
        &mut plain,
        Message::EncryptedVault(EncryptedVaultEvent::IdleTick(after(100_000))),
    );
    send(
        &mut plain,
        Message::EncryptedVault(EncryptedVaultEvent::Lock),
    );
    assert!(plain.vault.is_some() && plain.password_form.is_none());

    // A setting that can't be used is reported, and the default stands in.
    let mut config = Config::default();
    config.encrypted_vaults.lock_after_minutes = Some(0);
    let pothi = start_with(None, config, None);
    assert!(
        pothi
            .session
            .error()
            .is_some_and(|error| error.contains("lock_after_minutes")),
    );
    assert_eq!(pothi.idle_lock, IdleLock::default());
}

#[test]
fn a_key_a_press_a_scroll_and_a_touch_count_as_activity() {
    let id = window::Id::unique();
    let position = Point::new(10.0, 10.0);
    let key_press = keyboard::Event::KeyPressed {
        key: Key::Character("a".into()),
        modified_key: Key::Character("a".into()),
        physical_key: key::Physical::Code(key::Code::KeyA),
        location: keyboard::Location::Standard,
        modifiers: Modifiers::default(),
        text: None,
        repeat: false,
    };
    for event in [
        Event::Keyboard(key_press),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
        }),
        Event::Touch(cosmic::iced::touch::Event::FingerPressed {
            id: cosmic::iced::touch::Finger(0),
            position,
        }),
    ] {
        assert!(matches!(
            activity(event, event::Status::Captured, id),
            Some(Message::EncryptedVault(EncryptedVaultEvent::Activity(_)))
        ));
    }
    let moved = Event::Mouse(mouse::Event::CursorMoved { position });
    assert!(activity(moved, event::Status::Ignored, id).is_none());
}

#[test]
fn closing_the_password_dialog_keeps_the_vault_that_was_open() {
    let folder = notes();
    let (_home, private, _) = encrypted_notes();
    let mut pothi = start(Some(folder.path().join("plan.md")));
    send(&mut pothi, Message::FolderChosen(Some(private.clone())));
    assert!(pothi.password_form.is_some());
    assert_eq!(pothi.session.note().map(VaultPath::as_str), Some("plan.md"));
    type_text(&mut pothi, "my ");
    assert!(pothi.session.is_dirty(), "the open note is still edited");

    // Closed while the vault is being unlocked, the dialog calls that
    // opening off: its late result changes nothing.
    type_secret(&mut pothi, Field::Password, "correct horse");
    let unlocking = pothi.update(Message::EncryptedVault(EncryptedVaultEvent::Password(
        PasswordEvent::Submit,
    )));
    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::Password(PasswordEvent::Cancel)),
    );
    assert!(pothi.password_form.is_none());
    drive(&mut pothi, unlocking);
    assert!(!pothi.has_encrypted_vault());
    assert_eq!(pothi.session.note().map(VaultPath::as_str), Some("plan.md"));
    assert_eq!(
        fs::read_to_string(folder.path().join("plan.md")).unwrap(),
        "my plan",
        "leaving for another vault saved the note first"
    );
    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::Password(PasswordEvent::Cancel)),
    );
}

#[test]
fn a_folder_in_use_is_refused_for_a_new_vault_before_any_password() {
    let taken = notes();
    let mut pothi = start(None);
    let chosen = |folder: &Path| {
        Message::EncryptedVault(EncryptedVaultEvent::FolderChosen(Some(
            folder.to_path_buf(),
        )))
    };
    send(&mut pothi, chosen(taken.path()));
    assert!(pothi.password_form.is_none(), "no password is asked for");
    let folder = taken.path().display().to_string();
    assert_eq!(
        pothi.session.error(),
        Some(fl!("new-vault-folder-taken", folder = folder).as_str())
    );
    assert!(taken.path().join("plan.md").exists());

    // A file is no folder for a vault either.
    send(&mut pothi, chosen(&taken.path().join("plan.md")));
    assert!(pothi.password_form.is_none());
    let error = pothi.session.error().expect("the file is refused");
    assert!(error.contains("plan.md"));
}

#[test]
fn a_vault_that_cannot_be_made_closes_the_dialog_and_is_reported() {
    let home = TempDir::new().unwrap();
    let folder = home.path().join("private");
    let mut pothi = start(None);
    pothi.stretching = Stretching::Minimal;
    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::FolderChosen(Some(folder.clone()))),
    );
    type_secret(&mut pothi, Field::Password, "correct horse");
    type_secret(&mut pothi, Field::Confirmation, "correct horse");
    // Something lands in the folder while the password is typed.
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("plan.md"), "plan").unwrap();
    submit_password(&mut pothi);
    assert!(pothi.password_form.is_none() && pothi.vault.is_none());
    let shown = folder.display().to_string();
    assert_eq!(
        pothi.session.error(),
        Some(fl!("new-vault-folder-taken", folder = shown).as_str())
    );
    assert_eq!(
        fs::read_dir(&folder).unwrap().count(),
        1,
        "nothing is added"
    );
}

#[test]
fn an_error_about_an_encrypted_vault_never_names_a_note_in_the_log() {
    use crate::diagnostic_log::tests::recorded;
    let (_home, folder, _) = encrypted_notes();
    let mut pothi = unlocked(&folder);
    let missing = VaultPath::new("Hidden-plan.md").unwrap();
    let log = recorded(|| {
        send(&mut pothi, Message::OpenNote(missing));
    });
    assert!(
        pothi
            .session
            .error()
            .is_some_and(|error| error.contains("Hidden-plan")),
        "the user is told which note"
    );
    assert!(log.contains("an error was shown to the user"), "{log}");
    assert!(!log.contains("Hidden-plan"), "{log}");
}

#[test]
fn asking_for_a_folder_changes_nothing_until_one_is_chosen() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().join("plan.md")));
    // A portal call runs nothing until the runtime polls it, so the tasks
    // are dropped unrun and no chooser opens.
    drop(pothi.update(Message::ChooseFolder));
    drop(pothi.update(Message::EncryptedVault(EncryptedVaultEvent::New)));
    assert_eq!(pothi.session.note().map(VaultPath::as_str), Some("plan.md"));
    assert!(pothi.password_form.is_none() && pothi.vault.is_some());
}

/// A folder outside any vault holding `Idea.md` ("an idea"), `plan.md`
/// ("incoming plan"), and `album` with `photo.png`, `paper.pdf` and
/// `old.md`; with its real path.
fn outside() -> (TempDir, PathBuf) {
    let home = TempDir::new().unwrap();
    let folder = fs::canonicalize(home.path()).unwrap().join("outside");
    fs::create_dir_all(folder.join("album")).unwrap();
    fs::write(folder.join("Idea.md"), "an idea").unwrap();
    fs::write(folder.join("plan.md"), "incoming plan").unwrap();
    fs::write(folder.join("album/photo.png"), "png bytes").unwrap();
    fs::write(folder.join("album/paper.pdf"), "pdf").unwrap();
    fs::write(folder.join("album/old.md"), "incoming old").unwrap();
    (home, folder)
}

/// Brings `sources` into the vault folder `into`, as the chooser's answer
/// and the user's confirmation of that folder do, and lets the copying
/// finish.
fn import(pothi: &mut Pothi, into: Option<&str>, sources: Vec<PathBuf>) {
    let into = into.map(|folder| VaultPath::new(folder).unwrap());
    send(pothi, Message::Import(ImportEvent::Chosen(into, sources)));
    send(pothi, Message::Import(ImportEvent::Confirm));
}

/// Every entry the file tree lists, in its order.
fn listed_paths(pothi: &Pothi) -> Vec<String> {
    let entries = pothi.explorer.tree().entries();
    entries.iter().map(|entry| entry.path.to_string()).collect()
}

/// Answers the question about the file whose name is taken, through the
/// dialog's button `label`, and lets what follows finish.
fn answer_clash(pothi: &mut Pothi, label: &str) {
    for message in click_in_dialog(pothi, label) {
        let task = pothi.update(message);
        drive(pothi, task);
    }
}

#[test]
fn an_import_brings_files_and_a_folder_in_and_reports_what_it_did() {
    let folder = notes();
    let (_home, outside) = outside();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    assert!(matches!(
        from_menu_bar(&pothi, AppCommand::ImportFiles),
        Some(Message::Import(ImportEvent::ChooseFiles))
    ));
    assert!(matches!(
        from_menu_bar(&pothi, AppCommand::ImportFolder),
        Some(Message::Import(ImportEvent::ChooseFolder))
    ));

    import(
        &mut pothi,
        Some("projects"),
        vec![outside.join("Idea.md"), outside.join("album")],
    );

    assert_eq!(
        listed_paths(&pothi),
        [
            "projects",
            "projects/album",
            "projects/album/old.md",
            "projects/album/photo.png",
            "projects/Idea.md",
            "projects/old.md",
            "plan.md",
        ]
    );
    assert_eq!(
        fs::read_to_string(folder.path().join("projects/Idea.md")).unwrap(),
        "an idea"
    );
    assert_eq!(
        fs::read_to_string(outside.join("Idea.md")).unwrap(),
        "an idea"
    );
    assert!(dialog_shows(&pothi, &fl!("import-finished")));
    assert!(dialog_shows(
        &pothi,
        &fl!("import-summary", notes = 2, images = 1, folders = 1)
    ));
    assert!(dialog_shows(&pothi, &fl!("import-originals")));
    assert!(dialog_shows(&pothi, &fl!("import-left-out", count = 1)));
    // It is named from the folder that was chosen.
    assert!(dialog_shows(
        &pothi,
        &fl!(
            "import-left-out-line",
            name = shown_path("album/paper.pdf"),
            reason = fl!("import-reason-unsupported")
        )
    ));
    // One import at a time: the menu waits for the report to close.
    assert!(from_menu_bar(&pothi, AppCommand::ImportFiles).is_none());
    drop(pothi.update(Message::Import(ImportEvent::ChooseFolder)));

    answer_clash(&mut pothi, &fl!("close"));
    assert!(pothi.dialog().is_none());
    assert!(!pothi.import.is_active());
}

#[test]
fn files_whose_names_are_taken_are_asked_about_at_the_end_and_kept_beside_or_left_out() {
    let folder = notes();
    let (_home, outside) = outside();
    fs::write(outside.join("album/old.md"), "incoming old").unwrap();
    fs::rename(outside.join("album"), outside.join("projects")).unwrap();
    let mut pothi = start(Some(folder.path().to_path_buf()));

    import(
        &mut pothi,
        None,
        vec![outside.join("plan.md"), outside.join("projects")],
    );

    // Everything else is in; the two clashes wait for their answers.
    assert!(listed_paths(&pothi).contains(&"projects/photo.png".to_owned()));
    assert!(dialog_shows(
        &pothi,
        &fl!("import-clash-title", name = "plan.md")
    ));
    assert!(dialog_shows(
        &pothi,
        &fl!("import-clash-body", path = "plan.md")
    ));
    // Escape answers nothing.
    let escaped = pothi.on_escape();
    drive(&mut pothi, escaped);
    assert!(dialog_shows(
        &pothi,
        &fl!("import-clash-title", name = "plan.md")
    ));

    answer_clash(&mut pothi, &fl!("import-clash-keep-both"));
    assert!(dialog_shows(
        &pothi,
        &fl!("import-clash-title", name = "old.md")
    ));
    answer_clash(&mut pothi, &fl!("import-clash-leave-out"));

    assert!(dialog_shows(&pothi, &fl!("import-finished")));
    assert!(listed_paths(&pothi).contains(&"plan 1.md".to_owned()));
    assert_eq!(
        fs::read_to_string(folder.path().join("plan.md")).unwrap(),
        "plan"
    );
    assert_eq!(
        fs::read_to_string(folder.path().join("plan 1.md")).unwrap(),
        "incoming plan"
    );
    assert_eq!(
        fs::read_to_string(folder.path().join("projects/old.md")).unwrap(),
        "old"
    );
    assert!(dialog_shows(
        &pothi,
        &fl!(
            "import-left-out-line",
            name = shown_path("projects/old.md"),
            reason = fl!("import-reason-clash")
        )
    ));
    // Escape closes a report.
    let escaped = pothi.on_escape();
    drive(&mut pothi, escaped);
    assert!(pothi.dialog().is_none());
}

#[test]
fn one_answer_can_go_for_every_file_whose_name_is_taken() {
    let folder = notes();
    let (_home, outside) = outside();
    fs::rename(outside.join("album"), outside.join("projects")).unwrap();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    import(
        &mut pothi,
        None,
        vec![outside.join("plan.md"), outside.join("projects")],
    );
    let before = listed_paths(&pothi);

    answer_clash(&mut pothi, &fl!("import-clash-for-all", count = 1));
    answer_clash(&mut pothi, &fl!("import-clash-leave-out"));

    assert!(dialog_shows(&pothi, &fl!("import-finished")));
    assert!(dialog_shows(&pothi, &fl!("import-left-out", count = 3)));
    assert_eq!(listed_paths(&pothi), before);
}

#[test]
fn an_import_shows_how_far_it_is_and_stops_when_asked() {
    let folder = notes();
    let (_home, outside) = outside();
    let mut pothi = start(Some(folder.path().to_path_buf()));

    drop(pothi.update(Message::Import(ImportEvent::Chosen(
        None,
        vec![outside.join("Idea.md")],
    ))));
    let copying = pothi.update(Message::Import(ImportEvent::Confirm));
    assert!(dialog_shows(&pothi, &fl!("importing")));
    assert!(dialog_shows(
        &pothi,
        &fl!("import-into", folder = fl!("vault-top"))
    ));
    assert!(dialog_shows(&pothi, &fl!("importing-progress", count = 0)));
    let stop = click_in_dialog(&pothi, &fl!("import-stop"));
    assert!(matches!(stop[..], [Message::Import(ImportEvent::Stop)]));
    drop(pothi.update(Message::Import(ImportEvent::Stop)));
    // The button waits with the run.
    assert!(click_in_dialog(&pothi, &fl!("import-stopping")).is_empty());
    drive(&mut pothi, copying);

    assert!(dialog_shows(&pothi, &fl!("import-stopped")));
    drop(pothi.update(Message::Import(ImportEvent::Close)));

    // A run's count shows as it arrives; another run's is ignored.
    assert!(pothi.import.propose(vec![outside.join("Idea.md")], None));
    let (run, _, _) = pothi.import.confirm(&Tree::default()).unwrap();
    drop(pothi.update(Message::Import(ImportEvent::Progress(run.ticket, 5))));
    assert!(dialog_shows(&pothi, &fl!("importing-progress", count = 5)));
    let done = pothi.update(Message::Import(ImportEvent::Finished(
        run.ticket,
        ImportReport::default(),
    )));
    drive(&mut pothi, done);
    assert!(dialog_shows(&pothi, &fl!("import-finished")));
    let late = pothi.update(Message::Import(ImportEvent::Finished(
        run.ticket,
        ImportReport::default(),
    )));
    drive(&mut pothi, late);
    drop(pothi.update(Message::Import(ImportEvent::Progress(run.ticket, 9))));
    assert!(dialog_shows(&pothi, &fl!("import-finished")));
}

#[test]
fn an_encrypted_vault_takes_an_import_and_locking_gives_one_up() {
    let (_home, folder, _key) = encrypted_notes();
    let (_other, outside) = outside();
    let mut pothi = unlocked(&folder);

    import(&mut pothi, None, vec![outside.join("album")]);

    assert_eq!(
        listed_paths(&pothi),
        ["album", "album/old.md", "album/photo.png", "Diary.md"]
    );
    assert!(dialog_shows(&pothi, &fl!("import-originals-readable")));
    for (file, bytes) in files_under(&folder) {
        let shown = file.display();
        assert!(
            !holds(&bytes, "incoming old") && !holds(&bytes, "photo.png"),
            "{shown}"
        );
    }
    drop(pothi.update(Message::Import(ImportEvent::Close)));

    // Locked while a run copies: the run's end changes nothing.
    drop(pothi.update(Message::Import(ImportEvent::Chosen(
        None,
        vec![outside.join("Idea.md")],
    ))));
    let copying = pothi.update(Message::Import(ImportEvent::Confirm));
    let lock = pothi.update(Message::EncryptedVault(EncryptedVaultEvent::Lock));
    drive(&mut pothi, lock);
    drive(&mut pothi, copying);
    assert!(!pothi.import.is_active());
    assert!(pothi.vault.is_none());
    assert!(dialog_shows(&pothi, &fl!("unlock-body")));
}

#[test]
fn an_import_asks_which_folder_it_goes_into_and_lands_there() {
    let folder = notes();
    let (_home, outside) = outside();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    let chosen = |into: Option<&str>, sources: Vec<PathBuf>| {
        let into = into.map(|folder| VaultPath::new(folder).unwrap());
        Message::Import(ImportEvent::Chosen(into, sources))
    };

    // What was chosen is named with the folder proposed, and nothing is
    // copied before the user confirms.
    send(&mut pothi, chosen(None, vec![outside.join("Idea.md")]));
    assert!(dialog_shows(
        &pothi,
        &fl!("import-confirm-one", name = "Idea.md")
    ));
    assert!(!folder.path().join("Idea.md").exists());
    // The user picks another folder in the dropdown and confirms.
    send(&mut pothi, Message::Import(ImportEvent::Folder(1)));
    let confirm = click_in_dialog(&pothi, &fl!("import-confirm"));
    assert!(matches!(
        confirm[..],
        [Message::Import(ImportEvent::Confirm)]
    ));
    send(&mut pothi, Message::Import(ImportEvent::Confirm));
    assert!(folder.path().join("projects/Idea.md").exists());
    assert!(!folder.path().join("Idea.md").exists());
    // The report says where it went.
    assert!(dialog_shows(
        &pothi,
        &fl!("import-into", folder = "projects")
    ));
    send(&mut pothi, Message::Import(ImportEvent::Close));

    // Several files are counted, and Cancel imports none of them.
    send(
        &mut pothi,
        chosen(
            Some("projects"),
            vec![outside.join("plan.md"), outside.join("album")],
        ),
    );
    let count: usize = 2;
    assert!(dialog_shows(
        &pothi,
        &fl!("import-confirm-several", count = count)
    ));
    let cancel = click_in_dialog(&pothi, &fl!("cancel"));
    assert!(matches!(cancel[..], [Message::Import(ImportEvent::Close)]));
    send(&mut pothi, Message::Import(ImportEvent::Close));
    assert!(!pothi.import.is_active());
    assert!(!folder.path().join("projects/album").exists());

    // Escape gives the question up too.
    send(&mut pothi, chosen(None, vec![outside.join("album")]));
    let escaped = pothi.on_escape();
    drive(&mut pothi, escaped);
    assert!(pothi.dialog().is_none());
    assert!(!folder.path().join("album").exists());
}

#[test]
fn an_import_into_a_folder_gone_from_the_vault_waits_for_another() {
    let folder = notes();
    let (_home, outside) = outside();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    let gone = VaultPath::new("gone").unwrap();

    send(
        &mut pothi,
        Message::Import(ImportEvent::Chosen(
            Some(gone),
            vec![outside.join("Idea.md")],
        )),
    );

    assert!(dialog_shows(&pothi, &fl!("import-folder-gone")));
    assert!(click_in_dialog(&pothi, &fl!("import-confirm")).is_empty());
    send(&mut pothi, Message::Import(ImportEvent::Confirm));
    assert!(!folder.path().join("gone").exists());
    // With a folder the vault has, the import goes on.
    send(&mut pothi, Message::Import(ImportEvent::Folder(0)));
    send(&mut pothi, Message::Import(ImportEvent::Confirm));
    assert!(folder.path().join("Idea.md").exists());
}

#[test]
fn asking_what_to_import_changes_nothing_until_something_is_chosen() {
    let (_home, outside) = outside();
    // Without a vault there is nowhere to import into.
    let mut pothi = start(None);
    drop(pothi.update(Message::Import(ImportEvent::ChooseFiles)));
    import(&mut pothi, None, vec![outside.join("Idea.md")]);
    assert!(!pothi.import.is_active());

    let folder = notes();
    let mut pothi = start(Some(folder.path().join("plan.md")));
    // A portal call runs nothing until the runtime polls it, so the tasks
    // are dropped unrun and no chooser opens.
    drop(pothi.update(Message::Import(ImportEvent::ChooseFiles)));
    drop(pothi.update(Message::Import(ImportEvent::ChooseFolder)));
    pothi.menu_entry = Some(Entry {
        path: VaultPath::new("projects").unwrap(),
        kind: EntryKind::Folder,
        modified: None,
    });
    drop(pothi.update(Message::Entry(EntryAction::ImportFiles)));
    drop(pothi.update(Message::Entry(EntryAction::ImportFolder)));
    // Choosing nothing imports nothing, and no answer is waited for.
    import(&mut pothi, None, Vec::new());
    drop(pothi.update(Message::Import(ImportEvent::Choice(ClashChoice::KeepBoth))));
    assert!(!pothi.import.is_active());
    assert!(pothi.dialog().is_none());
    assert_eq!(
        listed_paths(&pothi),
        ["projects", "projects/old.md", "plan.md"]
    );
}

#[test]
fn a_report_names_some_of_what_was_left_out_and_counts_the_rest() {
    let folder = notes();
    let (_home, outside) = outside();
    for number in 0..LEFT_OUT_SHOWN + 3 {
        fs::write(outside.join(format!("album/{number}.pdf")), "").unwrap();
    }
    let mut pothi = start(Some(folder.path().to_path_buf()));

    import(&mut pothi, None, vec![outside.join("album")]);

    let left_out: usize = LEFT_OUT_SHOWN + 4;
    assert!(dialog_shows(
        &pothi,
        &fl!("import-left-out", count = left_out)
    ));
    assert!(dialog_shows(&pothi, &fl!("import-and-more", count = 4)));
    // Each is named from the folder that was chosen, not by its whole path.
    let unsupported = fl!("import-reason-unsupported");
    assert!(dialog_shows(
        &pothi,
        &fl!(
            "import-left-out-line",
            name = shown_path("album/0.pdf"),
            reason = unsupported
        )
    ));

    let reasons = [
        LeftOutReason::Hidden,
        LeftOutReason::Link,
        LeftOutReason::Unsupported,
        LeftOutReason::TooLarge,
        LeftOutReason::BadName,
        LeftOutReason::InsideVault,
        LeftOutReason::NameTaken,
        LeftOutReason::Failed("no permission".to_owned()),
    ];
    let mut told: Vec<String> = reasons.iter().map(left_out_reason).collect();
    assert!(told[7].contains("no permission"));
    told.sort();
    told.dedup();
    assert_eq!(told.len(), reasons.len());
}

#[test]
fn messages_that_arrive_with_nothing_to_act_on_change_nothing() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().join("plan.md")));

    // A file dialog's fields report after it closed, and the pointer moves
    // over the tree with nothing pressed.
    send(&mut pothi, Message::FormName("late".into()));
    send(&mut pothi, Message::FormFolder(1));
    send(&mut pothi, Message::TreeDrag(TreeDrag::Moved(10.0, 10.0)));

    assert!(pothi.form.is_none() && pothi.file_drag.is_none());
    assert_eq!(pothi.session.note().map(VaultPath::as_str), Some("plan.md"));
}

#[test]
fn a_click_on_an_image_in_the_tree_keeps_the_open_note() {
    let folder = notes();
    fs::write(folder.path().join("photo.png"), "png bytes").unwrap();
    let mut pothi = start(Some(folder.path().join("plan.md")));
    let image = entry_named(&pothi, "photo.png");

    send(&mut pothi, Message::EntryClicked(image));

    assert_eq!(pothi.session.note().map(VaultPath::as_str), Some("plan.md"));
    assert_eq!(pothi.session.document().text(), "plan");
}

#[test]
fn closing_the_password_dialog_while_a_vault_unlocks_gives_the_unlocking_up() {
    let (_home, folder, _key) = encrypted_notes();
    let mut pothi = start(Some(folder));
    pothi.stretching = Stretching::Minimal;
    type_secret(&mut pothi, Field::Password, "correct horse");
    let unlocking = pothi.update(Message::EncryptedVault(EncryptedVaultEvent::Password(
        PasswordEvent::Submit,
    )));

    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::Password(PasswordEvent::Cancel)),
    );
    drive(&mut pothi, unlocking);

    assert!(pothi.password_form.is_none());
    assert!(!pothi.has_encrypted_vault() && pothi.vault.is_none());
    assert_eq!(pothi.session.document().text(), WELCOME);
}

/// The message a menu's entry for an editor command sends.
fn editor_run(command: EditorCommand) -> Message {
    Message::Window(WindowEvent::Run(Command::Editor(command)))
}

/// Pothi with a note holding a table open, the caret in the first cell
/// under the table's header.
fn with_a_table() -> (TempDir, Pothi) {
    let folder = notes();
    let note = folder.path().join("table.md");
    fs::write(&note, "| a | b |\n|---|---|\n| 1 | 2 |").unwrap();
    let mut pothi = start(Some(note));
    send(
        &mut pothi,
        Message::Edit(Action::MoveTo {
            position: Position::new(2, 2),
            select: false,
        }),
    );
    (folder, pothi)
}

#[test]
fn a_choice_in_the_table_menu_changes_the_table() {
    let (_folder, mut pothi) = with_a_table();
    // The window builds with the menu for the caret's cell.
    drop(simulator(pothi.view()));
    let below = EditorCommand::Table(TableChange::Row(RowChange::InsertBelow));
    let picked = menu::Action::message(&Command::Editor(below));
    assert!(
        matches!(picked, Message::Window(WindowEvent::Run(Command::Editor(command))) if command == below)
    );
    send(&mut pothi, picked);
    assert_eq!(
        pothi.session.document().text(),
        "| a | b |\n|---|---|\n| 1 | 2 |\n|  |  |"
    );
    assert!(pothi.session.is_dirty());

    send(&mut pothi, editor_run(EditorCommand::ShowTableSource));
    assert!(!pothi.session.document().is_in_cell());
    // The table shows as text, and the menu greys the table's entries.
    drop(simulator(pothi.view()));
    // A command with nothing to act on does nothing: no heading to fold.
    let text = pothi.session.document().text();
    send(&mut pothi, editor_run(EditorCommand::ToggleFold));
    assert_eq!(pothi.session.document().text(), text);
}

#[test]
fn copy_and_cut_from_a_menu_take_the_selection() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().join("plan.md")));
    let text = pothi.session.document().text();
    // With nothing selected there is nothing to copy or cut.
    send(&mut pothi, editor_run(EditorCommand::Cut));
    assert_eq!(pothi.session.document().text(), text);
    send(&mut pothi, editor_run(EditorCommand::SelectAll));
    send(&mut pothi, editor_run(EditorCommand::Copy));
    assert_eq!(pothi.session.document().text(), text);
    send(&mut pothi, editor_run(EditorCommand::Cut));
    assert_eq!(pothi.session.document().text(), "");
    // A clipboard read never answers without a window, so the task a
    // paste makes is dropped unrun.
    drop(pothi.update(editor_run(EditorCommand::Paste)));
    // What a menu asks of libcosmic is passed on to it.
    send(
        &mut pothi,
        Message::Surface(cosmic::surface::Action::DestroyTooltipPopup),
    );
}

#[test]
fn the_header_holds_four_buttons_and_the_menu_bar() {
    let folder = notes();
    let pothi = start(Some(folder.path().join("plan.md")));
    // The bar comes last, so it folds before a button is cut off, and the
    // header holds them as one element, which keeps the bar's place.
    assert_eq!(pothi.header_buttons().len(), MENU_BAR + 1);
    assert_eq!(pothi.header_start().len(), 1);
    // The bar draws, and a press on it publishes nothing of Pothi's own:
    // its menus open in a popup.
    let messages = click_button(pothi.header_buttons(), MENU_BAR);
    assert!(
        messages
            .iter()
            .all(|message| matches!(message, Message::Surface(_))),
        "{messages:?}"
    );
    assert!(matches!(
        click_button(pothi.header_buttons(), FIND_NOTE)[..],
        [Message::OpenSwitcher]
    ));
    // Menus draw each command's shortcut from the keymap.
    assert!(
        pothi
            .key_binds
            .values()
            .any(|command| *command == Command::App(AppCommand::SaveNote))
    );
}

#[test]
fn the_view_menu_shows_and_hides_the_file_tree() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().join("plan.md")));
    let shown = pothi.core.nav_bar_active();
    let toggle = from_menu_bar(&pothi, AppCommand::ToggleFileTree).expect("always on offer");
    send(&mut pothi, toggle);
    assert_eq!(pothi.core.nav_bar_active(), !shown);
    assert_eq!(pothi.menu_state().shows_file_tree, !shown);
    send(
        &mut pothi,
        Message::Window(WindowEvent::Run(Command::App(AppCommand::ToggleFileTree))),
    );
    assert_eq!(pothi.core.nav_bar_active(), shown);
}

#[test]
fn the_help_menu_says_what_pothi_is() {
    let mut pothi = start(None);
    pothi.config_file = Some(PathBuf::from("/settings/pothi/config.toml"));
    let about = from_menu_bar(&pothi, AppCommand::ShowAbout).expect("always on offer");
    send(&mut pothi, about);
    assert!(dialog_shows(
        &pothi,
        &fl!("about-version", version = env!("CARGO_PKG_VERSION"))
    ));
    assert!(dialog_shows(
        &pothi,
        &fl!("about-config", path = "/settings/pothi/config.toml")
    ));
    for message in click_in_dialog(&pothi, &fl!("close")) {
        send(&mut pothi, message);
    }
    assert!(pothi.dialog().is_none());

    send(&mut pothi, Message::Window(WindowEvent::ShowAbout(true)));
    drop(pothi.on_escape());
    assert!(pothi.dialog().is_none(), "Escape closes it too");
}

#[test]
fn quit_from_the_menu_closes_pothi_and_the_edit_menu_undoes() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().join("plan.md")));
    type_text(&mut pothi, "more ");
    assert!(pothi.menu_state().can_save);
    send(&mut pothi, editor_run(EditorCommand::Undo));
    assert_eq!(pothi.session.document().text(), "plan");
    let quit = from_menu_bar(&pothi, AppCommand::Quit).expect("always on offer");
    assert!(send(&mut pothi, quit), "Pothi asks to exit");
}

/// The size the window is laid out at.
const WINDOW: Size = Size::new(1024.0, 768.0);

/// Lays the whole window out, header and all, over the widget state the
/// layout before left in `cache`, as the runtime does between messages.
fn lay_out_window(
    pothi: &Pothi,
    cache: user_interface::Cache,
    renderer: &mut cosmic::Renderer,
) -> user_interface::Cache {
    window_events(pothi, cache, renderer, Vec::new(), Point::ORIGIN, &[]).1
}

#[test]
fn the_window_lays_out_before_and_after_a_vault_opens() {
    let folder = notes();
    let mut pothi = start(None);
    let mut renderer = headless_renderer();
    let cache = lay_out_window(&pothi, user_interface::Cache::default(), &mut renderer);
    // Opening a vault adds the file tree's toggle to the header, before
    // the menu bar.
    send(
        &mut pothi,
        Message::FolderChosen(Some(folder.path().to_path_buf())),
    );
    assert!(pothi.vault.is_some());
    let cache = lay_out_window(&pothi, cache, &mut renderer);
    // And with the file tree hidden and the Context panel showing.
    send(&mut pothi, Message::Window(WindowEvent::ToggleFileTree));
    send(&mut pothi, Message::ShowContext(true));
    drop(lay_out_window(&pothi, cache, &mut renderer));
}

/// A renderer for laying the window out without showing it.
fn headless_renderer() -> cosmic::Renderer {
    executor::block_on(<cosmic::Renderer as Headless>::new(
        cosmic::font::default(),
        cosmic::iced::Pixels(14.0),
        // Named, or the renderer starts a GPU device first (D89).
        Some("tiny-skia"),
    ))
    .expect("a headless renderer")
}

/// Delivers `events` to the whole window, laid out over `cache`, with the
/// pointer at `point`, after running `operations` on its widgets as the
/// runtime does for a task. Returns the app messages the widgets
/// published and the widget state to lay out over next.
fn window_events(
    pothi: &Pothi,
    cache: user_interface::Cache,
    renderer: &mut cosmic::Renderer,
    operations: Vec<Box<dyn cosmic::iced::advanced::widget::Operation>>,
    point: Point,
    events: &[cosmic::iced::Event],
) -> (Vec<Message>, user_interface::Cache) {
    use cosmic::ApplicationExt as _;
    let mut ui = UserInterface::build(pothi.view_main(), WINDOW, cache, renderer);
    for mut operation in operations {
        ui.operate(renderer, operation.as_mut());
    }
    let mut published = Vec::new();
    ui.update(
        events,
        mouse::Cursor::Available(point),
        renderer,
        &mut cosmic::iced::advanced::clipboard::Null,
        &mut published,
    );
    let messages = published
        .into_iter()
        .filter_map(|action| match action {
            cosmic::Action::App(message) => Some(message),
            _ => None,
        })
        .collect();
    (messages, ui.into_cache())
}

#[test]
fn an_editor_command_from_the_menu_bar_hands_the_keyboard_back_to_the_note() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().join("inbox.md")));
    let mut renderer = headless_renderer();
    // A press on the status bar, as on the menu bar, takes the keyboard
    // from the note.
    let status_bar = Point::new(WINDOW.width / 2.0, WINDOW.height - 12.0);
    let (_, cache) = window_events(
        &pothi,
        user_interface::Cache::default(),
        &mut renderer,
        Vec::new(),
        status_bar,
        &iced_test::simulator::click().collect::<Vec<_>>(),
    );
    let typed = || iced_test::simulator::typewrite("x").collect::<Vec<_>>();
    let (messages, cache) = window_events(
        &pothi,
        cache,
        &mut renderer,
        Vec::new(),
        status_bar,
        &typed(),
    );
    assert!(messages.is_empty(), "{messages:?}");

    let task = pothi.update(Message::Window(WindowEvent::Run(Command::Editor(
        EditorCommand::SelectAll,
    ))));
    let stream = runtime::task::into_stream(task).expect("work to do");
    let operations = executor::block_on(stream.collect::<Vec<_>>())
        .into_iter()
        .filter_map(|action| match action {
            runtime::Action::Widget(operation) => Some(operation),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(operations.len(), 1);
    let (messages, _) = window_events(
        &pothi,
        cache,
        &mut renderer,
        operations,
        status_bar,
        &typed(),
    );
    assert!(
        matches!(&messages[..], [Message::Edit(Action::Insert(text))] if text == "x"),
        "{messages:?}"
    );
}

/// Starts Pothi on `folder` with its config file at `config_file`, read
/// as Pothi reads it at start.
fn start_with_config_file(folder: &TempDir, config_file: &Path) -> Pothi {
    let (config, config_problem) = config_file::load(Some(config_file));
    let flags = Flags {
        path: Some(folder.path().to_path_buf()),
        config,
        config_problem,
        last_place: None,
        state_file: None,
        config_file: Some(config_file.to_path_buf()),
        plugin_folder: None,
        keymap_preset: pothi_keymap::DEFAULT_PRESET,
    };
    let (mut pothi, task) = Pothi::init(Core::default(), flags);
    drive(&mut pothi, task);
    pothi
}

/// A press of `letter` with `modifiers` held.
fn chord_press(letter: &str, code: key::Code, modifiers: Modifiers) -> Message {
    Message::Key(keyboard::Event::KeyPressed {
        key: Key::Character(letter.into()),
        modified_key: Key::Character(letter.into()),
        physical_key: key::Physical::Code(code),
        location: keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    })
}

fn settings_event(event: SettingsEvent) -> Message {
    Message::Settings(event)
}

/// Whether the settings screen holds `wanted` as plain text, anywhere
/// down its list: the window is tall enough for every command's row.
fn settings_show(pothi: &Pothi, wanted: &str) -> bool {
    let settings = pothi.settings.as_ref().expect("the settings screen shows");
    let mut ui = Simulator::with_size(
        cosmic::iced::Settings::default(),
        Size::new(600.0, 8000.0),
        cosmic::iced::widget::column![pothi.settings_view(), pothi.settings_footer(settings)],
    );
    text_at(&mut ui, wanted).is_some()
}

const SAVE_NOTE: Command = Command::App(AppCommand::SaveNote);
const NEW_NOTE_COMMAND: Command = Command::App(AppCommand::NewNote);

#[test]
fn the_settings_screen_takes_the_context_panels_place_and_gives_it_back() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    send(&mut pothi, Message::ShowContext(true));
    assert!(pothi.shows_context_panel());

    send(
        &mut pothi,
        chord_press(",", key::Code::Comma, Modifiers::CTRL),
    );
    assert!(pothi.settings.is_some());
    assert!(pothi.core.show_context());
    assert!(!pothi.shows_context_panel());
    assert!(!pothi.menu_state().shows_context_panel);
    for shown in [
        "Editor",
        "Text size",
        "16",
        "Encrypted vaults",
        "Lock when left alone for",
        "Shortcuts: Pothi",
        "Save",
        "Ctrl+S",
        "Shortcuts: editing",
        "Shortcuts: tables",
        "Move a word left",
        "No shortcut",
    ] {
        assert!(settings_show(&pothi, shown), "{shown} is shown");
    }

    // The same shortcut closes it, and the drawer with it.
    send(
        &mut pothi,
        chord_press(",", key::Code::Comma, Modifiers::CTRL),
    );
    assert!(pothi.settings.is_none());
    assert!(!pothi.core.show_context());

    // The Context panel's button takes the drawer back from the settings.
    send(&mut pothi, Message::Window(WindowEvent::ShowSettings(true)));
    send(&mut pothi, Message::ShowContext(true));
    assert!(pothi.settings.is_none());
    assert!(pothi.shows_context_panel());
}

#[test]
fn a_setting_changed_in_the_screen_is_saved_in_the_config_file_and_used_at_once() {
    let folder = notes();
    let home = TempDir::new().unwrap();
    let file = home.path().join("pothi").join("config.toml");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(
        &file,
        "# mine\n[encrypted_vaults]\nlock_after_minutes = 7 # odd\n",
    )
    .unwrap();
    let mut pothi = start_with_config_file(&folder, &file);
    assert_eq!(pothi.idle_lock.minutes(), 7);
    send(&mut pothi, Message::Window(WindowEvent::ShowSettings(true)));

    send(&mut pothi, settings_event(SettingsEvent::TextSize(20)));
    assert_eq!(pothi.config.editor.text_size(), (20, None));
    assert!(settings_show(&pothi, "20"));
    // 1, 5, 7, 10, 15, 30: the sixth choice.
    send(&mut pothi, settings_event(SettingsEvent::LockAfter(5)));
    assert_eq!(pothi.idle_lock.minutes(), 30);
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "# mine\n[encrypted_vaults]\nlock_after_minutes = 30 # odd\n\n[editor]\ntext_size = 20\n"
    );
    assert_eq!(pothi.settings.as_ref().unwrap().notice(), None);
    assert_eq!(pothi.session.prompt(), None);
}

#[test]
fn a_shortcut_is_recorded_from_the_next_press_and_runs_its_command() {
    let folder = notes();
    let home = TempDir::new().unwrap();
    let file = home.path().join("config.toml");
    let mut pothi = start_with_config_file(&folder, &file);
    send(&mut pothi, Message::Window(WindowEvent::ShowSettings(true)));
    assert!(!pothi.records_a_shortcut());

    // The first Change button is Save's.
    let mut ui = simulator(pothi.settings_view());
    let change = text_at(&mut ui, "Change").expect("a Change button shows");
    press_at(&mut ui, change.center());
    let messages: Vec<Message> = ui.into_messages().collect();
    assert!(
        matches!(
            messages.as_slice(),
            [Message::Settings(SettingsEvent::Record(SAVE_NOTE))]
        ),
        "{messages:?}"
    );

    send(
        &mut pothi,
        settings_event(SettingsEvent::Record(NEW_NOTE_COMMAND)),
    );
    assert!(pothi.records_a_shortcut());
    assert!(settings_show(
        &pothi,
        "Press the new shortcut. Escape cancels."
    ));

    // A shortcut that runs another command is refused, and does not run.
    send(&mut pothi, ctrl("o", key::Code::KeyO));
    assert!(pothi.switcher.is_none());
    assert!(pothi.records_a_shortcut());
    let notice = pothi.settings.as_ref().unwrap().notice().unwrap().text();
    assert!(notice.contains("Find a note"), "{notice}");
    assert!(settings_show(&pothi, &notice));

    let ctrl_alt = Modifiers::CTRL | Modifiers::ALT;
    send(&mut pothi, chord_press("n", key::Code::KeyN, ctrl_alt));
    assert!(!pothi.records_a_shortcut());
    assert!(pothi.form.is_none(), "the press was the screen's");
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "[keymap.commands]\n\"note.new\" = [\"Ctrl+Alt+N\"]\n"
    );
    assert!(settings_show(&pothi, "Ctrl+Alt+N"));

    // The new shortcut runs the command, the old one nothing.
    send(&mut pothi, ctrl("n", key::Code::KeyN));
    assert!(pothi.form.is_none());
    send(&mut pothi, chord_press("n", key::Code::KeyN, ctrl_alt));
    assert_eq!(form_purpose(&pothi), Some(&Purpose::NewNote));
    send(&mut pothi, Message::FormCancel);

    // Back to the preset's shortcut.
    send(
        &mut pothi,
        settings_event(SettingsEvent::UsePreset(NEW_NOTE_COMMAND)),
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "[keymap.commands]\n");
    send(&mut pothi, ctrl("n", key::Code::KeyN));
    assert_eq!(form_purpose(&pothi), Some(&Purpose::NewNote));
    send(&mut pothi, Message::FormCancel);

    // And on no shortcut at all.
    send(
        &mut pothi,
        settings_event(SettingsEvent::Unbind(NEW_NOTE_COMMAND)),
    );
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "[keymap.commands]\n\"note.new\" = []\n"
    );
    send(&mut pothi, ctrl("n", key::Code::KeyN));
    assert!(pothi.form.is_none());
}

#[test]
fn escape_ends_the_wait_for_a_shortcut_and_leaves_the_screen_open() {
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    send(&mut pothi, Message::Window(WindowEvent::ShowSettings(true)));
    send(&mut pothi, settings_event(SettingsEvent::Record(SAVE_NOTE)));
    assert!(pothi.records_a_shortcut());
    let task = pothi.on_escape();
    drive(&mut pothi, task);
    assert!(!pothi.records_a_shortcut());
    assert!(pothi.settings.is_some());
    // A modifier pressed alone is no chord, and the wait goes on.
    send(&mut pothi, settings_event(SettingsEvent::Record(SAVE_NOTE)));
    send(
        &mut pothi,
        Message::Key(keyboard::Event::KeyPressed {
            key: Key::Named(key::Named::Control),
            modified_key: Key::Named(key::Named::Control),
            physical_key: key::Physical::Code(key::Code::ControlLeft),
            location: keyboard::Location::Left,
            modifiers: Modifiers::CTRL,
            text: None,
            repeat: false,
        }),
    );
    assert!(pothi.records_a_shortcut());
}

#[test]
fn a_change_that_cant_be_saved_changes_nothing_and_the_screen_says_why() {
    let folder = notes();
    // No config folder on this computer.
    let mut pothi = start(Some(folder.path().to_path_buf()));
    send(&mut pothi, Message::Window(WindowEvent::ShowSettings(true)));
    send(&mut pothi, settings_event(SettingsEvent::TextSize(20)));
    assert_eq!(pothi.config.editor.text_size(), (16, None));
    assert_eq!(
        pothi.settings.as_ref().unwrap().notice(),
        Some(&SettingsNotice::NoFile)
    );
    assert!(settings_show(
        &pothi,
        "This computer has no settings folder, so settings can't be saved."
    ));

    // A config file that is not TOML is left for the user to mend.
    let home = TempDir::new().unwrap();
    let file = home.path().join("config.toml");
    fs::write(&file, "[editor\n").unwrap();
    let mut pothi = start_with_config_file(&folder, &file);
    send(&mut pothi, Message::Answer(Answer::Cancel));
    send(&mut pothi, Message::Window(WindowEvent::ShowSettings(true)));
    send(&mut pothi, settings_event(SettingsEvent::TextSize(20)));
    assert_eq!(pothi.config.editor.text_size(), (16, None));
    assert_eq!(fs::read_to_string(&file).unwrap(), "[editor\n");
    let notice = pothi.settings.as_ref().unwrap().notice().unwrap().text();
    assert!(notice.starts_with("The setting was not saved."), "{notice}");
    assert!(notice.contains("config.toml"), "{notice}");
}

#[test]
fn a_saved_change_that_leaves_something_unusable_says_so() {
    let folder = notes();
    let home = TempDir::new().unwrap();
    let file = home.path().join("config.toml");
    // Find a note is moved onto Ctrl+N, which the preset gives New note.
    fs::write(
        &file,
        "[keymap.commands]\n\"note.new\" = []\n\"switcher.open\" = [\"Ctrl+N\"]\n",
    )
    .unwrap();
    let mut pothi = start_with_config_file(&folder, &file);
    assert_eq!(pothi.session.prompt(), None);
    send(&mut pothi, Message::Window(WindowEvent::ShowSettings(true)));
    send(
        &mut pothi,
        settings_event(SettingsEvent::UsePreset(NEW_NOTE_COMMAND)),
    );
    let notice = pothi.settings.as_ref().unwrap().notice().unwrap();
    assert!(matches!(notice, SettingsNotice::SetAside(_)), "{notice:?}");
    assert!(notice.text().contains("Ctrl+N"), "{}", notice.text());
}

/// A temporary folder holding a folder `notes` of readable notes, an
/// image and a file no vault takes; the folder's real path comes with it.
fn readable_notes() -> (TempDir, PathBuf) {
    let home = TempDir::new().unwrap();
    let old = fs::canonicalize(home.path()).unwrap().join("notes");
    fs::create_dir_all(old.join("sub")).unwrap();
    fs::write(old.join("plan.md"), "plan").unwrap();
    fs::write(old.join("sub/idea.md"), "idea").unwrap();
    fs::write(old.join("dot.png"), [0x89, b'P', b'N', b'G']).unwrap();
    fs::write(old.join("tickets.pdf"), "%PDF").unwrap();
    (home, old)
}

/// Chooses `old` as the folder to encrypt and gives the new vault its
/// password, so the vault is made, filled and checked.
fn encrypt(pothi: &mut Pothi, old: &Path) {
    pothi.stretching = Stretching::Minimal;
    send(
        pothi,
        Message::EncryptedVault(EncryptedVaultEvent::FolderToEncrypt(Some(
            old.to_path_buf(),
        ))),
    );
    type_secret(pothi, Field::Password, "correct horse");
    type_secret(pothi, Field::Confirmation, "correct horse");
    submit_password(pothi);
    send(
        pothi,
        Message::EncryptedVault(EncryptedVaultEvent::RecoveryKeyKept),
    );
}

/// How far the move of the encrypted folder's original to the trash is.
fn original_trash(pothi: &Pothi) -> OriginalTrash {
    match pothi.import.stage() {
        Some(Stage::Finished {
            original: Some(original),
            ..
        }) => original.trash.clone(),
        stage => panic!("no original in {stage:?}"),
    }
}

#[test]
fn a_folder_is_encrypted_into_a_new_vault_beside_it_checked_and_offered_the_trash() {
    let (_home, old) = readable_notes();
    let vault = old.parent().unwrap().join("notes-encrypted");
    let mut pothi = start(None);
    assert!(matches!(
        from_menu_bar(&pothi, AppCommand::EncryptFolder),
        Some(Message::EncryptedVault(EncryptedVaultEvent::EncryptFolder))
    ));
    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::FolderToEncrypt(None)),
    );
    assert!(pothi.password_form.is_none() && pothi.encrypting.is_none());

    pothi.stretching = Stretching::Minimal;
    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::FolderToEncrypt(Some(old.clone()))),
    );
    let form = pothi.password_form.as_ref().expect("a password is asked");
    assert_eq!(form.folder(), vault);
    let note = fl!("encrypt-password-note", folder = old.display().to_string());
    assert!(dialog_shows(&pothi, &note));
    assert!(!vault.exists(), "nothing is made before the password");

    type_secret(&mut pothi, Field::Password, "correct horse");
    type_secret(&mut pothi, Field::Confirmation, "correct horse");
    submit_password(&mut pothi);
    assert!(pothi.has_encrypted_vault());
    assert_eq!(
        pothi.vault.as_ref().map(Vault::folder),
        Some(vault.as_path())
    );
    assert!(pothi.encrypting.is_none());
    // The recovery key shows first, over the report.
    assert!(pothi.recovery_key.is_some());
    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::RecoveryKeyKept),
    );

    // The vault holds the folder's notes and image under the same paths.
    let listed: Vec<String> = pothi
        .explorer
        .tree()
        .entries()
        .iter()
        .map(|entry| entry.path.to_string())
        .collect();
    assert_eq!(listed, ["sub", "sub/idea.md", "dot.png", "plan.md"]);
    let count: usize = 3;
    assert!(dialog_shows(&pothi, &fl!("encrypt-finished")));
    assert!(dialog_shows(
        &pothi,
        &fl!("encrypt-check-passed", count = count)
    ));
    assert!(dialog_shows(&pothi, &fl!("encrypt-trash-offer")));
    let left_out: usize = 1;
    assert!(dialog_shows(
        &pothi,
        &fl!("encrypt-trash-left-out", count = left_out)
    ));
    // Nothing of the old folder changed, and nothing readable is in the vault.
    assert_eq!(fs::read_to_string(old.join("plan.md")).unwrap(), "plan");
    assert!(!vault.join("plan.md").exists());

    let pressed = click_in_dialog(&pothi, &fl!("encrypt-move-to-trash"));
    assert!(matches!(
        pressed[..],
        [Message::Import(ImportEvent::TrashOriginal)]
    ));
    // The folder is gone before the trash is asked, so the real trash is
    // never reached: the move fails and is offered again.
    let aside = old.with_file_name("aside");
    fs::rename(&old, &aside).unwrap();
    send(&mut pothi, Message::Import(ImportEvent::TrashOriginal));
    let OriginalTrash::Failed(reason) = original_trash(&pothi) else {
        panic!("the move failed");
    };
    assert!(dialog_shows(
        &pothi,
        &fl!("encrypt-trash-failed", reason = reason.as_str())
    ));
    assert!(dialog_shows(&pothi, &fl!("encrypt-move-to-trash")));

    // A move under way waits; once done, the report says where the notes are.
    assert!(pothi.import.trash_original().is_some());
    assert!(dialog_shows(&pothi, &fl!("encrypt-trash-moving")));
    assert!(!dialog_shows(&pothi, &fl!("encrypt-move-to-trash")));
    send(
        &mut pothi,
        Message::Import(ImportEvent::OriginalTrashed(Ok(()))),
    );
    assert_eq!(original_trash(&pothi), OriginalTrash::Moved);
    assert!(dialog_shows(&pothi, &fl!("encrypt-trash-moved")));
    send(&mut pothi, Message::Import(ImportEvent::Close));
    assert!(pothi.dialog().is_none());
    assert_eq!(fs::read_to_string(aside.join("plan.md")).unwrap(), "plan");
}

#[cfg(unix)]
#[test]
fn a_copy_that_is_not_the_same_keeps_the_old_folder_from_the_trash() {
    use std::os::unix::fs::PermissionsExt;
    let (_home, old) = readable_notes();
    // A note that can't be read is not in the vault, so the check fails.
    let closed = old.join("closed.md");
    fs::write(&closed, "closed").unwrap();
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
    let mut pothi = start(None);
    encrypt(&mut pothi, &old);
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o600)).unwrap();

    let count: usize = 1;
    assert!(dialog_shows(
        &pothi,
        &fl!("encrypt-check-failed", count = count)
    ));
    assert!(dialog_shows(&pothi, "closed.md"));
    assert!(!dialog_shows(&pothi, &fl!("encrypt-move-to-trash")));
    send(&mut pothi, Message::Import(ImportEvent::TrashOriginal));
    assert_eq!(original_trash(&pothi), OriginalTrash::NotAsked);
    assert_eq!(fs::read_to_string(old.join("plan.md")).unwrap(), "plan");
}

#[test]
fn a_folder_that_cannot_be_encrypted_is_refused_before_a_password_is_asked() {
    let (home, old) = readable_notes();
    let mut pothi = start(None);
    let choose = |folder: PathBuf| {
        Message::EncryptedVault(EncryptedVaultEvent::FolderToEncrypt(Some(folder)))
    };
    send(&mut pothi, choose(old.join("missing")));
    assert!(pothi.password_form.is_none() && pothi.encrypting.is_none());
    assert!(pothi.session.error().is_some());
    send(&mut pothi, Message::Dismiss(Notice::Error));

    // An encrypted vault is not encrypted again.
    encrypt(&mut pothi, &old);
    send(&mut pothi, Message::Import(ImportEvent::Close));
    let vault = old.with_file_name("notes-encrypted");
    send(&mut pothi, choose(vault.clone()));
    assert!(pothi.password_form.is_none());
    let refused = fl!(
        "encrypt-already-encrypted",
        folder = vault.display().to_string()
    );
    assert_eq!(pothi.session.error(), Some(refused.as_str()));
    send(&mut pothi, Message::Dismiss(Notice::Error));

    // A second run takes the next free name, and cancelling it forgets it.
    send(&mut pothi, choose(old.clone()));
    let asked = pothi
        .password_form
        .as_ref()
        .map(|form| form.folder().to_path_buf());
    assert_eq!(asked, Some(old.with_file_name("notes-encrypted-2")));
    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::Password(PasswordEvent::Cancel)),
    );
    assert!(pothi.encrypting.is_none());

    // A new, empty vault made the usual way takes nothing from the folder.
    send(&mut pothi, choose(old.clone()));
    let fresh = fs::canonicalize(home.path())
        .unwrap()
        .join("notes-encrypted-2");
    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::FolderChosen(Some(fresh))),
    );
    assert!(pothi.encrypting.is_none());
    type_secret(&mut pothi, Field::Password, "correct horse");
    type_secret(&mut pothi, Field::Confirmation, "correct horse");
    submit_password(&mut pothi);
    assert!(pothi.import.stage().is_none());
    assert_eq!(pothi.explorer.tree().entries(), []);
}

#[test]
fn a_check_of_copies_shows_how_far_it_is_and_stops_when_asked() {
    let mut pothi = start(None);
    let run = pothi
        .import
        .copy_whole(PathBuf::from("/outside/Old"))
        .unwrap();
    assert!(pothi.import.finish(run.ticket, ImportReport::default()));
    let (check, _) = pothi.import.checking().unwrap();
    let progress = |count: usize| fl!("encrypt-checking-progress", count = count);
    assert!(dialog_shows(&pothi, &fl!("encrypt-checking")));
    assert!(dialog_shows(&pothi, &progress(0)));
    send(
        &mut pothi,
        Message::Import(ImportEvent::CheckProgress(check.ticket, 64)),
    );
    assert!(dialog_shows(&pothi, &progress(64)));

    let pressed = click_in_dialog(&pothi, &fl!("import-stop"));
    assert!(matches!(pressed[..], [Message::Import(ImportEvent::Stop)]));
    send(&mut pothi, Message::Import(ImportEvent::Stop));
    assert!(dialog_shows(&pothi, &fl!("import-stopping")));
    send(
        &mut pothi,
        Message::Import(ImportEvent::Checked(check.ticket, None)),
    );
    assert!(dialog_shows(&pothi, &fl!("import-stopped")));
    assert!(dialog_shows(&pothi, &fl!("encrypt-not-checked")));
    assert!(!dialog_shows(&pothi, &fl!("encrypt-move-to-trash")));
}

/// A folder outside every vault, in `home`, to export into.
fn export_folder(home: &TempDir) -> PathBuf {
    let outside = fs::canonicalize(home.path()).unwrap().join("outside");
    fs::create_dir(&outside).unwrap();
    outside
}

fn export_event(event: ExportEvent) -> Message {
    Message::Export(event)
}

#[test]
fn a_vault_is_exported_as_plain_files_once_the_user_confirms() {
    let (home, old) = readable_notes();
    let outside = export_folder(&home);
    let mut pothi = start(None);
    assert!(from_menu_bar(&pothi, AppCommand::ExportVault).is_none());
    encrypt(&mut pothi, &old);
    send(&mut pothi, Message::Import(ImportEvent::Close));
    assert!(matches!(
        from_menu_bar(&pothi, AppCommand::ExportVault),
        Some(Message::Export(ExportEvent::ChooseForVault))
    ));
    // The desktop's chooser is never opened here: its task is dropped unrun.
    drop(pothi.update(export_event(ExportEvent::ChooseForVault)));
    send(&mut pothi, export_event(ExportEvent::Into(None, None)));
    assert!(pothi.dialog().is_none());

    send(
        &mut pothi,
        export_event(ExportEvent::Into(None, Some(outside.clone()))),
    );
    let target = outside.join("notes-encrypted-exported");
    assert!(dialog_shows(&pothi, &fl!("export-confirm-title")));
    assert!(dialog_shows(
        &pothi,
        &fl!("export-confirm-body", target = target.display().to_string())
    ));
    assert!(dialog_shows(&pothi, &fl!("export-readable")));
    assert!(dialog_shows(&pothi, &fl!("export-keeps")));
    assert!(!target.exists(), "nothing is written before the answer");
    // One export at a time.
    assert!(from_menu_bar(&pothi, AppCommand::ExportVault).is_none());
    drop(pothi.update(export_event(ExportEvent::ChooseForVault)));

    let pressed = click_in_dialog(&pothi, &fl!("export-confirm"));
    assert!(matches!(
        pressed[..],
        [Message::Export(ExportEvent::Confirm)]
    ));
    send(&mut pothi, export_event(ExportEvent::Confirm));
    assert!(dialog_shows(&pothi, &fl!("export-finished")));
    let (notes, images, folders): (usize, usize, usize) = (2, 1, 2);
    assert!(dialog_shows(
        &pothi,
        &fl!(
            "export-summary",
            notes = notes,
            images = images,
            folders = folders
        )
    ));
    assert!(dialog_shows(
        &pothi,
        &fl!("export-to", target = target.display().to_string())
    ));
    assert_eq!(fs::read_to_string(target.join("plan.md")).unwrap(), "plan");
    assert_eq!(
        fs::read_to_string(target.join("sub/idea.md")).unwrap(),
        "idea"
    );
    assert_eq!(
        fs::read(target.join("dot.png")).unwrap(),
        [0x89, b'P', b'N', b'G']
    );
    // The vault keeps what it holds.
    assert_eq!(pothi.explorer.tree().entries().len(), 4);
    send(&mut pothi, export_event(ExportEvent::Close));
    assert!(pothi.dialog().is_none());
}

#[test]
fn an_entry_is_exported_from_its_menu_and_escape_gives_the_question_up() {
    let folder = notes();
    let home = TempDir::new().unwrap();
    let outside = export_folder(&home);
    let mut pothi = start(Some(folder.path().to_path_buf()));
    // The desktop's chooser is never opened here: its task is dropped unrun.
    drop(menu_task(&mut pothi, "projects", EntryAction::Export));
    let projects = VaultPath::new("projects").unwrap();
    let into = |what: &VaultPath| {
        export_event(ExportEvent::Into(Some(what.clone()), Some(outside.clone())))
    };
    send(&mut pothi, into(&projects));
    let target = outside.join("projects");
    assert!(dialog_shows(
        &pothi,
        &fl!("export-confirm-body", target = target.display().to_string())
    ));
    // A plain vault's files are readable already.
    assert!(!dialog_shows(&pothi, &fl!("export-readable")));
    let task = pothi.on_escape();
    drive(&mut pothi, task);
    assert!(pothi.dialog().is_none());
    assert!(!target.exists());

    send(&mut pothi, into(&projects));
    send(&mut pothi, export_event(ExportEvent::Confirm));
    assert!(target.join("old.md").is_file());
    let task = pothi.on_escape();
    drive(&mut pothi, task);
    assert!(pothi.dialog().is_none(), "escape closes the report");

    // An entry that left the vault, and a folder inside the vault, are
    // refused with the reason.
    send(&mut pothi, into(&VaultPath::new("gone.md").unwrap()));
    let reason = pothi.session.error().expect("the refusal shows").to_owned();
    assert!(reason.contains("gone.md"), "{reason}");
    assert!(pothi.dialog().is_none());
    send(&mut pothi, Message::Dismiss(Notice::Error));
    let inside = folder.path().join("projects");
    send(
        &mut pothi,
        export_event(ExportEvent::Into(None, Some(inside))),
    );
    assert_eq!(
        pothi.session.error(),
        Some(fl!("export-inside-vault").as_str())
    );
}

#[test]
fn an_export_shows_how_far_it_is_stops_when_asked_and_lists_what_it_did_not_write() {
    let folder = notes();
    let home = TempDir::new().unwrap();
    let outside = export_folder(&home);
    let mut pothi = start(Some(folder.path().to_path_buf()));
    let vault = pothi.vault.clone().unwrap();
    let export = Export::of(vault, None, &outside).unwrap();
    assert!(pothi.export.propose(export));
    let (run, _) = pothi.export.confirm().unwrap();
    let progress = |count: usize| fl!("exporting-progress", count = count);
    assert!(dialog_shows(&pothi, &fl!("exporting")));
    assert!(dialog_shows(&pothi, &progress(0)));
    send(
        &mut pothi,
        export_event(ExportEvent::Progress(run.ticket, 64)),
    );
    assert!(dialog_shows(&pothi, &progress(64)));

    let pressed = click_in_dialog(&pothi, &fl!("import-stop"));
    assert!(matches!(pressed[..], [Message::Export(ExportEvent::Stop)]));
    send(&mut pothi, export_event(ExportEvent::Stop));
    assert!(dialog_shows(&pothi, &fl!("import-stopping")));
    // Escape leaves the writing to its Stop button.
    let task = pothi.on_escape();
    drive(&mut pothi, task);
    assert!(pothi.export.is_active());

    let not_written = (0..3)
        .map(|number| pothi_vault::NotWritten {
            place: outside.join(format!("note-{number}.md")),
            reason: "no room".to_owned(),
        })
        .collect();
    let report = ExportReport {
        notes: 1,
        not_written,
        not_written_count: 60,
        ..ExportReport::default()
    };
    send(
        &mut pothi,
        export_event(ExportEvent::Finished(run.ticket, report)),
    );
    assert!(dialog_shows(&pothi, &fl!("export-stopped")));
    let count: usize = 60;
    assert!(dialog_shows(
        &pothi,
        &fl!("export-not-written", count = count)
    ));
    let line = fl!(
        "export-not-written-line",
        name = outside.join("note-0.md").display().to_string(),
        reason = "no room"
    );
    assert!(dialog_shows(&pothi, &line));
    let more: usize = 57;
    assert!(dialog_shows(&pothi, &fl!("import-and-more", count = more)));
}

#[test]
fn an_export_ends_with_its_vault_and_nothing_is_planned_without_one() {
    let (home, old) = readable_notes();
    let outside = export_folder(&home);
    let mut pothi = start(None);
    // With no vault there is nothing to export.
    drop(pothi.update(export_event(ExportEvent::ChooseForVault)));
    send(
        &mut pothi,
        export_event(ExportEvent::Into(None, Some(outside.clone()))),
    );
    assert!(pothi.dialog().is_none() && pothi.session.error().is_none());

    encrypt(&mut pothi, &old);
    send(&mut pothi, Message::Import(ImportEvent::Close));
    let planned = Export::of(pothi.vault.clone().unwrap(), None, &outside).unwrap();
    send(
        &mut pothi,
        export_event(ExportEvent::Into(None, Some(outside.clone()))),
    );
    assert!(pothi.export.is_active());
    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::Lock),
    );
    assert!(!pothi.has_encrypted_vault());
    assert!(!pothi.export.is_active(), "a locked vault exports nothing");
    // A plan that arrives after the vault locked is dropped.
    send(&mut pothi, export_event(ExportEvent::Planned(Ok(planned))));
    assert!(!pothi.export.is_active());
    send(&mut pothi, export_event(ExportEvent::Confirm));
    assert!(!outside.join("notes-encrypted-exported").exists());
}

/// Pothi with a note open that holds "two" in three places, one of them
/// with a capital.
fn searched_note() -> (TempDir, Pothi) {
    let folder = TempDir::new().unwrap();
    let note = folder.path().join("words.md");
    fs::write(&note, "one two\ntwo one\n\nTwo").unwrap();
    let pothi = start(Some(note));
    (folder, pothi)
}

/// Sends `event` to the search in the open note.
fn search(pothi: &mut Pothi, event: SearchEvent) {
    send(pothi, Message::Search(event));
}

/// Where the open note's selection lies, as its line and bytes.
fn selected(pothi: &Pothi) -> Option<(usize, usize, usize)> {
    let (start, end) = pothi.session.document().selection()?;
    assert_eq!(start.line, end.line);
    Some((start.line, start.byte, end.byte))
}

/// What the search bar tells at place `place` of `count`. Fluent wraps
/// each number in isolation marks.
fn tally_at(place: usize, count: usize) -> String {
    format!("\u{2068}{place}\u{2069} of \u{2068}{count}\u{2069}")
}

/// A press of F3 with `modifiers` held, as no widget took it.
fn f3(modifiers: Modifiers) -> Message {
    chord(Key::Named(key::Named::F3), key::Code::F3, modifiers)
}

/// A key press some widget took.
fn taken(key: Key, code: key::Code, modifiers: Modifiers) -> Message {
    match chord(key, code, modifiers) {
        Message::Key(press) => Message::TakenKey(press),
        _ => unreachable!("chord makes key messages"),
    }
}

/// What the search bar's parts publish when pressed one after another
/// along the row at height `y`, each message once.
fn pressed_along(pothi: &Pothi, y: f32) -> Vec<String> {
    let mut published = Vec::new();
    for step in 0..100_u16 {
        let mut ui = simulator(pothi.search_bar());
        press_at(&mut ui, Point::new(4.0 + 8.0 * f32::from(step), y));
        for message in ui.into_messages() {
            let message = format!("{message:?}");
            if published.last() != Some(&message) {
                published.push(message);
            }
        }
    }
    published
}

/// The height at which `text` shows in the search bar.
fn bar_row_of(pothi: &Pothi, text: &str) -> f32 {
    let mut ui = simulator(pothi.search_bar());
    text_at(&mut ui, text)
        .unwrap_or_else(|| panic!("the bar shows {text}"))
        .center()
        .y
}

#[test]
fn ctrl_f_shows_the_search_bar_and_typing_selects_the_first_place() {
    let (_folder, mut pothi) = searched_note();
    assert!(!pothi.search.is_shown());
    send(&mut pothi, ctrl("f", key::Code::KeyF));
    assert!(pothi.search.is_shown());
    assert!(!pothi.search.replaces());
    assert_eq!(selected(&pothi), None);

    search(&mut pothi, SearchEvent::Query("two".into()));
    assert_eq!(selected(&pothi), Some((0, 4, 7)));
    assert_eq!(pothi.search.marks().len(), 3);
    let mut ui = simulator(pothi.view());
    assert!(text_at(&mut ui, &tally_at(1, 3)).is_some());
    drop(ui);
    // Selecting is no change to the note.
    assert!(!pothi.session.is_dirty());

    // The bar's field lets Escape through, which closes the bar.
    let task = pothi.on_escape();
    drive(&mut pothi, task);
    assert!(!pothi.search.is_shown());
    assert_eq!(pothi.search.query(), "two");
    let mut ui = simulator(pothi.view());
    assert!(text_at(&mut ui, &tally_at(1, 3)).is_none());
}

#[test]
fn text_the_note_lacks_says_so_and_moves_nothing() {
    let (_folder, mut pothi) = searched_note();
    search(&mut pothi, SearchEvent::Show { replaces: true });
    search(&mut pothi, SearchEvent::Query("three".into()));
    assert_eq!(selected(&pothi), None);
    let mut ui = simulator(pothi.view());
    assert!(text_at(&mut ui, "No results").is_some());
    drop(ui);
    search(&mut pothi, SearchEvent::Step(Step::Next));
    search(&mut pothi, SearchEvent::Replace);
    search(&mut pothi, SearchEvent::ReplaceAll);
    assert_eq!(selected(&pothi), None);
    assert!(!pothi.session.is_dirty());
    // Nothing to step to, replace or replace all: those parts are off.
    let row = bar_row_of(&pothi, "No results");
    assert_eq!(
        pressed_along(&pothi, row),
        [
            "Search(ToggleReplaces)",
            "Search(Toggle(Case))",
            "Search(Toggle(WholeWords))",
            "Search(Toggle(Pattern))",
            "Search(Close)"
        ]
    );
    let row = bar_row_of(&pothi, "Replace all");
    assert_eq!(pressed_along(&pothi, row), Vec::<String>::new());
}

#[test]
fn f3_steps_through_the_places_and_with_shift_steps_back() {
    let (_folder, mut pothi) = searched_note();
    // With nothing looked for yet, the key asks for the text.
    send(&mut pothi, f3(Modifiers::empty()));
    assert!(pothi.search.is_shown());
    assert_eq!(selected(&pothi), None);

    search(&mut pothi, SearchEvent::Query("two".into()));
    assert_eq!(selected(&pothi), Some((0, 4, 7)));
    send(&mut pothi, f3(Modifiers::empty()));
    assert_eq!(selected(&pothi), Some((1, 0, 3)));
    send(&mut pothi, f3(Modifiers::empty()));
    assert_eq!(selected(&pothi), Some((3, 0, 3)));
    send(&mut pothi, f3(Modifiers::empty()));
    assert_eq!(selected(&pothi), Some((0, 4, 7)));
    send(&mut pothi, f3(Modifiers::SHIFT));
    assert_eq!(selected(&pothi), Some((3, 0, 3)));

    // The keys go on with the text looked for once the bar is closed.
    search(&mut pothi, SearchEvent::Close);
    assert!(!pothi.search.is_shown());
    send(&mut pothi, f3(Modifiers::empty()));
    assert_eq!(selected(&pothi), Some((0, 4, 7)));
    assert!(!pothi.search.is_shown());
}

#[test]
fn the_case_of_letters_counts_once_its_switch_is_on() {
    let (_folder, mut pothi) = searched_note();
    search(&mut pothi, SearchEvent::Show { replaces: false });
    search(&mut pothi, SearchEvent::Query("Two".into()));
    assert_eq!(pothi.search.marks().len(), 3);
    assert_eq!(selected(&pothi), Some((0, 4, 7)));
    search(&mut pothi, SearchEvent::Toggle(MatchSwitch::Case));
    assert!(pothi.search.matching().has(MatchSwitch::Case));
    assert_eq!(pothi.search.marks().len(), 1);
    assert_eq!(selected(&pothi), Some((3, 0, 3)));
}

#[test]
fn whole_words_and_patterns_have_switches_and_a_bad_pattern_is_told() {
    let (_folder, mut pothi) = searched_note();
    search(&mut pothi, SearchEvent::Show { replaces: false });
    search(&mut pothi, SearchEvent::Query("t".into()));
    assert_eq!(pothi.search.marks().len(), 3);
    search(&mut pothi, SearchEvent::Toggle(MatchSwitch::WholeWords));
    assert_eq!(pothi.search.marks().len(), 0);
    search(&mut pothi, SearchEvent::Toggle(MatchSwitch::WholeWords));

    search(&mut pothi, SearchEvent::Toggle(MatchSwitch::Pattern));
    search(&mut pothi, SearchEvent::Query("^t.o".into()));
    assert_eq!(selected(&pothi), Some((1, 0, 3)));
    assert_eq!(pothi.search.marks().len(), 2);

    search(&mut pothi, SearchEvent::Query("(".into()));
    assert_eq!(pothi.search.marks().len(), 0);
    bar_row_of(&pothi, "Not a valid pattern");
}

#[test]
fn keys_the_bars_fields_take_still_run_the_searchs_shortcuts() {
    let (_folder, mut pothi) = searched_note();
    search(&mut pothi, SearchEvent::Show { replaces: false });
    search(&mut pothi, SearchEvent::Query("two".into()));
    let g = || Key::Character("g".into());
    send(&mut pothi, taken(g(), key::Code::KeyG, Modifiers::CTRL));
    assert_eq!(selected(&pothi), Some((1, 0, 3)));
    send(
        &mut pothi,
        taken(g(), key::Code::KeyG, Modifiers::CTRL | Modifiers::SHIFT),
    );
    assert_eq!(selected(&pothi), Some((0, 4, 7)));
    send(
        &mut pothi,
        taken(Key::Character("h".into()), key::Code::KeyH, Modifiers::CTRL),
    );
    assert!(pothi.search.replaces());

    // A key that is no shortcut stays the field's.
    send(
        &mut pothi,
        taken(
            Key::Character("x".into()),
            key::Code::KeyX,
            Modifiers::empty(),
        ),
    );
    assert_eq!(selected(&pothi), Some((0, 4, 7)));
    send(
        &mut pothi,
        Message::TakenKey(keyboard::Event::ModifiersChanged(Modifiers::CTRL)),
    );
    assert!(pothi.search.is_shown());

    // Escape that the note took closes the bar too.
    send(
        &mut pothi,
        taken(
            Key::Named(key::Named::Escape),
            key::Code::Escape,
            Modifiers::empty(),
        ),
    );
    assert!(!pothi.search.is_shown());
}

#[test]
fn a_shortcut_pressed_in_a_field_runs_its_command() {
    let (_folder, mut pothi) = searched_note();
    // The file tree's filter holds the keyboard and takes every key: the
    // quick switcher opens all the same, and with it open, a dialog, the
    // field's keys run nothing more.
    let o = || taken(Key::Character("o".into()), key::Code::KeyO, Modifiers::CTRL);
    send(&mut pothi, o());
    assert!(pothi.switcher.is_some());
    send(
        &mut pothi,
        taken(Key::Character("f".into()), key::Code::KeyF, Modifiers::CTRL),
    );
    assert!(!pothi.search.is_shown());

    // Escape a widget took closes nothing but the search bar. A press
    // outside the switcher closed it first.
    send(&mut pothi, Message::Switcher(SwitcherEvent::Pressed));
    send(
        &mut pothi,
        taken(
            Key::Named(key::Named::Escape),
            key::Code::Escape,
            Modifiers::empty(),
        ),
    );
    assert!(pothi.switcher.is_none() && !pothi.search.is_shown());
}

#[test]
fn a_dialog_keeps_the_keyboard_from_the_search() {
    let (_folder, mut pothi) = searched_note();
    send(&mut pothi, Message::NewNote);
    assert!(pothi.form.is_some());
    send(&mut pothi, ctrl("f", key::Code::KeyF));
    assert!(!pothi.search.is_shown());

    send(&mut pothi, Message::FormCancel);
    search(&mut pothi, SearchEvent::Show { replaces: false });
    search(&mut pothi, SearchEvent::Query("two".into()));
    send(&mut pothi, Message::NewNote);
    send(
        &mut pothi,
        taken(Key::Character("g".into()), key::Code::KeyG, Modifiers::CTRL),
    );
    assert_eq!(selected(&pothi), Some((0, 4, 7)));
    // Escape closes the dialog first, then the bar.
    let task = pothi.on_escape();
    drive(&mut pothi, task);
    assert!(pothi.form.is_none());
    assert!(pothi.search.is_shown());
    let task = pothi.on_escape();
    drive(&mut pothi, task);
    assert!(!pothi.search.is_shown());
}

#[test]
fn replacing_writes_the_text_in_and_undoes_in_one_step() {
    let (_folder, mut pothi) = searched_note();
    send(&mut pothi, ctrl("h", key::Code::KeyH));
    assert!(pothi.search.is_shown());
    assert!(pothi.search.replaces());
    search(&mut pothi, SearchEvent::Query("two".into()));
    search(&mut pothi, SearchEvent::Replacement("2".into()));
    assert_eq!(pothi.search.replacement(), "2");

    search(&mut pothi, SearchEvent::Replace);
    assert_eq!(pothi.session.document().text(), "one 2\ntwo one\n\nTwo");
    assert_eq!(selected(&pothi), Some((1, 0, 3)));
    assert!(pothi.session.is_dirty());

    // From a caret on no place, Replace only goes to the next one.
    send(
        &mut pothi,
        Message::Edit(Action::MoveTo {
            position: Position::new(0, 0),
            select: false,
        }),
    );
    search(&mut pothi, SearchEvent::Replace);
    assert_eq!(pothi.session.document().text(), "one 2\ntwo one\n\nTwo");
    assert_eq!(selected(&pothi), Some((1, 0, 3)));

    search(&mut pothi, SearchEvent::ReplaceAll);
    assert_eq!(pothi.session.document().text(), "one 2\n2 one\n\n2");
    assert_eq!(pothi.search.marks().len(), 0);
    send(&mut pothi, Message::Edit(Action::Undo));
    assert_eq!(pothi.session.document().text(), "one 2\ntwo one\n\nTwo");
    assert_eq!(pothi.search.marks().len(), 2);
}

#[test]
fn the_search_bars_parts_publish_what_they_do() {
    let (_folder, mut pothi) = searched_note();
    search(&mut pothi, SearchEvent::Show { replaces: false });
    search(&mut pothi, SearchEvent::Query("two".into()));
    let row = bar_row_of(&pothi, &tally_at(1, 3));
    assert_eq!(
        pressed_along(&pothi, row),
        [
            "Search(ToggleReplaces)",
            "Search(Toggle(Case))",
            "Search(Toggle(WholeWords))",
            "Search(Toggle(Pattern))",
            "Search(Step(Previous))",
            "Search(Step(Next))",
            "Search(Close)"
        ]
    );

    search(&mut pothi, SearchEvent::ToggleReplaces);
    assert!(pothi.search.replaces());
    let row = bar_row_of(&pothi, "Replace all");
    assert_eq!(
        pressed_along(&pothi, row),
        ["Search(Replace)", "Search(ReplaceAll)"]
    );
    search(&mut pothi, SearchEvent::ToggleReplaces);
    assert!(!pothi.search.replaces());
}

#[test]
fn the_bars_fields_publish_what_is_typed_and_their_keys() {
    let (_folder, mut pothi) = searched_note();
    search(&mut pothi, SearchEvent::Show { replaces: true });
    search(&mut pothi, SearchEvent::Query("two".into()));
    let published = |row: f32| {
        let mut ui = simulator(pothi.search_bar());
        press_at(&mut ui, Point::new(200.0, row));
        ui.typewrite("x");
        ui.simulate([named_key(key::Named::Enter), named_key(key::Named::Tab)]);
        ui.into_messages()
            .map(|message| format!("{message:?}"))
            .collect::<Vec<_>>()
    };
    let typed = published(bar_row_of(&pothi, &tally_at(1, 3)));
    assert_eq!(typed.len(), 3, "{typed:?}");
    assert!(typed[0].starts_with("Search(Query("), "{typed:?}");
    assert_eq!(typed[1..], ["Search(Step(Next))", "Search(Tab(Query))"]);

    let typed = published(bar_row_of(&pothi, "Replace all"));
    assert_eq!(typed.len(), 3, "{typed:?}");
    assert!(typed[0].starts_with("Search(Replacement("), "{typed:?}");
    assert_eq!(typed[1..], ["Search(Replace)", "Search(Tab(Replacement))"]);

    // Tab leads from one field to the other; the tasks only move focus.
    search(&mut pothi, SearchEvent::Tab(SearchField::Query));
    search(&mut pothi, SearchEvent::Tab(SearchField::Replacement));
    search(&mut pothi, SearchEvent::ToggleReplaces);
    search(&mut pothi, SearchEvent::Tab(SearchField::Query));
    assert!(pothi.search.is_shown());
}

#[test]
fn keys_widgets_took_are_listened_to() {
    let press = |named| match named_key(named) {
        Event::Keyboard(press) => press,
        _ => unreachable!("named_key makes key events"),
    };
    let window = window::Id::unique();
    let taken = taken_key(
        Event::Keyboard(press(key::Named::Escape)),
        event::Status::Captured,
        window,
    );
    assert!(
        matches!(
            taken,
            Some(Message::TakenKey(keyboard::Event::KeyPressed { .. }))
        ),
        "{taken:?}"
    );
    let ignored = taken_key(
        Event::Keyboard(press(key::Named::Escape)),
        event::Status::Ignored,
        window,
    );
    assert!(ignored.is_none(), "{ignored:?}");
    let other = taken_key(
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        event::Status::Captured,
        window,
    );
    assert!(other.is_none(), "{other:?}");

    // The app builds its subscriptions with and without the bar.
    let (_folder, mut pothi) = searched_note();
    drop(pothi.subscription());
    search(&mut pothi, SearchEvent::Show { replaces: false });
    drop(pothi.subscription());
}

#[test]
fn another_note_is_searched_for_the_same_text() {
    let folder = TempDir::new().unwrap();
    fs::write(folder.path().join("a.md"), "two here").unwrap();
    fs::write(folder.path().join("b.md"), "none\nand two, two").unwrap();
    let mut pothi = start(Some(folder.path().join("a.md")));
    search(&mut pothi, SearchEvent::Show { replaces: false });
    search(&mut pothi, SearchEvent::Query("two".into()));
    assert_eq!(pothi.search.marks().len(), 1);
    select(&mut pothi, "b");
    assert_eq!(open_note(&pothi), Some("b.md"));
    assert_eq!(pothi.search.marks().len(), 2);
    send(&mut pothi, f3(Modifiers::empty()));
    assert_eq!(selected(&pothi), Some((1, 4, 7)));
}

/// `notes()` with more text, opened in Pothi with `plan.md` open: `plan.md`
/// ("the plan", an empty line, "second Plan line"), `projects/old.md`
/// ("old", "an old plan") and `top.md` ("top").
fn searchable() -> (TempDir, Pothi) {
    let folder = notes();
    fs::write(
        folder.path().join("plan.md"),
        "the plan\n\nsecond Plan line",
    )
    .unwrap();
    fs::write(folder.path().join("projects/old.md"), "old\nan old plan").unwrap();
    fs::write(folder.path().join("top.md"), "top").unwrap();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "plan");
    (folder, pothi)
}

fn vault_search(pothi: &mut Pothi, event: VaultSearchEvent) {
    send(pothi, Message::VaultSearch(event));
}

/// Shows the vault's search and looks for `text`.
fn search_vault(pothi: &mut Pothi, text: &str) {
    vault_search(pothi, VaultSearchEvent::Show);
    vault_search(pothi, VaultSearchEvent::Query(text.into()));
}

/// The lines the vault's search found: each one's note and its number
/// from 0.
fn found_lines(pothi: &Pothi) -> Vec<(&str, usize)> {
    pothi
        .vault_search
        .lines()
        .iter()
        .map(|found| (found.note.as_str(), found.line))
        .collect()
}

/// The three lines of `searchable()` that hold "plan", as the search
/// lists them.
const PLAN_LINES: [(&str, usize); 3] = [("projects/old.md", 1), ("plan.md", 0), ("plan.md", 2)];

#[test]
fn the_vault_search_needs_a_vault_and_opens_from_its_shortcut_and_the_menu() {
    let mut pothi = start(None);
    vault_search(&mut pothi, VaultSearchEvent::Show);
    assert!(!pothi.vault_search.is_shown());

    let (_folder, mut pothi) = searchable();
    assert!(matches!(
        from_menu_bar(&pothi, AppCommand::FindInVault),
        Some(Message::VaultSearch(VaultSearchEvent::Show))
    ));
    send(
        &mut pothi,
        chord_press("f", key::Code::KeyF, Modifiers::CTRL | Modifiers::SHIFT),
    );
    assert!(pothi.vault_search.is_shown());
    assert!(dialog_shows(&pothi, "Find in vault"));
    assert!(dialog_shows(&pothi, "Type the text to look for"));
    let task = pothi.on_escape();
    drive(&mut pothi, task);
    assert!(!pothi.vault_search.is_shown());
    assert!(pothi.dialog().is_none());

    // Over another dialog it stays away.
    send(&mut pothi, Message::OpenSwitcher);
    vault_search(&mut pothi, VaultSearchEvent::Show);
    assert!(!pothi.vault_search.is_shown());
}

#[test]
fn text_typed_in_the_vault_search_lists_the_lines_that_hold_it() {
    let (_folder, mut pothi) = searchable();
    search_vault(&mut pothi, "plan");
    assert_eq!(found_lines(&pothi), PLAN_LINES);
    assert!(dialog_shows(
        &pothi,
        "\u{2068}\u{2068}3\u{2069} lines\u{2069} in \u{2068}\u{2068}2\u{2069} notes\u{2069}"
    ));
    assert!(dialog_shows(
        &pothi,
        "\u{2068}old\u{2069}, line \u{2068}2\u{2069}"
    ));

    vault_search(&mut pothi, VaultSearchEvent::Toggle(MatchSwitch::Case));
    assert_eq!(found_lines(&pothi), PLAN_LINES[..2]);
    vault_search(&mut pothi, VaultSearchEvent::Toggle(MatchSwitch::Case));
    vault_search(&mut pothi, VaultSearchEvent::Names("old".into()));
    assert_eq!(found_lines(&pothi), PLAN_LINES[..1]);
    assert!(dialog_shows(
        &pothi,
        "\u{2068}\u{2068}1\u{2069} line\u{2069} in \u{2068}\u{2068}1\u{2069} note\u{2069}"
    ));
    vault_search(&mut pothi, VaultSearchEvent::Names(String::new()));
    // The folders offered are the whole vault, then projects.
    vault_search(&mut pothi, VaultSearchEvent::Folder(1));
    assert_eq!(found_lines(&pothi), PLAN_LINES[..1]);
    vault_search(&mut pothi, VaultSearchEvent::Folder(0));
    assert_eq!(found_lines(&pothi), PLAN_LINES);

    // Text that is no pattern finds nothing, and the dialog says why.
    vault_search(&mut pothi, VaultSearchEvent::Toggle(MatchSwitch::Pattern));
    vault_search(&mut pothi, VaultSearchEvent::Query("(".into()));
    assert_eq!(found_lines(&pothi).len(), 0);
    assert!(dialog_shows(&pothi, "Not a valid pattern"));
    vault_search(&mut pothi, VaultSearchEvent::Query("pl.n$".into()));
    assert_eq!(found_lines(&pothi), PLAN_LINES[..2]);
    vault_search(&mut pothi, VaultSearchEvent::Query("nowhere".into()));
    assert!(dialog_shows(&pothi, "No results"));
}

#[test]
fn the_vault_search_reads_the_open_note_as_the_editor_holds_it() {
    let (_folder, mut pothi) = searchable();
    type_text(&mut pothi, "zebra ");
    search_vault(&mut pothi, "zebra");
    assert_eq!(found_lines(&pothi), [("plan.md", 0)]);
    let preview = pothi.vault_search.preview().expect("the note is previewed");
    assert_eq!(preview.document.text(), pothi.session.document().text());
    assert_eq!(preview.document.selected_text().as_deref(), Some("zebra"));
}

#[test]
fn the_selected_line_is_previewed_and_the_arrow_keys_move_the_selection() {
    let (_folder, mut pothi) = searchable();
    search_vault(&mut pothi, "plan");
    let preview = pothi.vault_search.preview().expect("the note is previewed");
    assert_eq!(preview.document.text(), "old\nan old plan");
    assert_eq!(preview.document.selected_text().as_deref(), Some("plan"));
    assert_eq!(preview.marks.len(), 1);
    assert!(dialog_shows(&pothi, "projects/old.md"));

    send(&mut pothi, arrow(key::Named::ArrowDown));
    assert_eq!(pothi.vault_search.selected(), Some(1));
    let preview = pothi.vault_search.preview().expect("the note is previewed");
    assert_eq!(preview.document.text(), "the plan\n\nsecond Plan line");
    assert_eq!(preview.marks.len(), 2);
    send(&mut pothi, arrow(key::Named::ArrowUp));
    send(&mut pothi, arrow(key::Named::ArrowUp));
    assert_eq!(pothi.vault_search.selected(), Some(2));
    // The keys are the dialog's: the caret in the note stays.
    assert_eq!(pothi.session.document().head(), Position::new(0, 0));
}

#[test]
fn opening_a_found_line_shows_its_note_with_the_place_selected() {
    let (_folder, mut pothi) = searchable();
    search_vault(&mut pothi, "plan");
    vault_search(&mut pothi, VaultSearchEvent::Open);
    assert!(!pothi.vault_search.is_shown());
    assert_eq!(open_note(&pothi), Some("projects/old.md"));
    assert_eq!(
        pothi.session.document().selection(),
        Some((Position::new(1, 7), Position::new(1, 11)))
    );
    assert!(pothi.awaited_spot.is_none());
    let revealed = pothi.reveal.expect("the editor is asked to show the place");

    // A press selects a line, and a second press on it opens it.
    search_vault(&mut pothi, "plan");
    vault_search(&mut pothi, VaultSearchEvent::Press(2));
    assert!(pothi.vault_search.is_shown());
    assert_eq!(pothi.vault_search.selected(), Some(2));
    vault_search(&mut pothi, VaultSearchEvent::Press(2));
    assert!(!pothi.vault_search.is_shown());
    assert_eq!(open_note(&pothi), Some("plan.md"));
    assert_eq!(
        pothi.session.document().selected_text().as_deref(),
        Some("Plan")
    );

    // A place in the open note is selected at once.
    search_vault(&mut pothi, "plan");
    vault_search(&mut pothi, VaultSearchEvent::Press(1));
    vault_search(&mut pothi, VaultSearchEvent::Press(1));
    assert_eq!(
        pothi.session.document().selection(),
        Some((Position::new(0, 4), Position::new(0, 8)))
    );
    assert_ne!(pothi.reveal, Some(revealed));

    // Enter opens the selected line when no field has the keyboard.
    search_vault(&mut pothi, "top");
    send(&mut pothi, arrow(key::Named::Enter));
    assert_eq!(open_note(&pothi), Some("top.md"));
    assert_eq!(
        pothi.session.document().selected_text().as_deref(),
        Some("top")
    );
    // With nothing found there is nothing to open.
    search_vault(&mut pothi, "nowhere");
    vault_search(&mut pothi, VaultSearchEvent::Open);
    assert!(pothi.vault_search.is_shown());
}

#[test]
fn a_found_line_whose_note_is_gone_opens_nothing() {
    let (folder, mut pothi) = searchable();
    search_vault(&mut pothi, "old plan");
    assert_eq!(found_lines(&pothi), PLAN_LINES[..1]);
    fs::remove_file(folder.path().join("projects/old.md")).unwrap();
    vault_search(&mut pothi, VaultSearchEvent::Open);
    assert_eq!(open_note(&pothi), Some("plan.md"));
    assert!(pothi.awaited_spot.is_none());
    assert_eq!(pothi.session.document().head(), Position::new(0, 0));
    // The note opened another way later is not taken to the old place.
    fs::write(folder.path().join("projects/old.md"), "old\nan old plan").unwrap();
    send(&mut pothi, Message::FilesChanged);
    send(&mut pothi, Message::OpenSwitcher);
    send(
        &mut pothi,
        Message::Switcher(SwitcherEvent::Query("old".into())),
    );
    send(&mut pothi, Message::Switcher(SwitcherEvent::Submit));
    assert_eq!(open_note(&pothi), Some("projects/old.md"));
    assert_eq!(pothi.session.document().head(), Position::new(0, 0));
}

#[test]
fn the_vault_search_follows_changes_to_the_vaults_files_while_it_shows() {
    let (folder, mut pothi) = searchable();
    search_vault(&mut pothi, "plan");
    vault_search(&mut pothi, VaultSearchEvent::Press(1));
    fs::write(folder.path().join("top.md"), "a plan on top").unwrap();
    fs::write(folder.path().join("new.md"), "new plan").unwrap();
    send(&mut pothi, Message::FilesChanged);
    assert_eq!(
        found_lines(&pothi),
        [
            ("projects/old.md", 1),
            ("new.md", 0),
            ("plan.md", 0),
            ("plan.md", 2),
            ("top.md", 0)
        ]
    );
    // The line selected stays the one selected.
    assert_eq!(pothi.vault_search.selected(), Some(2));

    // Closed, the search reads nothing until it shows again.
    vault_search(&mut pothi, VaultSearchEvent::Close);
    fs::write(folder.path().join("top.md"), "top").unwrap();
    send(&mut pothi, Message::FilesChanged);
    assert_eq!(found_lines(&pothi).len(), 5);
    vault_search(&mut pothi, VaultSearchEvent::Show);
    assert_eq!(found_lines(&pothi).len(), 4);
}

#[test]
fn locking_the_vault_drops_what_its_search_found() {
    let (_home, folder, _key) = encrypted_notes();
    let mut pothi = unlocked(&folder);
    search_vault(&mut pothi, "secret");
    assert_eq!(found_lines(&pothi), [("Diary.md", 0)]);
    assert!(pothi.vault_search.preview().is_some());
    send(
        &mut pothi,
        Message::EncryptedVault(EncryptedVaultEvent::Lock),
    );
    assert!(!pothi.vault_search.is_shown());
    assert_eq!(found_lines(&pothi).len(), 0);
    assert!(pothi.vault_search.preview().is_none());
    assert_eq!(pothi.vault_search.query(), "secret");
}

#[test]
fn the_vault_searchs_dialog_publishes_what_is_pressed_in_it() {
    let (_folder, mut pothi) = searchable();
    search_vault(&mut pothi, "plan");
    let pressed = |pothi: &Pothi, label: &str| format!("{:?}", click_in_dialog(pothi, label));
    assert_eq!(
        pressed(&pothi, "\u{2068}plan\u{2069}, line \u{2068}3\u{2069}"),
        "[VaultSearch(Press(2))]"
    );
    assert_eq!(pressed(&pothi, "Aa"), "[VaultSearch(Toggle(Case))]");
    assert_eq!(pressed(&pothi, "W"), "[VaultSearch(Toggle(WholeWords))]");
    assert_eq!(pressed(&pothi, ".*"), "[VaultSearch(Toggle(Pattern))]");
    assert_eq!(pressed(&pothi, "Open"), "[VaultSearch(Open)]");
    assert_eq!(pressed(&pothi, "Close"), "[VaultSearch(Close)]");
    // Without a line found there is nothing to open.
    vault_search(&mut pothi, VaultSearchEvent::Query("nowhere".into()));
    assert_eq!(pressed(&pothi, "Open"), "[]");
}

/// The names of the notes open in tabs, in the strip's order.
fn tab_names(pothi: &Pothi) -> Vec<String> {
    pothi
        .session
        .tabs()
        .iter()
        .map(|note| note.stem().to_owned())
        .collect()
}

/// Whether the strip of tabs shows `wanted` as a tab's name.
fn strip_shows(pothi: &Pothi, wanted: &str) -> bool {
    text_at(&mut simulator(pothi.tab_strip()), wanted).is_some()
}

/// Presses the tab named `name` in the strip and carries out what it
/// publishes.
fn press_tab(pothi: &mut Pothi, name: &str) {
    let mut ui = simulator(pothi.tab_strip());
    let place = text_at(&mut ui, name).unwrap_or_else(|| panic!("{name} has a tab"));
    press_at(&mut ui, place.center());
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(!messages.is_empty(), "a press on {name} does something");
    for message in messages {
        send(pothi, message);
    }
}

#[test]
fn every_note_opened_gets_a_tab_in_the_strip_and_a_press_shows_it() {
    let (_folder, mut pothi) = searchable();
    // `searchable()` opened plan.md.
    assert_eq!(tab_names(&pothi), ["plan"]);
    select(&mut pothi, "top");
    assert_eq!(tab_names(&pothi), ["plan", "top"]);
    assert!(strip_shows(&pothi, "plan"));
    assert!(strip_shows(&pothi, "top"));
    assert_eq!(open_note(&pothi), Some("top.md"));

    press_tab(&mut pothi, "plan");
    assert_eq!(open_note(&pothi), Some("plan.md"));
    assert_eq!(tab_names(&pothi), ["plan", "top"]);

    // The tab showing carries a dot while its note has unsaved changes.
    type_text(&mut pothi, "x");
    assert!(strip_shows(&pothi, "plan \u{2022}"));
    assert!(!strip_shows(&pothi, "top \u{2022}"));
    // Leaving it saves it, and coming back brings its undo history.
    press_tab(&mut pothi, "top");
    press_tab(&mut pothi, "plan");
    assert!(strip_shows(&pothi, "plan"));
    assert!(!pothi.session.is_dirty());
    send(&mut pothi, Message::Edit(Action::Undo));
    assert_eq!(
        pothi.session.document().text(),
        "the plan\n\nsecond Plan line"
    );
}

#[test]
fn tabs_close_from_their_cross_the_menu_and_the_keyboard() {
    let (_folder, mut pothi) = searchable();
    select(&mut pothi, "top");
    select(&mut pothi, "projects");
    select(&mut pothi, "old");
    assert_eq!(tab_names(&pothi), ["plan", "top", "old"]);
    assert!(matches!(
        from_menu_bar(&pothi, AppCommand::CloseTab),
        Some(Message::Tab(TabEvent::CloseShown))
    ));

    // A tab that is not showing goes and the note stays.
    send(
        &mut pothi,
        Message::Tab(TabEvent::Close(VaultPath::new("top.md").unwrap())),
    );
    assert_eq!(tab_names(&pothi), ["plan", "old"]);
    assert_eq!(open_note(&pothi), Some("projects/old.md"));

    // Ctrl+Tab and Ctrl+Shift+Tab step along the strip and round.
    send(
        &mut pothi,
        chord(Key::Named(key::Named::Tab), key::Code::Tab, Modifiers::CTRL),
    );
    assert_eq!(open_note(&pothi), Some("plan.md"));
    send(&mut pothi, Message::Tab(TabEvent::Step(false)));
    assert_eq!(open_note(&pothi), Some("projects/old.md"));

    // Ctrl+W closes the tab showing: the one before it shows.
    send(
        &mut pothi,
        chord_press("w", key::Code::KeyW, Modifiers::CTRL),
    );
    assert_eq!(tab_names(&pothi), ["plan"]);
    assert_eq!(open_note(&pothi), Some("plan.md"));
    // The last tab leaves no note open and no strip.
    send(&mut pothi, Message::Tab(TabEvent::CloseShown));
    assert_eq!(open_note(&pothi), None);
    assert_eq!(tab_names(&pothi).len(), 0);
    send(&mut pothi, Message::Tab(TabEvent::CloseShown));
    send(&mut pothi, Message::Tab(TabEvent::Step(true)));
    assert_eq!(open_note(&pothi), None);
}

#[test]
fn two_tabs_of_one_name_show_their_paths() {
    let folder = notes();
    fs::write(folder.path().join("projects/plan.md"), "other plan").unwrap();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "plan");
    assert!(strip_shows(&pothi, "plan"));
    send(
        &mut pothi,
        Message::OpenNote(VaultPath::new("projects/plan.md").unwrap()),
    );
    assert!(strip_shows(&pothi, "projects/plan"));
    // The one at the top is told apart by having no folder.
    assert!(strip_shows(&pothi, "plan"));
}

#[test]
fn the_command_palette_finds_a_command_by_name_and_runs_it() {
    // It opens without a vault too: commands such as opening one apply.
    let mut pothi = start(None);
    send(
        &mut pothi,
        chord_press("p", key::Code::KeyP, Modifiers::CTRL | Modifiers::SHIFT),
    );
    let switcher = pothi.switcher.as_ref().expect("the palette shows");
    assert_eq!(switcher.query(), ">");
    // With nothing typed after the mark the commands are listed as given.
    assert!(dialog_shows(&pothi, "Save"));
    assert!(dialog_shows(&pothi, "Ctrl+S"));
    let task = pothi.on_escape();
    drive(&mut pothi, task);
    assert!(pothi.switcher.is_none());

    let (_folder, mut pothi) = searchable();
    assert!(matches!(
        from_menu_bar(&pothi, AppCommand::OpenCommands),
        Some(Message::Switcher(SwitcherEvent::ShowCommands))
    ));
    send(&mut pothi, Message::Switcher(SwitcherEvent::ShowCommands));
    send(
        &mut pothi,
        Message::Switcher(SwitcherEvent::Query(">find vault".into())),
    );
    assert!(dialog_shows(&pothi, "Find in vault"));
    assert!(dialog_shows(&pothi, "Ctrl+Shift+F"));
    // Enter runs the best match: the palette closes and the search shows.
    send(&mut pothi, Message::Switcher(SwitcherEvent::Submit));
    assert!(pothi.switcher.is_none());
    assert!(pothi.vault_search.is_shown());
    vault_search(&mut pothi, VaultSearchEvent::Close);

    // An editor's command runs on the note.
    send(&mut pothi, Message::Switcher(SwitcherEvent::ShowCommands));
    send(
        &mut pothi,
        Message::Switcher(SwitcherEvent::Query(">heading 2".into())),
    );
    send(&mut pothi, Message::Switcher(SwitcherEvent::Pick(0)));
    assert_eq!(pothi.session.document().line(0), "## the plan");

    // Letters no command has say so, and Enter leaves the palette open.
    send(&mut pothi, Message::Switcher(SwitcherEvent::ShowCommands));
    send(
        &mut pothi,
        Message::Switcher(SwitcherEvent::Query(">zzzz".into())),
    );
    assert!(dialog_shows(&pothi, "No command matches."));
    send(&mut pothi, Message::Switcher(SwitcherEvent::Submit));
    assert!(pothi.switcher.is_some());
    // Without the mark the same field finds notes, as before.
    send(
        &mut pothi,
        Message::Switcher(SwitcherEvent::Query("top".into())),
    );
    send(&mut pothi, Message::Switcher(SwitcherEvent::Submit));
    assert_eq!(open_note(&pothi), Some("top.md"));
    // Over another dialog the palette stays away.
    send(&mut pothi, Message::OpenSwitcher);
    send(
        &mut pothi,
        Message::Switcher(SwitcherEvent::Query("plan".into())),
    );
    send(&mut pothi, Message::Switcher(SwitcherEvent::ShowCommands));
    assert_eq!(
        pothi.switcher.as_ref().map(QuickSwitcher::query),
        Some("plan")
    );
}

/// 23:05 UTC on day 20,000 after 1970 (2024-10-04), for tests that name
/// a note by the day.
fn a_fixed_moment() -> SystemTime {
    use std::time::{Duration, UNIX_EPOCH};
    UNIX_EPOCH + Duration::from_hours(24 * 20_000 + 23) + Duration::from_mins(5)
}

/// `searchable()` with a daily template, the clock stopped at
/// [`a_fixed_moment`] in UTC, and the daily template set in the config.
fn with_templates() -> (TempDir, Pothi) {
    let (folder, mut pothi) = searchable();
    fs::create_dir_all(folder.path().join("templates")).unwrap();
    fs::write(
        folder.path().join("templates/daily.md"),
        "# {{title}}\n\nStarted at {{time}}.\n",
    )
    .unwrap();
    fs::write(
        folder.path().join("templates/meeting.md"),
        "Meeting on {{date}} about {{title}}",
    )
    .unwrap();
    send(&mut pothi, Message::FilesChanged);
    pothi.clock = a_fixed_moment;
    pothi.time_zone = TimeZone::UTC;
    let mut config = pothi.config.clone();
    config.daily_notes.template = Some("templates/daily.md".to_owned());
    assert_eq!(pothi.apply_config(config).len(), 0);
    (folder, pothi)
}

#[test]
fn todays_note_is_created_from_its_template_and_opened_again_later() {
    let (folder, mut pothi) = with_templates();
    assert!(matches!(
        from_menu_bar(&pothi, AppCommand::OpenDailyNote),
        Some(Message::Template(TemplateEvent::OpenToday))
    ));
    send(
        &mut pothi,
        chord_press("d", key::Code::KeyD, Modifiers::CTRL | Modifiers::SHIFT),
    );
    // The folder is made with the note, which starts from the template.
    assert_eq!(open_note(&pothi), Some("daily/2024-10-04.md"));
    assert_eq!(
        pothi.session.document().text(),
        "# 2024-10-04\n\nStarted at 23:05.\n"
    );
    assert_eq!(
        fs::read_to_string(folder.path().join("daily/2024-10-04.md")).unwrap(),
        "# 2024-10-04\n\nStarted at 23:05.\n"
    );

    // Later the same day the note opens as it is, never made again.
    type_text(&mut pothi, "mine ");
    select(&mut pothi, "plan");
    send(&mut pothi, Message::Template(TemplateEvent::OpenToday));
    assert_eq!(open_note(&pothi), Some("daily/2024-10-04.md"));
    assert_eq!(
        pothi.session.document().text(),
        "mine # 2024-10-04\n\nStarted at 23:05.\n"
    );

    // Without a vault there is no day's note.
    let mut bare = start(None);
    send(&mut bare, Message::Template(TemplateEvent::OpenToday));
    assert_eq!(open_note(&bare), None);
}

#[test]
fn a_days_note_without_a_template_starts_empty() {
    let (folder, mut pothi) = searchable();
    pothi.clock = a_fixed_moment;
    pothi.time_zone = TimeZone::UTC;
    let mut config = pothi.config.clone();
    config.daily_notes.folder = Some("journal/days".to_owned());
    // A template that is not there is passed over.
    config.daily_notes.template = Some("templates/gone.md".to_owned());
    assert_eq!(pothi.apply_config(config).len(), 0);
    send(&mut pothi, Message::Template(TemplateEvent::OpenToday));
    assert_eq!(open_note(&pothi), Some("journal/days/2024-10-04.md"));
    assert_eq!(pothi.session.document().text(), "");
    assert!(folder.path().join("journal/days/2024-10-04.md").is_file());

    // Settings that are no paths in a vault are told, and the defaults
    // stand in.
    let mut config = pothi.config.clone();
    config.daily_notes.folder = Some("../out".to_owned());
    config.daily_notes.template = Some("..".to_owned());
    config.templates.folder = Some(String::new());
    assert_eq!(pothi.apply_config(config).len(), 3);
}

#[test]
fn a_template_picked_goes_into_the_open_note_with_its_values() {
    let (_folder, mut pothi) = with_templates();
    assert!(matches!(
        from_menu_bar(&pothi, AppCommand::InsertTemplate),
        Some(Message::Template(TemplateEvent::Choose))
    ));
    send(&mut pothi, Message::Template(TemplateEvent::Choose));
    assert!(
        pothi
            .switcher
            .as_ref()
            .is_some_and(QuickSwitcher::finds_templates)
    );
    // Only the templates are offered.
    assert!(dialog_shows(&pothi, "daily"));
    assert!(dialog_shows(&pothi, "meeting"));
    assert!(!dialog_shows(&pothi, "top"));
    send(
        &mut pothi,
        Message::Switcher(SwitcherEvent::Query("meet".into())),
    );
    send(&mut pothi, Message::Switcher(SwitcherEvent::Submit));
    assert!(pothi.switcher.is_none());
    // The text goes in at the caret, named for the open note.
    assert_eq!(
        pothi.session.document().text(),
        "Meeting on 2024-10-04 about planthe plan\n\nsecond Plan line"
    );
    send(&mut pothi, Message::Edit(Action::Undo));
    assert_eq!(
        pothi.session.document().text(),
        "the plan\n\nsecond Plan line"
    );

    // Letters no template has say where templates are kept.
    send(&mut pothi, Message::Template(TemplateEvent::Choose));
    send(
        &mut pothi,
        Message::Switcher(SwitcherEvent::Query("zzzz".into())),
    );
    assert!(dialog_shows(
        &pothi,
        "No template matches. Templates are the notes in the \"\u{2068}templates\u{2069}\" folder."
    ));
    let task = pothi.on_escape();
    drive(&mut pothi, task);

    // A template that can't be read says so and changes nothing.
    send(&mut pothi, Message::Template(TemplateEvent::Read(None)));
    assert_eq!(
        pothi.session.error(),
        Some("The template could not be read.")
    );
    // Over another dialog, and without a vault, nothing is offered.
    send(&mut pothi, Message::OpenSwitcher);
    send(&mut pothi, Message::Template(TemplateEvent::Choose));
    assert!(
        pothi
            .switcher
            .as_ref()
            .is_some_and(|switcher| !switcher.finds_templates())
    );
    let mut bare = start(None);
    send(&mut bare, Message::Template(TemplateEvent::Choose));
    assert!(bare.switcher.is_none());
}

#[test]
fn a_note_embedded_in_the_open_note_shows_its_text_and_follows_its_file() {
    let folder = notes();
    fs::write(
        folder.path().join("projects/old.md"),
        "# Old\nabout\n\n## Next\nto do\n",
    )
    .unwrap();
    fs::write(
        folder.path().join("plan.md"),
        "![[old]]\n![[old#Next]]\n![[old#Gone]]\n",
    )
    .unwrap();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "plan");
    let shown = |pothi: &Pothi| -> Vec<String> {
        pothi
            .session
            .document()
            .embeds()
            .map(
                |embed| match pothi.embeds.view(embed, pothi.session.note(), &pothi.index) {
                    Some(pothi_editor::EmbedView::Note(text)) => text.to_string(),
                    other => format!("{other:?}"),
                },
            )
            .collect()
    };
    assert_eq!(
        shown(&pothi)[..2],
        ["# Old\nabout\n\n## Next\nto do", "## Next\nto do"]
    );
    assert!(shown(&pothi)[2].contains("No heading"));
    // The embedded note changed by another program shows its new text.
    fs::write(
        folder.path().join("projects/old.md"),
        "# Old\nabout\n\n## Next\ndone\n",
    )
    .unwrap();
    send(&mut pothi, Message::FilesChanged);
    assert_eq!(shown(&pothi)[1], "## Next\ndone");
    // A closed vault forgets what it read.
    pothi.forget_vault();
    assert!(shown(&pothi).iter().all(|view| view == "None"));
}

/// What the split shows beside the open note: the note and whether it
/// is on the left.
fn beside(pothi: &Pothi) -> Option<(&str, bool)> {
    pothi
        .split
        .beside()
        .map(|beside| (beside.note.as_str(), beside.is_left))
}

#[test]
fn the_split_view_shows_the_tab_last_left_beside_the_open_note() {
    let (_folder, mut pothi) = searchable();
    // With one tab there is nothing to show beside it.
    send(&mut pothi, Message::Tab(TabEvent::ToggleSplit));
    assert_eq!(beside(&pothi), None);
    send(&mut pothi, Message::Tab(TabEvent::FocusOther));
    assert_eq!(open_note(&pothi), Some("plan.md"));

    select(&mut pothi, "top");
    assert!(matches!(
        from_menu_bar(&pothi, AppCommand::ToggleSplit),
        Some(Message::Tab(TabEvent::ToggleSplit))
    ));
    send(
        &mut pothi,
        chord_press("b", key::Code::KeyB, Modifiers::CTRL | Modifiers::ALT),
    );
    // plan.md, shown before top.md, is beside it on the right, as its
    // tab keeps it.
    assert_eq!(beside(&pothi), Some(("plan.md", false)));
    assert_eq!(
        pothi
            .session
            .kept_document(&VaultPath::new("plan.md").unwrap())
            .map(pothi_editor::Document::text)
            .as_deref(),
        Some("the plan\n\nsecond Plan line")
    );

    // F6 goes to the note beside: it is the open one now, and the note
    // left stays on its side.
    send(
        &mut pothi,
        chord(
            Key::Named(key::Named::F6),
            key::Code::F6,
            Modifiers::empty(),
        ),
    );
    assert_eq!(open_note(&pothi), Some("plan.md"));
    assert_eq!(beside(&pothi), Some(("top.md", true)));
    // What is typed there is saved when the other side is gone to.
    type_text(&mut pothi, "x");
    send(&mut pothi, Message::Tab(TabEvent::FocusOther));
    assert_eq!(open_note(&pothi), Some("top.md"));
    assert_eq!(beside(&pothi), Some(("plan.md", false)));
    assert_eq!(
        pothi
            .session
            .kept_document(&VaultPath::new("plan.md").unwrap())
            .map(pothi_editor::Document::text)
            .as_deref(),
        Some("xthe plan\n\nsecond Plan line")
    );

    // Another note opened takes the open note's side.
    select(&mut pothi, "projects");
    select(&mut pothi, "old");
    assert_eq!(open_note(&pothi), Some("projects/old.md"));
    assert_eq!(beside(&pothi), Some(("plan.md", false)));
    // The tab beside closed ends the split.
    send(
        &mut pothi,
        Message::Tab(TabEvent::Close(VaultPath::new("plan.md").unwrap())),
    );
    assert_eq!(beside(&pothi), None);
    // The command ends a split too.
    send(&mut pothi, Message::Tab(TabEvent::ToggleSplit));
    assert_eq!(beside(&pothi), Some(("top.md", false)));
    send(&mut pothi, Message::Tab(TabEvent::ToggleSplit));
    assert_eq!(beside(&pothi), None);
}

#[test]
fn a_press_in_the_note_beside_goes_to_it() {
    let (_folder, mut pothi) = searchable();
    select(&mut pothi, "top");
    send(&mut pothi, Message::Tab(TabEvent::ToggleSplit));
    // top.md is on the left half and plan.md on the right: a press in
    // the right half is a press in the note beside.
    let mut ui = simulator(pothi.view());
    press_at(&mut ui, Point::new(600.0, 300.0));
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(
        matches!(&messages[..], [Message::Tab(TabEvent::FocusOther)]),
        "{messages:?}"
    );
    // A press in the open note edits it as ever.
    let mut ui = simulator(pothi.view());
    press_at(&mut ui, Point::new(200.0, 300.0));
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(matches!(&messages[..], [Message::Edit(_)]), "{messages:?}");
}

#[test]
fn a_key_typed_with_the_split_on_edits_the_open_note_alone() {
    let (_folder, mut pothi) = searchable();
    select(&mut pothi, "top");
    send(&mut pothi, Message::Tab(TabEvent::ToggleSplit));
    // The note beside holds no keyboard: a key goes to the open note
    // only, and the two notes stay where they are.
    let mut ui = simulator(pothi.view());
    ui.typewrite("a");
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(
        !messages
            .iter()
            .any(|message| matches!(message, Message::Tab(TabEvent::FocusOther))),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|message| matches!(message, Message::Edit(_))),
        "{messages:?}"
    );
}

#[test]
fn a_tab_not_read_yet_shows_a_button_beside_the_open_note() {
    let folder = notes();
    let tab = |note: &str| VaultPath::new(note).unwrap();
    let place = LastPlace {
        tabs: vec![tab("projects/old.md"), tab("plan.md")],
        ..place_in(folder.path(), Some("plan.md"))
    };
    // The tabs came back with the start; only plan.md was read.
    let mut pothi = start_remembering(None, Some(place), None);
    send(&mut pothi, Message::Tab(TabEvent::ToggleSplit));
    assert_eq!(beside(&pothi), Some(("projects/old.md", false)));
    let mut ui = simulator(pothi.view());
    let button = text_at(&mut ui, "Show \u{2068}old\u{2069}").expect("the button shows");
    press_at(&mut ui, button.center());
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(
        matches!(&messages[..], [Message::Tab(TabEvent::FocusOther)]),
        "{messages:?}"
    );
    send(&mut pothi, Message::Tab(TabEvent::FocusOther));
    assert_eq!(open_note(&pothi), Some("projects/old.md"));
    // plan.md is beside now, on its side, as its tab keeps it.
    assert_eq!(beside(&pothi), Some(("plan.md", true)));
    assert!(text_at(&mut simulator(pothi.view()), "Show \u{2068}plan\u{2069}").is_none());
}

#[test]
fn the_filter_over_the_tree_narrows_it_to_the_names_that_hold_it() {
    let (_folder, mut pothi) = searchable();
    let rows = |pothi: &Pothi| -> Vec<String> {
        pothi
            .explorer
            .visible()
            .map(|entry| entry.path.as_str().to_owned())
            .collect()
    };
    assert_eq!(rows(&pothi), ["projects", "plan.md", "top.md"]);
    send(
        &mut pothi,
        Message::Window(WindowEvent::FilterTree("OL".into())),
    );
    // The note found shows under its folder, which was closed.
    assert_eq!(rows(&pothi), ["projects", "projects/old.md"]);
    assert!(text_at(&mut simulator(pothi.nav_bar()), "old").is_some());
    assert!(text_at(&mut simulator(pothi.nav_bar()), "top").is_none());
    // A row found opens as ever.
    select(&mut pothi, "old");
    assert_eq!(open_note(&pothi), Some("projects/old.md"));

    send(
        &mut pothi,
        Message::Window(WindowEvent::FilterTree("zzz".into())),
    );
    assert_eq!(rows(&pothi).len(), 0);
    assert!(text_at(&mut simulator(pothi.nav_bar()), "No name holds this.").is_some());
    // Emptied, the tree is whole again.
    send(
        &mut pothi,
        Message::Window(WindowEvent::FilterTree(String::new())),
    );
    assert!(rows(&pothi).contains(&"top.md".to_owned()));
    assert!(text_at(&mut simulator(pothi.nav_bar()), "No name holds this.").is_none());
}

fn vault_replace(pothi: &mut Pothi, event: VaultReplaceEvent) {
    vault_search(pothi, VaultSearchEvent::Replace(event));
}

/// Shows the vault's search with the part that replaces, looking for
/// "plan" in `searchable()` with "scheme" to put in.
fn replacing_plan(pothi: &mut Pothi) {
    vault_replace(pothi, VaultReplaceEvent::Show);
    vault_search(pothi, VaultSearchEvent::Query("plan".into()));
    vault_replace(pothi, VaultReplaceEvent::Template("scheme".into()));
}

const REPLACE_QUESTION: &str = "Replace it in \u{2068}\u{2068}3\u{2069} lines\u{2069} of \u{2068}\u{2068}2\u{2069} notes\u{2069}? Each note's text from before is kept among its versions.";

#[test]
fn replace_in_vault_opens_the_search_with_the_part_that_replaces() {
    let (_folder, mut pothi) = searchable();
    assert!(matches!(
        from_menu_bar(&pothi, AppCommand::ReplaceInVault),
        Some(Message::VaultSearch(VaultSearchEvent::Replace(
            VaultReplaceEvent::Show
        )))
    ));
    send(
        &mut pothi,
        chord_press("h", key::Code::KeyH, Modifiers::CTRL | Modifiers::SHIFT),
    );
    assert!(pothi.vault_search.is_shown());
    assert!(pothi.vault_replace.is_shown());
    assert!(dialog_shows(&pothi, "Replace all"));
    // Nothing is found yet, so there is nothing to replace.
    assert_eq!(
        format!("{:?}", click_in_dialog(&pothi, "Replace all")),
        "[]"
    );

    // The arrow beside the field puts the part away and brings it back.
    vault_replace(&mut pothi, VaultReplaceEvent::Toggle);
    assert!(!pothi.vault_replace.is_shown());
    assert!(!dialog_shows(&pothi, "Replace all"));
    vault_replace(&mut pothi, VaultReplaceEvent::Toggle);
    assert!(pothi.vault_replace.is_shown());

    // Find in vault opens the dialog without it.
    vault_search(&mut pothi, VaultSearchEvent::Close);
    vault_search(&mut pothi, VaultSearchEvent::Show);
    assert!(pothi.vault_search.is_shown());
    assert!(!pothi.vault_replace.is_shown());
}

#[test]
fn a_replacement_across_the_vault_asks_first_and_an_answer_of_no_changes_nothing() {
    let (folder, mut pothi) = searchable();
    replacing_plan(&mut pothi);
    assert_eq!(
        format!("{:?}", click_in_dialog(&pothi, "Replace all")),
        "[VaultSearch(Replace(Ask))]"
    );
    vault_replace(&mut pothi, VaultReplaceEvent::Ask);
    assert!(dialog_shows(&pothi, REPLACE_QUESTION));
    assert_eq!(
        format!("{:?}", click_in_dialog(&pothi, "Replace")),
        "[VaultSearch(Replace(Answer(true)))]"
    );
    assert_eq!(
        format!("{:?}", click_in_dialog(&pothi, "Cancel")),
        "[VaultSearch(Replace(Answer(false)))]"
    );
    vault_replace(&mut pothi, VaultReplaceEvent::Answer(false));
    assert!(!dialog_shows(&pothi, REPLACE_QUESTION));

    // Escape takes the question back, and only then closes the dialog.
    vault_replace(&mut pothi, VaultReplaceEvent::Ask);
    let task = pothi.on_escape();
    drive(&mut pothi, task);
    assert!(pothi.vault_search.is_shown());
    assert!(!dialog_shows(&pothi, REPLACE_QUESTION));
    // Another text looked for is another question.
    vault_replace(&mut pothi, VaultReplaceEvent::Ask);
    vault_search(&mut pothi, VaultSearchEvent::Query("old".into()));
    assert_eq!(pothi.vault_replace.stage(), ReplaceStage::Idle);
    // Agreeing to a question that was not asked replaces nothing.
    vault_replace(&mut pothi, VaultReplaceEvent::Answer(true));
    vault_replace(&mut pothi, VaultReplaceEvent::Stop);
    assert_eq!(pothi.vault_replace.stage(), ReplaceStage::Idle);
    let task = pothi.on_escape();
    drive(&mut pothi, task);
    assert!(!pothi.vault_search.is_shown());

    assert_eq!(
        pothi.session.document().text(),
        "the plan\n\nsecond Plan line"
    );
    assert_eq!(
        fs::read_to_string(folder.path().join("projects/old.md")).unwrap(),
        "old\nan old plan"
    );
}

#[test]
fn an_agreed_replacement_rewrites_the_notes_keeps_their_text_and_reports() {
    let (folder, mut pothi) = searchable();
    replacing_plan(&mut pothi);
    vault_replace(&mut pothi, VaultReplaceEvent::Ask);
    vault_replace(&mut pothi, VaultReplaceEvent::Answer(true));

    // The open note changed in the editor, the other on disk.
    assert_eq!(
        pothi.session.document().text(),
        "the scheme\n\nsecond scheme line"
    );
    assert_eq!(
        fs::read_to_string(folder.path().join("projects/old.md")).unwrap(),
        "old\nan old scheme"
    );
    assert_eq!(
        fs::read_to_string(folder.path().join("top.md")).unwrap(),
        "top"
    );
    let vault = pothi.vault.clone().expect("a vault is open");
    let kept = |note: &str| {
        let note = VaultPath::new(note).unwrap();
        let versions = vault.versions(&note).unwrap();
        versions
            .iter()
            .map(|version| vault.read_version(&note, version).unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(kept("projects/old.md"), ["old\nan old plan"]);
    assert_eq!(kept("plan.md"), ["the plan\n\nsecond Plan line"]);
    assert_eq!(kept("top.md").len(), 0);

    assert!(dialog_shows(
        &pothi,
        "Replaced \u{2068}\u{2068}3\u{2069} places\u{2069} in \u{2068}\u{2068}2\u{2069} notes\u{2069}"
    ));
    // The search read the notes again and finds the text nowhere.
    assert_eq!(found_lines(&pothi).len(), 0);

    // One undo takes the open note back.
    send(&mut pothi, Message::Edit(Action::Undo));
    assert_eq!(
        pothi.session.document().text(),
        "the plan\n\nsecond Plan line"
    );
}

#[test]
fn a_replacement_under_way_shows_its_stop_button() {
    let (_folder, mut pothi) = searchable();
    replacing_plan(&mut pothi);
    vault_replace(&mut pothi, VaultReplaceEvent::Ask);
    // The task is left undriven, so its end never arrives.
    drop(pothi.update(replace_event(VaultReplaceEvent::Answer(true))));
    assert_eq!(pothi.vault_replace.stage(), ReplaceStage::Replacing);
    assert!(dialog_shows(&pothi, "Replacing..."));
    assert_eq!(
        format!("{:?}", click_in_dialog(&pothi, "Stop")),
        "[VaultSearch(Replace(Stop))]"
    );
    vault_replace(&mut pothi, VaultReplaceEvent::Stop);
    // Closing the dialog leaves it running.
    vault_search(&mut pothi, VaultSearchEvent::Close);
    assert_eq!(pothi.vault_replace.stage(), ReplaceStage::Replacing);
}

#[test]
fn a_replacements_report_tells_what_was_left_and_whether_it_was_stopped() {
    let replaced = Replaced {
        places: 1,
        notes: 1,
        missed: 2,
        unread: 1,
        is_stopped: true,
    };
    assert_eq!(
        vault_replaced_text(replaced),
        "Stopped after \u{2068}\u{2068}1\u{2069} place\u{2069} in \u{2068}\u{2068}1\u{2069} note\u{2069}. \u{2068}2\u{2069} notes hold the text and stay as they were. \u{2068}\u{2068}1\u{2069} note\u{2069} could not be read"
    );
    assert!(vault_replace_stage(ReplaceStage::Idle).is_none());
    let cut = vault_replace_stage(ReplaceStage::Asking {
        lines: 1000,
        notes: 40,
        is_cut: true,
    })
    .expect("a question shows");
    assert!(
        text_at(
            &mut simulator(cut),
            "Replace it in every note the search reads? They hold more than the \u{2068}1000\u{2069} lines listed. Each note's text from before is kept among its versions."
        )
        .is_some()
    );
}

/// `notes()` with headings, opened in Pothi with `plan.md` open: `plan.md`
/// links to headings of `projects/old.md` and of itself.
fn with_heading_links() -> (TempDir, Pothi) {
    let folder = notes();
    fs::write(
        folder.path().join("plan.md"),
        "[[old#Next steps]] [[#Later]] [[old#Nowhere]] [[#nowhere]]\n\n# Sooner\n\ntext\n\n## Later\n",
    )
    .unwrap();
    fs::write(
        folder.path().join("projects/old.md"),
        "# Old\n\nabout\n\n## Next steps\n\nto do\n",
    )
    .unwrap();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "plan");
    (folder, pothi)
}

#[test]
fn a_followed_link_to_a_heading_opens_the_note_at_the_heading() {
    let (_folder, mut pothi) = with_heading_links();
    send(&mut pothi, Message::Follow(Position::new(0, 5)));
    assert_eq!(open_note(&pothi), Some("projects/old.md"));
    assert_eq!(pothi.session.document().head(), Position::new(4, 0));
    assert!(pothi.reveal.is_some());
    assert!(pothi.awaited_spot.is_none());
    assert!(!pothi.session.is_dirty());
}

#[test]
fn a_followed_link_to_a_heading_of_the_open_note_goes_there() {
    let (_folder, mut pothi) = with_heading_links();
    send(&mut pothi, Message::Follow(Position::new(0, 22)));
    assert_eq!(open_note(&pothi), Some("plan.md"));
    assert_eq!(pothi.session.document().head(), Position::new(6, 0));
    let revealed = pothi
        .reveal
        .expect("the editor is asked to show the heading");
    // A heading the note does not have moves nothing.
    send(&mut pothi, Message::Follow(Position::new(0, 50)));
    assert_eq!(pothi.session.document().head(), Position::new(6, 0));
    assert_eq!(pothi.reveal, Some(revealed));
}

#[test]
fn a_link_to_a_heading_its_note_lacks_still_opens_the_note() {
    let (_folder, mut pothi) = with_heading_links();
    send(&mut pothi, Message::Follow(Position::new(0, 36)));
    assert_eq!(open_note(&pothi), Some("projects/old.md"));
    assert_eq!(pothi.session.document().head(), Position::new(0, 0));
    assert!(pothi.reveal.is_none());
    assert!(pothi.awaited_spot.is_none());
}

#[test]
fn a_followed_web_link_asks_before_it_is_handed_to_the_desktop() {
    let folder = notes();
    fs::write(
        folder.path().join("plan.md"),
        "first\nSee [the bank](https://bank.example@other.example/login) or [run](javascript:alert).",
    )
    .unwrap();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "plan");
    send(&mut pothi, Message::Follow(Position::new(1, 6)));
    assert_eq!(open_note(&pothi), Some("plan.md"));
    assert!(pothi.form.is_none());
    assert!(dialog_shows(&pothi, &fl!("link-question-title")));
    assert!(dialog_shows(
        &pothi,
        &fl!("link-question-site", site = "other.example")
    ));
    assert!(dialog_shows(
        &pothi,
        "https://bank.example@other.example/login"
    ));

    // Cancel and Escape close the question and open nothing.
    for message in click_in_dialog(&pothi, &fl!("cancel")) {
        send(&mut pothi, message);
    }
    assert!(pothi.dialog().is_none());
    send(&mut pothi, Message::Follow(Position::new(1, 6)));
    drop(pothi.on_escape());
    assert!(pothi.dialog().is_none());
    // An answer with no question asked does nothing.
    send(&mut pothi, Message::OpenLink(true));

    // Open, by its button or Enter, builds the task that asks the
    // desktop. It is dropped unrun: a test opens no browser. Never
    // `send` an agreed answer.
    send(&mut pothi, Message::Follow(Position::new(1, 6)));
    let agreed = click_in_dialog(&pothi, &fl!("link-question-open"));
    assert!(matches!(agreed[..], [Message::OpenLink(true)]));
    drop(pothi.update(Message::OpenLink(true)));
    assert!(pothi.dialog().is_none());
    send(&mut pothi, Message::Follow(Position::new(1, 6)));
    drop(pothi.update(chord(
        Key::Named(key::Named::Enter),
        key::Code::Enter,
        Modifiers::empty(),
    )));
    assert!(pothi.dialog().is_none());
    assert_eq!(pothi.session.error(), None);

    // An address of another kind is no link to follow.
    send(&mut pothi, Message::Follow(Position::new(1, 70)));
    assert!(pothi.dialog().is_none());
    assert!(pothi.form.is_none());

    // The desktop's answer: nothing to tell, or the reason it failed.
    send(&mut pothi, Message::DesktopAnswered(Ok(())));
    assert_eq!(pothi.session.error(), None);
    send(
        &mut pothi,
        Message::DesktopAnswered(Err("no browser".into())),
    );
    assert_eq!(pothi.session.error(), Some("no browser"));
}

#[test]
fn a_question_about_a_link_does_not_outlive_its_vault() {
    let folder = notes();
    fs::write(folder.path().join("plan.md"), "[site](https://example.org)").unwrap();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "plan");
    send(&mut pothi, Message::Follow(Position::new(0, 2)));
    assert!(pothi.link_question.is_some());
    pothi.forget_vault();
    assert!(pothi.link_question.is_none());
}

#[test]
fn tags_typed_in_the_vault_search_narrow_it_and_follow_the_index() {
    let (folder, mut pothi) = searchable();
    fs::write(
        folder.path().join("projects/old.md"),
        "---\ntags: [archive]\n---\nold\nan old plan",
    )
    .unwrap();
    send(&mut pothi, Message::FilesChanged);
    search_vault(&mut pothi, "plan");
    assert_eq!(found_lines(&pothi).len(), 3);

    vault_search(&mut pothi, VaultSearchEvent::Tags("#Archive".into()));
    assert_eq!(found_lines(&pothi), [("projects/old.md", 4)]);

    // A tag another program writes is found once the index has read it.
    fs::write(folder.path().join("top.md"), "top plan #archive/2026").unwrap();
    send(&mut pothi, Message::FilesChanged);
    assert_eq!(found_lines(&pothi), [("projects/old.md", 4), ("top.md", 0)]);

    vault_search(&mut pothi, VaultSearchEvent::Tags(String::new()));
    assert_eq!(found_lines(&pothi).len(), 4);
}

#[test]
fn a_hash_typed_in_a_link_offers_headings_and_a_pick_writes_one() {
    let folder = notes();
    fs::write(
        folder.path().join("projects/old.md"),
        "# Old\n\n## First steps\n\n## Later\n",
    )
    .unwrap();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "plan");
    type_each(&mut pothi, "See [[old#");
    assert_eq!(offered(&pothi), ["Old", "First steps", "Later"]);
    type_each(&mut pothi, "la");
    assert_eq!(offered(&pothi), ["Later"]);
    send(&mut pothi, Message::Suggestion(SuggestionEvent::Picked(0)));
    assert!(
        pothi
            .session
            .document()
            .text()
            .starts_with("See [[old#Later]]")
    );
    assert_eq!(offered(&pothi), Vec::<String>::new());
}

/// The plugin the plugin host is tested with, built from
/// `crates/pothi-plugins/fixture-plugin`: its panel lists the vault's open
/// tasks, each captioned with its note's path, and ticks them.
const TASKS_PLUGIN: &[u8] =
    include_bytes!("../../crates/pothi-plugins/tests/fixtures/changes-notes.wasm");

/// A config file's text that turns that plugin on as `tasks`, allowed all
/// it asks for.
const TASKS_ON: &str = "[plugins.tasks]\nallow = [\"read-notes\", \"change-notes\"]\n";

fn tasks_plugin() -> PluginName {
    PluginName::new("tasks").unwrap()
}

/// `notes()` with tasks, `plan.md` holding two open tasks and one done
/// and `projects/old.md` one open task, opened by a Pothi whose config
/// file holds `config` and whose plugins folder holds the fixture as
/// `tasks.wasm`.
fn start_with_plugins(config: &str) -> (TempDir, TempDir, Pothi) {
    start_with_plugins_at(config, None)
}

/// `start_with_plugins`, with `config_file` the file Pothi saves its
/// settings into.
fn start_with_plugins_at(config: &str, config_file: Option<&Path>) -> (TempDir, TempDir, Pothi) {
    let folder = notes();
    fs::write(
        folder.path().join("plan.md"),
        "# Plan\n- [ ] write it\n- [x] start\n- [ ] ship it\n",
    )
    .unwrap();
    fs::write(
        folder.path().join("projects/old.md"),
        "old\n\n- [ ] tidy up\n",
    )
    .unwrap();
    let plugins = TempDir::new().unwrap();
    fs::write(plugins.path().join("tasks.wasm"), TASKS_PLUGIN).unwrap();
    let flags = Flags {
        path: Some(folder.path().to_path_buf()),
        config: toml::from_str(config).unwrap(),
        config_problem: None,
        last_place: None,
        state_file: None,
        config_file: config_file.map(Path::to_path_buf),
        plugin_folder: Some(plugins.path().to_path_buf()),
        keymap_preset: pothi_keymap::DEFAULT_PRESET,
    };
    let (mut pothi, task) = Pothi::init(Core::default(), flags);
    drive(&mut pothi, task);
    (folder, plugins, pothi)
}

/// `start_with_plugins` with `plan.md` open and the Context panel showing
/// the plugins' sections alone: Pothi's own are folded away, so that a
/// plugin's rows, which come last, are in the window the tests look at.
fn with_plugins(config: &str) -> (TempDir, TempDir, Pothi) {
    let (folder, plugins, mut pothi) = start_with_plugins(config);
    select(&mut pothi, "plan");
    send(&mut pothi, Message::ShowContext(true));
    for section in [
        ContextSection::Outline,
        ContextSection::Backlinks,
        ContextSection::Versions,
        ContextSection::Tags,
    ] {
        let fold = ContextEvent::ToggleSection(section);
        send(&mut pothi, Message::Context(fold));
    }
    (folder, plugins, pothi)
}

/// The rows of the one running plugin's panel: each one's text and id.
fn plugin_rows(pothi: &Pothi) -> Vec<(String, String)> {
    let (_, panel) = pothi.plugins.panels().next().expect("a plugin's panel");
    let rows = panel.rows.iter();
    rows.filter_map(|row| match row {
        PanelRow::Item(item) => Some((item.text.clone(), item.id.clone())),
        PanelRow::Heading(_) | PanelRow::Text(_) => None,
    })
    .collect()
}

/// Tells the plugin `tasks` of `gesture` and lets all that follows finish.
fn tell_plugin(pothi: &mut Pothi, gesture: Gesture) {
    let call = PluginEvent::Call(tasks_plugin(), gesture);
    send(pothi, Message::Plugin(call));
}

/// What Pothi tells the user, without the marks Fluent puts around
/// names.
fn told(pothi: &Pothi) -> Option<String> {
    let error = pothi.session.error()?;
    Some(error.replace(['\u{2068}', '\u{2069}'], ""))
}

#[test]
fn a_plugin_turned_on_shows_its_panel_and_leads_to_a_tasks_place() {
    let (_folder, _plugins, mut pothi) = with_plugins(TASKS_ON);
    assert_eq!(pothi.session.error(), None);
    let texts: Vec<String> = plugin_rows(&pothi).into_iter().map(|row| row.0).collect();
    assert_eq!(texts, ["write it", "ship it", "tidy up"]);
    // The fixture captions a row with its note's path; a press on the row
    // goes where the plugin says.
    assert!(panel_shows(&pothi, "projects/old.md"));
    click_in_panel(&mut pothi, "projects/old.md");
    assert_eq!(open_note(&pothi), Some("projects/old.md"));
    assert_eq!(pothi.session.document().head(), Position::new(2, 0));
    // Its section folds away and opens again.
    let fold = || Message::Plugin(PluginEvent::ToggleSection(tasks_plugin()));
    send(&mut pothi, fold());
    assert!(!panel_shows(&pothi, "projects/old.md"));
    send(&mut pothi, fold());
    assert!(panel_shows(&pothi, "projects/old.md"));
}

#[test]
fn a_plugins_tick_is_made_by_pothi_on_disk_or_in_the_editor() {
    let (folder, _plugins, mut pothi) = with_plugins(TASKS_ON);
    let tick = |pothi: &mut Pothi, text: &str| {
        let rows = plugin_rows(pothi);
        let (_, id) = rows.into_iter().find(|row| row.0 == text).expect("a row");
        tell_plugin(pothi, Gesture::Toggled(id));
    };
    // In a note that is not open, on disk, with its text from before kept.
    tick(&mut pothi, "tidy up");
    assert_eq!(pothi.session.error(), None);
    assert_eq!(
        fs::read_to_string(folder.path().join("projects/old.md")).unwrap(),
        "old\n\n- [x] tidy up\n"
    );
    let vault = pothi.vault.clone().expect("a vault is open");
    let old = VaultPath::new("projects/old.md").unwrap();
    let versions = vault.versions(&old).unwrap();
    assert_eq!(
        vault.read_version(&old, &versions[0]).unwrap(),
        "old\n\n- [ ] tidy up\n"
    );
    // The panel follows the index.
    let texts: Vec<String> = plugin_rows(&pothi).into_iter().map(|row| row.0).collect();
    assert_eq!(texts, ["write it", "ship it"]);

    // In the open note, in the editor, as one step to undo.
    tick(&mut pothi, "write it");
    assert_eq!(
        pothi.session.document().text(),
        "# Plan\n- [x] write it\n- [x] start\n- [ ] ship it\n"
    );
    send(&mut pothi, Message::Edit(Action::Undo));
    assert_eq!(
        pothi.session.document().text(),
        "# Plan\n- [ ] write it\n- [x] start\n- [ ] ship it\n"
    );
}

#[test]
fn a_plugins_edit_that_no_longer_fits_changes_nothing() {
    let (folder, _plugins, mut pothi) = with_plugins(TASKS_ON);
    let stale = |note: &str| {
        let note = VaultPath::new(note).unwrap();
        LineEdit::new(note, 0, "[ ] gone", "[x] gone").unwrap()
    };
    let task = pothi.make_plugin_edit(stale("plan.md"));
    drive(&mut pothi, task);
    assert_eq!(
        pothi.session.document().text(),
        "# Plan\n- [ ] write it\n- [x] start\n- [ ] ship it\n"
    );
    assert_eq!(pothi.session.error(), None);
    let task = pothi.make_plugin_edit(stale("projects/old.md"));
    drive(&mut pothi, task);
    assert_eq!(
        told(&pothi).as_deref(),
        Some("old changed, so the plugin's change was not made.")
    );
    assert_eq!(
        fs::read_to_string(folder.path().join("projects/old.md")).unwrap(),
        "old\n\n- [ ] tidy up\n"
    );
    // With no vault there is no note to change.
    pothi.vault = None;
    let task = pothi.make_plugin_edit(stale("projects/old.md"));
    assert!(!drive(&mut pothi, task));
}

#[test]
fn a_plugins_commands_are_found_in_the_palette_and_run() {
    let (_folder, _plugins, mut pothi) = with_plugins(TASKS_ON);
    send(&mut pothi, Message::Switcher(SwitcherEvent::ShowCommands));
    send(
        &mut pothi,
        Message::Switcher(SwitcherEvent::Query(">fixture count".into())),
    );
    assert!(dialog_shows(&pothi, "Fixture: count a run"));
    // Under its name, the plugin that offers it.
    assert!(dialog_shows(&pothi, "tasks"));
    send(&mut pothi, Message::Switcher(SwitcherEvent::Submit));
    assert!(pothi.switcher.is_none());
    // The fixture's title counts its runs.
    assert!(panel_shows(&pothi, "(1)"));
}

#[test]
fn a_panel_with_more_rows_than_are_drawn_counts_the_rest() {
    let (_folder, _plugins, mut pothi) = with_plugins(TASKS_ON);
    tell_plugin(&mut pothi, Gesture::Run("flood".to_owned()));
    let (_, panel) = pothi.plugins.panels().next().expect("a panel");
    let count = running_plugins::rows_not_drawn(panel);
    assert!(count > 1000, "{count}");
    // The count stands under the rows drawn, far below a window's height.
    let mut tall = Simulator::with_size(
        cosmic::iced::Settings::default(),
        Size::new(800.0, 20_000.0),
        pothi.context_panel(),
    );
    let more = fl!("plugin-rows-more", count = count);
    assert!(text_at(&mut tall, &more).is_some(), "{more} is shown");
    // A row without a checkbox is drawn as its text alone, and so are a
    // heading, with its caption, and a line of text.
    for drawn in [
        "row 0",
        "a heading",
        "over rows",
        "a bare heading",
        "a line of text",
    ] {
        assert!(text_at(&mut tall, drawn).is_some(), "{drawn} is shown");
    }
    assert!(text_at(&mut tall, "row 1999").is_none());
    drop(tall);
}

#[test]
fn a_plugin_that_stops_is_told_and_runs_no_more() {
    let (_folder, _plugins, mut pothi) = with_plugins(TASKS_ON);
    tell_plugin(&mut pothi, Gesture::Run("trap".to_owned()));
    assert_eq!(
        told(&pothi).as_deref(),
        Some("The plugin tasks stopped and was turned off until the vault opens again.")
    );
    assert_eq!(pothi.plugins.names(), []);
    assert!(!panel_shows(&pothi, "projects/old.md"));
    // A gesture that was still on its way does nothing.
    tell_plugin(&mut pothi, Gesture::Refresh);
    assert_eq!(pothi.plugins.names(), []);
}

#[test]
fn a_plugin_that_cannot_start_is_told_by_name() {
    let (_folder, _plugins, pothi) = start_with_plugins("[plugins.absent]\n");
    assert_eq!(
        told(&pothi).as_deref(),
        Some("The plugin absent was not started: the plugins folder holds no file absent.wasm.")
    );
    assert_eq!(pothi.plugins.names(), []);
    let (_folder, _plugins, pothi) =
        start_with_plugins("[plugins.tasks]\nallow = [\"read-notes\"]\n");
    assert_eq!(
        told(&pothi).as_deref(),
        Some(
            "The plugin tasks was not started: it asks for more than its settings allow (change-notes)."
        )
    );
}

#[test]
fn plugins_run_only_when_turned_on_and_end_with_the_vault() {
    // The folder holds the plugin, and the settings do not name it.
    let (_folder, _plugins, pothi) = with_plugins("");
    assert_eq!(pothi.plugins.names(), []);
    assert_eq!(pothi.session.error(), None);

    let (_folder, _plugins, mut pothi) = with_plugins(TASKS_ON);
    assert_eq!(pothi.plugins.names(), [tasks_plugin()]);
    pothi.forget_vault();
    assert_eq!(pothi.plugins.names(), []);
    assert!(!panel_shows(&pothi, "projects/old.md"));
}

#[test]
fn the_todo_list_that_ships_inside_pothi_runs_once_turned_on() {
    let todo = PluginName::new("todo").unwrap();
    // Off, as every plugin is, until the settings name it.
    let (_folder, _plugins, pothi) = start_with_plugins("");
    assert_eq!(pothi.plugins.names(), []);

    let on = "[plugins.todo]\nallow = [\"read-notes\", \"change-notes\"]\n";
    let (folder, _plugins, mut pothi) = start_with_plugins(on);
    assert_eq!(pothi.session.error(), None);
    assert_eq!(pothi.plugins.names(), std::slice::from_ref(&todo));
    // Its command leads nowhere, so the Context panel shows with its
    // section open, even when that was folded away.
    send(
        &mut pothi,
        Message::Plugin(PluginEvent::ToggleSection(todo.clone())),
    );
    assert!(!pothi.shows_context_panel());
    send(&mut pothi, Message::Switcher(SwitcherEvent::ShowCommands));
    send(
        &mut pothi,
        Message::Switcher(SwitcherEvent::Query(">vault's tasks".into())),
    );
    send(&mut pothi, Message::Switcher(SwitcherEvent::Submit));
    assert!(pothi.shows_context_panel());
    assert!(pothi.plugins.is_open(&todo));
    let (_, panel) = pothi.plugins.panels().next().expect("the todo list");
    assert_eq!(panel.title, "Tasks");

    // A tick is made in the note, a version of its text kept first.
    let id = "projects/old.md\n2\ntidy up".to_owned();
    send(
        &mut pothi,
        Message::Plugin(PluginEvent::Call(todo, Gesture::Toggled(id))),
    );
    assert_eq!(
        fs::read_to_string(folder.path().join("projects/old.md")).unwrap(),
        "old\n\n- [x] tidy up\n"
    );
}

/// Presses `wanted` in the settings screen and sends what the press
/// asks for; says whether it asked for anything.
fn press_setting(pothi: &mut Pothi, wanted: &str) -> bool {
    let mut ui = Simulator::with_size(
        cosmic::iced::Settings::default(),
        Size::new(600.0, 8000.0),
        pothi.settings_view(),
    );
    let place = text_at(&mut ui, wanted).unwrap_or_else(|| panic!("{wanted} is shown"));
    press_at(&mut ui, place.center());
    let messages: Vec<Message> = ui.into_messages().collect();
    let asked = !messages.is_empty();
    for message in messages {
        send(pothi, message);
    }
    asked
}

#[test]
fn the_settings_screen_lists_plugins_and_turns_them_on_and_off() {
    let home = TempDir::new().unwrap();
    let file = home.path().join("config.toml");
    let (_folder, plugins, mut pothi) = start_with_plugins_at("", Some(&file));
    fs::write(plugins.path().join("text.wasm"), b"# A note").unwrap();
    send(&mut pothi, Message::Window(WindowEvent::ShowSettings(true)));
    for shown in [
        "Plugins",
        "todo",
        "Comes with Pothi. Reads your notes. Changes your notes.",
        "tasks",
        "From your plugins folder. Reads your notes. Changes your notes.",
        "text",
    ] {
        assert!(settings_show(&pothi, shown), "{shown} is shown");
    }
    assert_eq!(pothi.plugins.names(), []);

    // Turned on, a plugin is allowed what its row says and runs at once.
    assert!(press_setting(&mut pothi, "todo"));
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "[plugins.todo]\nallow = [\"read-notes\", \"change-notes\"]\n"
    );
    let todo = PluginName::new("todo").unwrap();
    assert_eq!(pothi.plugins.names(), std::slice::from_ref(&todo));
    assert!(press_setting(&mut pothi, "tasks"));
    assert_eq!(pothi.plugins.names(), [tasks_plugin(), todo]);

    // Turned off, it stops at once and its section leaves the file.
    assert!(press_setting(&mut pothi, "todo"));
    assert_eq!(pothi.plugins.names(), [tasks_plugin()]);
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "\n[plugins.tasks]\nallow = [\"read-notes\", \"change-notes\"]\n"
    );
    // A file that is no plugin has no switch to press.
    assert!(!press_setting(&mut pothi, "text"));
    assert_eq!(pothi.session.error(), None);

    // The list is read anew whenever the screen opens.
    send(
        &mut pothi,
        Message::Window(WindowEvent::ShowSettings(false)),
    );
    assert_eq!(pothi.plugin_list, PluginList::default());
    pothi.settings = Some(SettingsScreen::default());
    assert!(settings_show(&pothi, "Reading the plugins..."));
}

#[test]
fn a_plugin_setting_that_cannot_be_saved_leaves_the_plugins_as_they_run() {
    // No config file to save into, and no plugins folder.
    let folder = notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    send(&mut pothi, Message::Window(WindowEvent::ShowSettings(true)));
    assert!(settings_show(
        &pothi,
        "Turning a plugin on allows what it asks for."
    ));
    let run = pothi.plugins.run();
    assert!(press_setting(&mut pothi, "todo"));
    assert_eq!(pothi.plugins.run(), run);
    assert_eq!(pothi.plugins.names(), []);
    assert!(pothi.settings.as_ref().unwrap().notice().is_some());
}

/// A config file's text that turns on the todo list that ships inside
/// Pothi.
const TODO_ON: &str = "[plugins.todo]\nallow = [\"read-notes\", \"change-notes\"]\n";

#[test]
fn the_todo_list_shows_tasks_under_their_notes_and_goes_to_one() {
    let (_folder, _plugins, mut pothi) = with_plugins(TODO_ON);
    for shown in [
        "Tasks", "plan", "write it", "ship it", "old", "projects", "tidy up",
    ] {
        assert!(panel_shows(&pothi, shown), "{shown} is shown");
    }
    assert!(!panel_shows(&pothi, "start"), "a task done is not listed");
    // A press on a task of another note opens the note at its line.
    click_in_panel(&mut pothi, "tidy up");
    assert_eq!(open_note(&pothi), Some("projects/old.md"));
    assert_eq!(pothi.session.document().head(), Position::new(2, 0));
    // And on one of the open note, goes to its line there.
    select(&mut pothi, "plan");
    click_in_panel(&mut pothi, "ship it");
    assert_eq!(pothi.session.document().head(), Position::new(3, 0));
    // A note's name over its tasks is not pressed.
    let mut ui = simulator(pothi.context_panel());
    let heading = text_at(&mut ui, "old").expect("the note's name shows");
    press_at(&mut ui, heading.center());
    assert_eq!(ui.into_messages().count(), 0);
}

#[test]
fn a_vault_without_open_tasks_says_so_in_the_todo_list() {
    let folder = notes();
    let flags = Flags {
        path: Some(folder.path().to_path_buf()),
        config: toml::from_str(TODO_ON).unwrap(),
        config_problem: None,
        last_place: None,
        state_file: None,
        config_file: None,
        plugin_folder: None,
        keymap_preset: pothi_keymap::DEFAULT_PRESET,
    };
    let (mut pothi, task) = Pothi::init(Core::default(), flags);
    drive(&mut pothi, task);
    send(&mut pothi, Message::ShowContext(true));
    let mut tall = Simulator::with_size(
        cosmic::iced::Settings::default(),
        Size::new(800.0, 4000.0),
        pothi.context_panel(),
    );
    assert!(text_at(&mut tall, "No open tasks in this vault.").is_some());
}

#[test]
fn a_press_on_a_footnote_goes_to_its_other_end() {
    let folder = notes();
    let text = "A claim[^1].\n\nMore.\n\n[^1]: The source.\n";
    fs::write(folder.path().join("plan.md"), text).unwrap();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    select(&mut pothi, "plan");
    send(&mut pothi, Message::Follow(Position::new(0, 8)));
    assert_eq!(open_note(&pothi), Some("plan.md"));
    assert_eq!(pothi.session.document().head(), Position::new(4, 0));
    send(&mut pothi, Message::Follow(Position::new(4, 1)));
    assert_eq!(pothi.session.document().head(), Position::new(0, 0));
    assert_eq!(pothi.session.error(), None);
}

/// A vault of three notes that last changed in the order `b`, `c`, `a`,
/// `a` the latest, and a folder.
fn dated_notes() -> TempDir {
    let folder = TempDir::new().unwrap();
    fs::create_dir(folder.path().join("work")).unwrap();
    for (name, seconds) in [
        ("a.md", 3_000_000),
        ("b.md", 1_000_000),
        ("c.md", 2_000_000),
    ] {
        let file = folder.path().join(name);
        fs::write(&file, name).unwrap();
        let moment = std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
        fs::File::options()
            .write(true)
            .open(file)
            .unwrap()
            .set_modified(moment)
            .unwrap();
    }
    folder
}

/// The names the file tree lists, top to bottom.
fn listed_names(pothi: &Pothi) -> Vec<String> {
    listed(pothi).into_iter().map(|(name, _)| name).collect()
}

/// Runs the command that shows the file tree in `order`, as a menu's
/// entry or the command palette does.
fn sort_tree(pothi: &mut Pothi, order: TreeOrder) {
    let command = Command::App(AppCommand::SortFileTree(order));
    send(pothi, Message::Window(WindowEvent::Run(command)));
}

#[test]
fn the_file_tree_is_sorted_as_asked_and_the_order_is_saved() {
    let folder = dated_notes();
    let home = TempDir::new().unwrap();
    let file = home.path().join("config.toml");
    fs::write(&file, "# Mine.\n[editor]\ntext_size = 18\n").unwrap();
    let flags = Flags {
        path: Some(folder.path().to_path_buf()),
        config: Config::default(),
        config_problem: None,
        last_place: None,
        state_file: None,
        config_file: Some(file.clone()),
        plugin_folder: None,
        keymap_preset: pothi_keymap::DEFAULT_PRESET,
    };
    let (mut pothi, task) = Pothi::init(Core::default(), flags);
    drive(&mut pothi, task);
    assert_eq!(listed_names(&pothi), ["work", "a", "b", "c"]);
    assert_eq!(pothi.menu_state().tree_order, TreeOrder::AToZ);

    sort_tree(&mut pothi, TreeOrder::NewestFirst);
    assert_eq!(listed_names(&pothi), ["work", "a", "c", "b"]);
    assert_eq!(pothi.menu_state().tree_order, TreeOrder::NewestFirst);
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "# Mine.\n[editor]\ntext_size = 18\n\n[file_tree]\norder = \"newest-first\"\n"
    );
    assert_eq!(pothi.session.error(), None);

    sort_tree(&mut pothi, TreeOrder::OldestFirst);
    assert_eq!(listed_names(&pothi), ["work", "b", "c", "a"]);
    sort_tree(&mut pothi, TreeOrder::ZToA);
    assert_eq!(listed_names(&pothi), ["work", "c", "b", "a"]);
    assert!(
        fs::read_to_string(&file)
            .unwrap()
            .ends_with("order = \"z-to-a\"\n")
    );
    // Finding a note by its name goes by the listing, whatever the tree
    // shows.
    let first = &pothi.explorer.tree().entries()[1];
    assert_eq!(first.path.as_str(), "a.md");
}

#[test]
fn an_order_that_cant_be_saved_holds_until_pothi_closes_and_says_so() {
    let folder = dated_notes();
    let mut pothi = start(Some(folder.path().to_path_buf()));
    sort_tree(&mut pothi, TreeOrder::NewestFirst);
    assert_eq!(listed_names(&pothi), ["work", "a", "c", "b"]);
    assert_eq!(
        pothi.session.error(),
        Some(fl!("file-tree-order-not-saved").as_str())
    );
}

#[test]
fn the_file_tree_starts_in_the_order_the_config_file_names() {
    let folder = dated_notes();
    let config: Config = toml::from_str("[file_tree]\norder = \"oldest-first\"").unwrap();
    let pothi = start_with(Some(folder.path().to_path_buf()), config, None);
    assert_eq!(listed_names(&pothi), ["work", "b", "c", "a"]);

    // An order the file misspells leaves the tree going from A to Z, and
    // is told at the start.
    let config: Config = toml::from_str("[file_tree]\norder = \"by-size\"").unwrap();
    let pothi = start_with(Some(folder.path().to_path_buf()), config.clone(), None);
    assert_eq!(listed_names(&pothi), ["work", "a", "b", "c"]);
    let pothi = start_with(None, config, None);
    assert!(
        pothi
            .session
            .error()
            .is_some_and(|told| told.contains("file_tree.order")),
        "{:?}",
        pothi.session.error()
    );
}
