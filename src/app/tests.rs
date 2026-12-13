// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `app.rs`. As its child module they reach its
//! private items.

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
        messages
            .iter()
            .any(|message| matches!(message, Message::Edit(Action::Insert(text)) if text == "a")),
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
