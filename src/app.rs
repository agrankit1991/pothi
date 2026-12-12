// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pothi's window: the COSMIC application that holds the live-preview editor.

use crate::fl;
use cosmic::app::{Core, Task};
use cosmic::prelude::*;
use cosmic::widget;
use pothi_editor::{Action, Document, live_preview};
use std::path::{Path, PathBuf};

/// The note Pothi shows when started without one.
const WELCOME: &str = include_str!("../resources/welcome.md");

/// What Pothi starts with, taken from the command line.
pub(crate) struct Flags {
    /// The markdown file to open; `None` shows the welcome note.
    pub(crate) note: Option<PathBuf>,
}

/// Pothi's state: the note being edited.
pub(crate) struct Pothi {
    core: Core,
    document: Document,
    /// Why the note named at startup could not be read, shown above the
    /// editor until the window closes.
    open_error: Option<String>,
}

/// Everything that changes Pothi's state.
#[derive(Debug, Clone)]
pub(crate) enum Message {
    /// An edit the editor requested.
    Edit(Action),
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
        let opened = flags
            .note
            .as_deref()
            .map(|path| (path, std::fs::read_to_string(path)));
        let (text, title, open_error) = match opened {
            Some((path, Ok(text))) => (text, note_title(path), None),
            Some((path, Err(error))) => (
                WELCOME.to_owned(),
                fl!("welcome-title"),
                Some(fl!(
                    "open-failed",
                    path = path.display().to_string(),
                    error = error.to_string()
                )),
            ),
            None => (WELCOME.to_owned(), fl!("welcome-title"), None),
        };
        let mut pothi = Self {
            core,
            document: Document::new(&text),
            open_error,
        };
        let task = pothi
            .core
            .main_window_id()
            .map_or_else(Task::none, |id| pothi.set_window_title(title, id));
        (pothi, task)
    }

    fn view(&self) -> Element<'_, Message> {
        let editor = live_preview(&self.document).on_action(Message::Edit);
        match &self.open_error {
            Some(error) => {
                cosmic::iced::widget::column![widget::warning(error.as_str()), editor].into()
            }
            None => editor.into(),
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Edit(action) => self.document.perform(action),
        }
        Task::none()
    }
}

/// The window title for the note at `path`: its file name, then Pothi's.
fn note_title(path: &Path) -> String {
    let note = path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    fl!("window-title", note = note)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic::Application as _;
    use pothi_editor::Position;

    /// Starts Pothi as the command line would, without a window.
    fn start(note: Option<PathBuf>) -> Pothi {
        Pothi::init(Core::default(), Flags { note }).0
    }

    /// A note file under the system's temporary directory, unique to `name`.
    fn note_file(name: &str, text: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("pothi-app-{}-{name}.md", std::process::id()));
        std::fs::write(&path, text).expect("the temporary directory is writable");
        path
    }

    #[test]
    fn without_a_note_the_welcome_note_opens() {
        let pothi = start(None);
        assert_eq!(pothi.document.text(), WELCOME);
        assert_eq!(pothi.open_error, None);
    }

    #[test]
    fn a_named_note_opens_with_its_text() {
        let path = note_file("named", "# Plan\nwrite it");
        let pothi = start(Some(path.clone()));
        std::fs::remove_file(&path).expect("the note is removable");
        assert_eq!(pothi.document.text(), "# Plan\nwrite it");
        assert_eq!(pothi.open_error, None);
    }

    #[test]
    fn a_note_that_cannot_be_read_shows_why_above_the_welcome_note() {
        let path = std::env::temp_dir().join("pothi-app-missing/none.md");
        let pothi = start(Some(path.clone()));
        assert_eq!(pothi.document.text(), WELCOME);
        let error = pothi.open_error.expect("the failure is reported");
        assert!(error.contains(&path.display().to_string()), "{error}");
    }

    #[test]
    fn edits_from_the_editor_change_the_note() {
        let mut pothi = start(None);
        let _ = pothi.update(Message::Edit(Action::SelectAll));
        let _ = pothi.update(Message::Edit(Action::Insert("new".into())));
        assert_eq!(pothi.document.text(), "new");
        assert_eq!(pothi.document.head(), Position::new(0, 3));
    }

    #[test]
    fn typing_in_the_window_reaches_update_as_edits() {
        for note in [
            None,
            Some(std::env::temp_dir().join("pothi-app-missing/none.md")),
        ] {
            let pothi = start(note);
            let mut ui = iced_test::simulator(pothi.view());
            ui.typewrite("a");
            let messages: Vec<_> = ui.into_messages().collect();
            assert!(
                matches!(messages.as_slice(), [Message::Edit(Action::Insert(text))] if text == "a"),
                "{messages:?}"
            );
        }
    }

    #[test]
    fn the_window_title_names_the_note_file() {
        // Fluent isolates each argument (U+2068 to U+2069), so a
        // right-to-left file name cannot reorder the rest of the title.
        assert_eq!(
            note_title(Path::new("/notes/plan.md")),
            "\u{2068}plan.md\u{2069} - Pothi"
        );
        assert_eq!(note_title(Path::new("/")), "\u{2068}/\u{2069} - Pothi");
    }
}
