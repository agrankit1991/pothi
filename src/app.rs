// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pothi's window: the COSMIC application around the [`Session`]. It turns
//! input into session calls, carries out the session's effects (note and
//! file work on a background thread, opening a vault, exiting), lists the
//! vault's folders and notes in the navigation bar, shows the dialogs that
//! create, rename, move and trash them, and watches the vault for changes
//! made by other programs.

use crate::app_command::{AppCommand, Command, is_known};
use crate::background_run::{Run, RunTicket};
use crate::command_names;
use crate::comparison::{Comparison, Row};
use crate::config_change::ConfigChange;
use crate::config_file::{self, Config};
use crate::context_sections::{ContextSection, ContextSections};
use crate::copied_secret::{self, CopiedSecret};
use crate::destination::{Destination, destination, heading_spot, without_md};
use crate::drag_label::drag_label;
use crate::editor_menu;
use crate::editor_settings::TEXT_SIZES;
use crate::explorer::Explorer;
use crate::export_flow::{self, ExportFlow};
use crate::file_change::FileChange;
use crate::file_drag::{DropFolder, FileDrag, TreeDrop, link_drop};
use crate::file_form::{self, FileForm, Problem, Purpose};
use crate::fl;
use crate::folder_encryption::{FolderEncryption, Refusal};
use crate::idle_lock::IdleLock;
use crate::import_flow::{self, ClashChoice, ImportFlow, Original, OriginalTrash, Stage};
use crate::installed_plugins::InstalledPlugins;
use crate::link_question::LinkQuestion;
use crate::link_suggestions::LinkSuggestions;
use crate::main_menu::{self, MenuState};
use crate::menu_entry::{EntryState, MenuEntry};
use crate::menu_shortcuts;
use crate::navigation_history::Direction;
use crate::note_embeds::{EmbedTicket, NoteEmbeds};
use crate::note_images::{self, ImageTicket, NoteImages, Unshown};
use crate::note_lookup::Scope;
use crate::note_outline::NoteOutline;
use crate::note_search::{NoteSearch, Step, Tally};
use crate::note_spot::{AwaitedSpot, NoteSpot, SpotInNote, Wait};
use crate::note_status::NoteStatus;
use crate::note_template::TemplateValues;
use crate::password_form::{self, Field, PasswordForm, Submission};
use crate::plugin_list::{self, ListedPlugin, PluginList};
use crate::plugin_name::PluginName;
use crate::plugin_notes::VaultView;
use crate::press_sensor::press_sensor;
use crate::private_memory;
use crate::quick_switcher::{Choice, QuickSwitcher};
use crate::running_plugins::{self, Gesture, RunningPlugins, Starts};
use crate::secret_text::SecretText;
use crate::session::{Answer, Effect, Intent, Outcome, Prompt, SaveState, Session, Ticket};
use crate::settings_screen::{
    self, SettingsEvent, SettingsNotice, SettingsScreen, ShortcutRow, shortcut_groups,
};
use crate::single_flight::{FlightTicket, SingleFlight};
use crate::split_view::{Beside, SplitView};
use crate::state_file::{self, LastPlace};
use crate::tag_list::TagList;
use crate::text_query::{MatchSwitch, Matching};
use crate::todo_list;
use crate::vault_replace::{ReplaceStage, Replaced, VaultReplace};
use crate::vault_search::{self, FoundLine, VaultSearch, VaultTally};
use crate::version_history::{HistoryOutcome, HistoryWork, OpenedVersion, Reading, VersionHistory};
use crate::version_time::{VersionDay, VersionTime};
use ashpd::desktop::open_uri::{OpenDirectoryRequest, OpenFileRequest};
use cosmic::Application as _;
use cosmic::app::{Core, Task};
use cosmic::cosmic_theme::palette::WithAlpha;
use cosmic::iced::advanced::text::{Ellipsize, EllipsizeHeightLimit};
use cosmic::iced::futures::{SinkExt, Stream, StreamExt, channel::mpsc};
use cosmic::iced::keyboard::{self, Key};
use cosmic::iced::widget::scrollable;
use cosmic::iced::{
    Alignment, Background, Event, Length, Subscription, clipboard, event, mouse, stream, window,
};
use cosmic::prelude::*;
use cosmic::widget::{
    self, ContextDrawer, button, context_drawer, icon, list, menu, nav_bar, text, text_input,
    tooltip,
};
use jiff::tz::TimeZone;
use pothi_editor::{
    Action, CommandStep, EditorCommand, EmbedImage, Position, Reveal, Shortcuts, SuggestionEvent,
    live_preview,
};
use pothi_index::Index;
use pothi_keymap::{Chord, Keymap};
use pothi_markdown::WebAddress;
use pothi_plugins::{LineEdit, Panel, Row as PanelRow, Sandbox};
use pothi_vault::{
    Clash, CopyCheck, CopyCheckReport, Entry, EntryKind, Export, ExportReport, Import,
    ImportReport, LeftOutReason, Stretching, Tree, Vault, VaultError, VaultPath,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant, SystemTime};

/// How long a burst of changes on disk gathers before the tree and the open
/// note follow it: long enough that a save or a sync lands as one update,
/// short enough to feel immediate.
const WATCH_WINDOW: Duration = Duration::from_millis(250);

/// How often the autosave timer ticks while the open note has unsaved
/// changes (D47): a note saves once its text stood still for a whole tick,
/// so between half a second and a second after typing stops.
const AUTOSAVE_TICK: Duration = Duration::from_millis(500);

/// How often an open encrypted vault checks whether it has been left alone
/// long enough to lock (D56): the lock lands at most this long after its
/// time.
const IDLE_TICK: Duration = Duration::from_secs(20);

/// How often a copied recovery key's time on the clipboard is checked
/// (D70).
const CLIPBOARD_TICK: Duration = Duration::from_secs(1);

/// How many notes the warning about links a rename couldn't update names
/// (D54); the rest are counted.
const MISSED_NAMES_SHOWN: usize = 3;

/// The note Pothi shows when no note is open.
const WELCOME: &str = include_str!("../resources/welcome.md");

/// What Pothi starts with, taken from the command line.
pub(crate) struct Flags {
    /// A folder to open as the vault, or a note to open with its folder as
    /// the vault; `None` shows the welcome note.
    pub(crate) path: Option<PathBuf>,
    /// The user's settings from the config file (D44).
    pub(crate) config: Config,
    /// Why the config file couldn't be used, to tell the user.
    pub(crate) config_problem: Option<String>,
    /// The vault and note open when Pothi last ran, reopened when `path`
    /// is `None` (D49).
    pub(crate) last_place: Option<LastPlace>,
    /// Where to remember the vault and note open, for the next start;
    /// `None` remembers nothing.
    pub(crate) state_file: Option<PathBuf>,
    /// The config file's place, to tell the user where their settings
    /// live; `None` when the platform has no config folder.
    pub(crate) config_file: Option<PathBuf>,
    /// The folder plugins are read from (D99); `None` runs no plugin.
    pub(crate) plugin_folder: Option<PathBuf>,
}

/// A vault opened and listed in the background.
#[derive(Debug, Clone)]
pub(crate) struct OpenedVault {
    vault: Vault,
    tree: Tree,
    /// The note the command line named, found in the vault, to open next.
    note: Option<VaultPath>,
    /// The recovery key of an encrypted vault just made, to show once
    /// (D56).
    recovery_key: Option<SecretText>,
}

/// How opening a folder as the vault went.
#[derive(Debug, Clone)]
pub(crate) enum Opening {
    /// The vault is open and listed.
    Opened(OpenedVault),
    /// The folder is an encrypted vault, which opens with its password.
    Locked(PathBuf),
    /// The password or recovery key given is not the vault's.
    Refused,
    /// The folder did not open, and why.
    Failed(String),
}

/// What happens around an import of files into the vault (D66).
#[derive(Debug, Clone)]
pub(crate) enum ImportEvent {
    /// Ask the user for notes and images to bring into the folder they
    /// work in.
    ChooseFiles,
    /// Ask the user for a folder to bring into the folder they work in.
    ChooseFolder,
    /// What the user chose, with the vault folder proposed for it (the
    /// vault's top level for none); nothing when they chose nothing.
    Chosen(Option<VaultPath>, Vec<PathBuf>),
    /// The folder the user picked for what they chose, by its place in
    /// the dropdown.
    Folder(usize),
    /// Bring what was chosen into the folder shown.
    Confirm,
    /// How many files and folders a run of copying has brought in so far.
    Progress(RunTicket, usize),
    /// A run of copying ended, with what it did.
    Finished(RunTicket, ImportReport),
    /// Stop the copying after the file it is on.
    Stop,
    /// Whether the next answer goes for every file still asked about.
    ForAll(bool),
    /// What to do with the file asked about, whose name is taken.
    Choice(ClashChoice),
    /// Close the question where an import goes, importing nothing, or
    /// the report.
    Close,
    /// How many copies a check has read back and compared so far (D74).
    CheckProgress(RunTicket, usize),
    /// A check of the copies ended, with what it found; nothing when it
    /// was stopped.
    Checked(RunTicket, Option<CopyCheckReport>),
    /// Move the folder whose copies were checked to the trash.
    TrashOriginal,
    /// How that move went, with the reason when the trash did not take
    /// the folder.
    OriginalTrashed(Result<(), String>),
}

/// What happens around an export of notes from the vault as plain files
/// (D75).
#[derive(Debug, Clone)]
pub(crate) enum ExportEvent {
    /// Ask the user for a folder to write the whole vault into.
    ChooseForVault,
    /// The folder the user chose for the entry at this path, or for the
    /// whole vault for no path; no folder when they chose none.
    Into(Option<VaultPath>, Option<PathBuf>),
    /// The export with its place settled, or why it can't start.
    Planned(Result<Export, String>),
    /// Write the copy the user was asked about.
    Confirm,
    /// How many files and folders a run of writing has written so far.
    Progress(RunTicket, usize),
    /// A run of writing ended, with what it did.
    Finished(RunTicket, ExportReport),
    /// Stop the writing after the file it is on.
    Stop,
    /// Close the question, writing nothing, or the report.
    Close,
}

/// What happens around encrypted vaults (D56): making one, giving its
/// password, and locking it.
#[derive(Debug, Clone)]
pub(crate) enum EncryptedVaultEvent {
    /// Ask the user for a folder to make a new encrypted vault in.
    New,
    /// The folder chosen for a new encrypted vault, or `None` when the
    /// user cancelled.
    FolderChosen(Option<PathBuf>),
    /// Ask the user for a folder of readable notes to encrypt into a new
    /// vault beside it (D74).
    EncryptFolder,
    /// The folder chosen to encrypt, or `None` when the user cancelled.
    FolderToEncrypt(Option<PathBuf>),
    /// Something the user did in the password dialog.
    Password(PasswordEvent),
    /// The user has written the new vault's recovery key down.
    RecoveryKeyKept,
    /// Put the recovery key that shows on the clipboard, for a short
    /// while (D70).
    CopyRecoveryKey,
    /// The timer of a copied recovery key ticked at this moment.
    ClipboardTick(Instant),
    /// What the clipboard held once a copied recovery key's time was up,
    /// `None` when no text could be read.
    ClipboardRead(Option<SecretText>),
    /// Lock the encrypted vault that is open.
    Lock,
    /// The user pressed a key or a button at this moment, which keeps an
    /// encrypted vault from locking.
    Activity(Instant),
    /// The idle timer ticked at this moment, while an encrypted vault is
    /// open.
    IdleTick(Instant),
}

/// What the user did in the dialog that asks for an encrypted vault's
/// password (D56).
#[derive(Debug, Clone)]
pub(crate) enum PasswordEvent {
    /// Typed in a field.
    Typed(Field, SecretText),
    /// Asked to see what is typed, or to hide it again.
    ToggleShown,
    /// Went from the password to the recovery key, or back.
    ToggleRecovery,
    /// Pressed the dialog's button, or Enter in a field.
    Submit,
    /// Closed the dialog.
    Cancel,
}

/// Pothi's state.
pub(crate) struct Pothi {
    core: Core,
    session: Session,
    vault: Option<Vault>,
    explorer: Explorer,
    /// The window title last set, so it is sent only when it changes.
    title: String,
    /// The file dialog showing, if any.
    form: Option<FileForm>,
    /// The entry last right-clicked in the file tree, which its menu acts
    /// on.
    menu_entry: Option<Entry>,
    /// A note pressed in the file tree, and dragged once the pointer moves
    /// far enough to link it in the open note (D45).
    file_drag: Option<FileDrag>,
    /// The vault's index as last read; empty until the first read lands.
    index: Arc<Index>,
    /// The read of the index under way, one at a time.
    indexing: SingleFlight,
    /// The open note's images, read so far (D55).
    images: NoteImages,
    /// The notes the open note embeds, read so far (D95).
    embeds: NoteEmbeds,
    /// The quick switcher, while it shows.
    switcher: Option<QuickSwitcher>,
    /// The notes offered while a link is typed in the open note.
    links: LinkSuggestions,
    /// The search in the open note, whose bar shows over the note (D77).
    search: NoteSearch,
    /// The search across the vault's notes, shown as a dialog (D79).
    vault_search: VaultSearch,
    /// The part of that dialog that replaces what the search found (D86).
    vault_replace: VaultReplace,
    /// The spot of a note a found line or a followed link leads to,
    /// while its note is on its way into the editor (D79, D80).
    awaited_spot: Option<AwaitedSpot>,
    /// Which shortcut runs which command (D43).
    keymap: Keymap,
    /// Every command with its name, for the command palette (D93).
    commands: Vec<(Command, String)>,
    /// The keymap's shortcuts as the editor answers them.
    shortcuts: Shortcuts,
    /// The keymap's chords as menus draw them beside their entries (D72).
    key_binds: HashMap<menu::KeyBind, Command>,
    /// Whether the dialog that says what Pothi is shows.
    shows_about: bool,
    /// The web page or mail address a click asked for, while the user is
    /// asked whether to open it (D82).
    link_question: Option<LinkQuestion>,
    /// The config file's place, shown in that dialog and written by the
    /// settings screen.
    config_file: Option<PathBuf>,
    /// The settings in use, as the config file holds them (D44).
    config: Config,
    /// The settings screen, while it shows in the Context panel's place
    /// (D73).
    settings: Option<SettingsScreen>,
    /// Where the vault and note open are remembered (D49).
    state_file: Option<PathBuf>,
    /// The place last remembered there, or read from there at start.
    place_kept: Option<LastPlace>,
    /// The tabs remembered from the last run with their vault's folder,
    /// until that vault has opened (D91).
    tabs_to_restore: Option<(PathBuf, Vec<VaultPath>)>,
    /// The open note's earlier versions, in the Context panel (D53).
    history: VersionHistory,
    /// The headings of the note in the editor, in the Context panel (D59).
    outline: NoteOutline,
    /// Which of the Context panel's sections are folded away.
    sections: ContextSections,
    /// Which of the vault's tags shows its notes in the Context panel (D87).
    tags: TagList,
    /// The note shown beside the open one, while the window is split
    /// (D96).
    split: SplitView,
    /// The plugins there are to turn on: those inside Pothi (D103) and
    /// those of the user's plugins folder (D99).
    installed: InstalledPlugins,
    /// Those plugins as the settings screen lists them (D104).
    plugin_list: PluginList,
    /// The plugins running for the open vault, with what each shows
    /// (D101).
    plugins: RunningPlugins,
    /// The line the editor was last asked to show: the heading picked in
    /// the outline.
    reveal: Option<Reveal>,
    /// The computer's time zone, read at start, in which versions are
    /// dated.
    time_zone: TimeZone,
    /// What time it is, for naming today's note and filling a template
    /// (D94): the system's clock, which tests replace.
    clock: fn() -> SystemTime,
    /// The dialog asking for an encrypted vault's password, while it shows
    /// (D56).
    password_form: Option<PasswordForm>,
    /// The recovery key of the encrypted vault just made, until the user
    /// has written it down (D56).
    recovery_key: Option<SecretText>,
    /// Whether the recovery key that shows was copied, so its dialog says
    /// what happens to the clipboard (D70).
    recovery_key_is_copied: bool,
    /// The recovery key on the clipboard and when it comes off (D70).
    copied_secret: CopiedSecret,
    /// The import under way or just over, with its questions and report
    /// (D66).
    import: ImportFlow,
    /// The export of notes as plain files that is under way (D75).
    export: ExportFlow,
    /// The folder being encrypted into a new vault, from the moment it is
    /// chosen until that vault opens and takes its contents (D74).
    encrypting: Option<FolderEncryption>,
    /// When an encrypted vault left alone locks (D56).
    idle_lock: IdleLock,
    /// How hard a new password is made to guess. Tests lower it, since the
    /// full cost is about a second a password by design.
    stretching: Stretching,
}

/// The choices in a navigation entry's menu. The entry is the one
/// right-clicked last, which [`Pothi`] keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EntryAction {
    /// A new note in the folder, or beside the note.
    NewNote,
    /// A new folder in the folder, or beside the note.
    NewFolder,
    /// Bring notes and images from outside into the folder (D66).
    ImportFiles,
    /// Bring a folder from outside into the folder (D66).
    ImportFolder,
    /// Rename or move the entry.
    Rename,
    /// Move the entry to the trash.
    Trash,
    /// Show the entry selected in its folder, in the desktop's file manager.
    ShowInFolder,
    /// Copy the entry's full path on disk.
    CopyFullPath,
    /// Copy the entry's path from the vault's folder, as links write it.
    CopyRelativePath,
    /// Write the entry, with all under it, outside the vault as plain
    /// files (D75).
    Export,
}

impl menu::Action for EntryAction {
    type Message = cosmic::Action<Message>;

    fn message(&self) -> cosmic::Action<Message> {
        cosmic::Action::App(Message::Entry(*self))
    }
}

/// A menu's entry runs its command.
impl menu::Action for Command {
    type Message = Message;

    fn message(&self) -> Message {
        Message::Window(WindowEvent::Run(*self))
    }
}

/// A notice shown over the note, which stays until the user closes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Notice {
    /// The failure the session reports.
    Error,
    /// Which notes' links a rename couldn't update.
    LinkReport,
}

/// What happens to the window around the note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WindowEvent {
    /// The user picked an entry of the menu bar (D72) or of the editor's
    /// menu (D71), which runs this command.
    Run(Command),
    /// Shows or hides the file tree.
    ToggleFileTree,
    /// Closes every folder of the file tree.
    CollapseFolders,
    /// What is typed in the filter over the file tree changed (D98).
    FilterTree(String),
    /// Shows or closes the dialog that says what Pothi is.
    ShowAbout(bool),
    /// Shows the settings screen in the Context panel's place, or closes
    /// it (D73).
    ShowSettings(bool),
}

/// One command of the settings screen with its shortcuts and the buttons
/// that change them; while `recording` is this command, the wait for its
/// new shortcut.
fn shortcut_row<'a>(row: ShortcutRow, recording: Option<Command>) -> Element<'a, Message> {
    let command = row.command;
    let event = |event: SettingsEvent| Message::Settings(event);
    if recording == Some(command) {
        let cancel = button::text(fl!("cancel")).on_press(event(SettingsEvent::StopRecording));
        return widget::settings::item::builder(row.name)
            .description(fl!("settings-recording"))
            .control(cancel)
            .into();
    }
    let has_shortcut = !row.chords.is_empty();
    let chords = if has_shortcut {
        row.chords.join(", ")
    } else {
        fl!("settings-no-shortcut")
    };
    let change =
        button::text(fl!("settings-change")).on_press(event(SettingsEvent::Record(command)));
    let remove = button::icon(icon::from_name("edit-delete-symbolic"))
        .on_press_maybe(has_shortcut.then(|| event(SettingsEvent::Unbind(command))));
    let reset = button::icon(icon::from_name("edit-undo-symbolic")).on_press_maybe(
        row.is_users
            .then(|| event(SettingsEvent::UsePreset(command))),
    );
    let buttons = cosmic::iced::widget::row![
        change,
        with_tooltip(remove, fl!("settings-remove")),
        with_tooltip(reset, fl!("settings-reset")),
    ]
    .align_y(Alignment::Center);
    widget::settings::item::builder(row.name)
        .description(chords)
        .control(buttons)
        .into()
}

/// How wide the menu bar's menus and the editor's menu are drawn, in
/// pixels: room for the longest label beside its shortcut, which libcosmic
/// cuts short otherwise.
const MENU_WIDTH: u16 = 300;

/// Names the editor, so the keyboard can be handed back to it.
static EDITOR: LazyLock<widget::Id> = LazyLock::new(|| widget::Id::new("pothi-editor"));

/// Names the menu bar to libcosmic, which keeps the bar's width under it
/// to fold the bar into one button when the header is too narrow.
static MENU_BAR: LazyLock<widget::Id> = LazyLock::new(|| widget::Id::new("pothi-menu-bar"));

/// The steps of dragging a note or image from the file tree: into the open
/// note to link or embed it (D46, D55), or onto a folder to move it there
/// (D57).
#[derive(Debug, Clone)]
pub(crate) enum TreeDrag {
    /// The user pressed a note or image in the file tree, which may become
    /// a drag.
    Pressed(VaultPath),
    /// The pointer moved, to this point in the window, while a file was
    /// pressed.
    Moved(f32, f32),
    /// The pointer is over the file tree's rows, this far below the top
    /// of the list.
    OverRows(f32),
    /// The pointer left the file tree, or the window.
    LeftTree,
    /// The left button came up, ending any press or drag: a file dragged
    /// over a folder in the tree moves there.
    Released,
    /// The user let go of a dragged file over the open note, at this
    /// position.
    Dropped(Position),
}

/// What happens to the quick switcher while it shows.
#[derive(Debug, Clone)]
pub(crate) enum SwitcherEvent {
    /// Show the switcher looking for a command: the command palette
    /// (D93).
    ShowCommands,
    /// The user typed in the switcher.
    Query(String),
    /// The user pressed Enter: go to the selected choice.
    Submit,
    /// The user clicked the choice at this place.
    Pick(usize),
    /// A press landed inside the switcher (D48).
    PressedInside,
    /// A mouse button or a touch went down anywhere in the window; one the
    /// switcher did not report as its own closes it (D48).
    Pressed,
}

/// What the user did in the Context panel's sections (D59).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ContextEvent {
    /// Picked a heading in the outline: go to the line it starts on.
    GoToLine(usize),
    /// Asked to fold a section away, or to open it again.
    ToggleSection(ContextSection),
    /// Pressed a tag in the list of the vault's tags, by its name: show
    /// its notes, or put them away (D87).
    ToggleTag(String),
    /// Show the panel with the vault's tasks in view (D97).
    ShowTasks,
    /// Pressed a task in the todo list: go to its line in its note.
    OpenTask {
        /// The task's note.
        note: VaultPath,
        /// Its line, from 0.
        line: usize,
    },
    /// Ticked a task in the todo list: mark it done in its note.
    TickTask {
        /// The task's note.
        note: VaultPath,
        /// Its line, from 0, when the list was drawn.
        line: usize,
        /// Its text when the list was drawn, which the line must still
        /// hold.
        text: String,
    },
    /// A task was ticked in a note that is not open, or why it was not.
    Ticked(Result<(), String>),
}

/// What happens with the plugins running for the open vault (D101).
#[derive(Debug, Clone)]
pub(crate) enum PluginEvent {
    /// The plugins the user turned on were started in the background, in
    /// this run of plugins, or why one was not.
    Started(u64, Starts),
    /// The user did something a plugin is told of: picked its command,
    /// pressed a row of its panel or a row's checkbox.
    Call(PluginName, Gesture),
    /// A plugin answered a call, or was stopped.
    Answered(running_plugins::Answer),
    /// Fold a plugin's section of the Context panel away, or open it
    /// again.
    ToggleSection(PluginName),
    /// The plugins there are to turn on were read for the settings
    /// screen (D104).
    Listed(Vec<ListedPlugin>),
    /// Turn a plugin on, allowing what the settings screen shows it asks
    /// for, or off.
    Turn(PluginName, bool),
}

/// What the user did with the tabs over the note (D91). A press on a tab
/// opens its note, as any open does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TabEvent {
    /// Close the tab of this note.
    Close(VaultPath),
    /// Close the tab showing.
    CloseShown,
    /// Go to the tab after the one showing (`true`) or before it.
    Step(bool),
    /// Split the window to show another tab's note beside the open one,
    /// or end the split (D96).
    ToggleSplit,
    /// Go to the note shown beside the open one in a split (D96).
    FocusOther,
}

/// What happens with daily notes and templates (D94).
#[derive(Debug, Clone)]
pub(crate) enum TemplateEvent {
    /// Open today's note, creating it when the day has none yet.
    OpenToday,
    /// Offer the templates, to put one into the open note.
    Choose,
    /// The text of the template picked came; `None` when it could not
    /// be read.
    Read(Option<String>),
}

/// What happens to the version history in the Context panel (D53).
#[derive(Debug, Clone)]
pub(crate) enum HistoryEvent {
    /// Versions were listed or read in the background.
    Done(HistoryOutcome),
    /// The user opened the version at this place in the list, to compare.
    Open(usize),
    /// The user went back from the opened version to the list.
    Close,
    /// The user restored the opened version.
    Restore,
}

/// What happens to the search in the open note (D77).
#[derive(Debug, Clone)]
pub(crate) enum SearchEvent {
    /// Show the bar over the note, its field focused.
    Show {
        /// Whether the row for the text to put in shows too.
        replaces: bool,
    },
    /// The user typed the text to look for.
    Query(String),
    /// The user typed the text to put in.
    Replacement(String),
    /// The user pressed a switch beside the field for the text looked
    /// for: the case of letters, whole words, or patterns.
    Toggle(MatchSwitch),
    /// The user asked for the row for the text to put in, or to hide it.
    ToggleReplaces,
    /// Go to the next or the previous place found.
    Step(Step),
    /// Put the replacement in the place the user is at, then go to the
    /// next.
    Replace,
    /// Put the replacement in every place found.
    ReplaceAll,
    /// Tab was pressed in this field of the bar.
    Tab(SearchField),
    /// A key press some widget took while the bar shows.
    Key(keyboard::Event),
    /// Close the bar.
    Close,
}

/// What happens to the search across the vault's notes (D79).
#[derive(Debug, Clone)]
pub(crate) enum VaultSearchEvent {
    /// Show the dialog.
    Show,
    /// The text looked for changed.
    Query(String),
    /// A switch beside the field was pressed.
    Toggle(MatchSwitch),
    /// The names of the notes to read changed.
    Names(String),
    /// The tags of the notes to read changed.
    Tags(String),
    /// A folder to read was picked, by its number among the choices.
    Folder(usize),
    /// A reading of the vault ended with what it found; `None` when it
    /// was stopped.
    Read(RunTicket, Option<vault_search::Found>),
    /// A line found was pressed.
    Press(usize),
    /// The text of a note came for the preview; `None` when the note
    /// could not be read.
    Previewed(VaultPath, Option<String>),
    /// Open the selected line's note at its place.
    Open,
    /// Close the dialog.
    Close,
    /// Something happened to the part of the dialog that replaces.
    Replace(VaultReplaceEvent),
}

/// What happens to the part of the vault search's dialog that replaces
/// what the search found (D86).
#[derive(Debug, Clone)]
pub(crate) enum VaultReplaceEvent {
    /// Show the dialog with the part that replaces.
    Show,
    /// Show the part that replaces, or put it away.
    Toggle,
    /// The text to put in changed.
    Template(String),
    /// Ask whether to replace what the search found.
    Ask,
    /// The question was answered: replace, or leave the notes alone.
    Answer(bool),
    /// Stop the replacement under way.
    Stop,
    /// A replacement ended, with what it did to the notes on disk.
    Done(RunTicket, Replaced),
}

/// The search bar's fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SearchField {
    /// The text looked for.
    Query,
    /// The text to put in.
    Replacement,
}

/// Everything that changes Pothi's state.
#[derive(Debug, Clone)]
pub(crate) enum Message {
    /// An edit the editor requested.
    Edit(Action),
    /// Go back or forward between the notes shown (D42).
    Go(Direction),
    /// The user picked or dismissed a note offered while typing a link.
    Suggestion(SuggestionEvent),
    /// Save the open note.
    Save,
    /// The autosave timer ticked while the open note had unsaved changes
    /// (D47).
    AutosaveTick,
    /// The user answered the current prompt.
    Answer(Answer),
    /// Ask the user for a folder to open as the vault.
    ChooseFolder,
    /// The folder the user chose, or `None` when they cancelled.
    FolderChosen(Option<PathBuf>),
    /// Note or file work finished.
    Done(Outcome),
    /// A vault opened in the background, asked for its password, or would
    /// not open.
    VaultOpened(Ticket, Opening),
    /// Something to do with making, unlocking or locking an encrypted
    /// vault (D56).
    EncryptedVault(EncryptedVaultEvent),
    /// Something to do with importing files into the vault (D66).
    Import(ImportEvent),
    /// Something happened around an export of notes as plain files (D75).
    Export(ExportEvent),
    /// A listing of the vault arrived, or why it failed.
    Scanned(FlightTicket, Result<Tree, String>),
    /// An index of the vault arrived, read alongside the listing with the
    /// same ticket; `None` when the vault could not be listed.
    Indexed(FlightTicket, Option<Arc<Index>>),
    /// An image the open note embeds was read, or why it shows a notice
    /// (D55).
    ImageRead(VaultPath, ImageTicket, Result<EmbedImage, Unshown>),
    /// A note the open note embeds was read; `None` when it could not be
    /// (D95).
    EmbedRead(VaultPath, EmbedTicket, Option<String>),
    /// The user followed the link at this position in the open note.
    Follow(Position),
    /// The user picked a note in a list (the Context panel's backlinks) to
    /// open.
    OpenNote(VaultPath),
    /// The user did something with the tabs over the note (D91).
    Tab(TabEvent),
    /// Something happened with daily notes and templates (D94).
    Template(TemplateEvent),
    /// Something happened with the plugins running (D101).
    Plugin(PluginEvent),
    /// Show (`true`) or hide the Context panel.
    ShowContext(bool),
    /// The user did something in the Context panel's sections (D59).
    Context(ContextEvent),
    /// The user did something in the settings screen (D73).
    Settings(SettingsEvent),
    /// Something happened to the version history (D53).
    History(HistoryEvent),
    /// Show the quick switcher.
    OpenSwitcher,
    /// Something happened to the quick switcher while it shows.
    Switcher(SwitcherEvent),
    /// Something happened to the search in the open note (D77).
    Search(SearchEvent),
    /// Something happened to the search across the vault (D79).
    VaultSearch(VaultSearchEvent),
    /// Ask for a new note, in the folder the user is working in.
    NewNote,
    /// Ask for a new folder, in the folder the user is working in.
    NewFolder,
    /// A choice from a file tree entry's menu.
    Entry(EntryAction),
    /// The user clicked an entry in the file tree: a folder is selected and
    /// opens or closes, a note opens.
    EntryClicked(Entry),
    /// The user right-clicked an entry in the file tree, opening its menu.
    EntryMenu(Entry),
    /// Something happened to the window around the note: a menu's pick,
    /// the file tree, the dialog that says what Pothi is.
    Window(WindowEvent),
    /// A menu asks libcosmic for the popup it shows in.
    Surface(cosmic::surface::Action<Message>),
    /// A step of pressing and dragging a note from the file tree to link it
    /// (D46).
    TreeDrag(TreeDrag),
    /// The name typed in the file dialog.
    FormName(String),
    /// The folder picked in the file dialog, by its place in the list.
    FormFolder(usize),
    /// Carry out the file dialog.
    FormSubmit,
    /// Close the file dialog.
    FormCancel,
    /// A key press no widget used, for shortcuts.
    Key(keyboard::Event),
    /// The user asked to close Pothi.
    CloseRequested,
    /// The user has read a notice shown over the note.
    Dismiss(Notice),
    /// The user answered the question whether to open the web page or
    /// mail address a click asked for (D82): `true` opens it.
    OpenLink(bool),
    /// Another program changed files in the vault.
    FilesChanged,
    /// The desktop answered a request to show something outside Pothi: an
    /// entry in its folder (D39), or a web page or mail address a note
    /// links to (D81). A failure carries what to tell the user.
    DesktopAnswered(Result<(), String>),
    /// The vault and note open were remembered for the next start, or why
    /// they could not be (D49).
    PlaceKept(Result<(), String>),
    /// The vault could not be watched for changes, and why.
    WatchFailed(String),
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

    fn init(mut core: Core, flags: Flags) -> (Self, Task<Message>) {
        // The Context panel docks beside the note (D35), so reading a note
        // and its backlinks side by side never hides text.
        core.window.context_is_overlay = false;
        let mut pothi = Self {
            core,
            session: Session::new(WELCOME),
            vault: None,
            explorer: Explorer::default(),
            title: String::new(),
            form: None,
            menu_entry: None,
            file_drag: None,
            index: Arc::default(),
            indexing: SingleFlight::default(),
            images: NoteImages::default(),
            embeds: NoteEmbeds::default(),
            switcher: None,
            links: LinkSuggestions::default(),
            search: NoteSearch::default(),
            vault_search: VaultSearch::default(),
            vault_replace: VaultReplace::default(),
            awaited_spot: None,
            keymap: Keymap::default(),
            commands: command_names::named(),
            shortcuts: Shortcuts::default(),
            key_binds: HashMap::new(),
            shows_about: false,
            link_question: None,
            config_file: flags.config_file,
            config: Config::default(),
            settings: None,
            state_file: flags.state_file,
            place_kept: flags.last_place.clone(),
            tabs_to_restore: None,
            history: VersionHistory::default(),
            outline: NoteOutline::default(),
            sections: ContextSections::default(),
            tags: TagList::default(),
            split: SplitView::default(),
            installed: InstalledPlugins::new(flags.plugin_folder),
            plugin_list: PluginList::default(),
            plugins: RunningPlugins::default(),
            reveal: None,
            time_zone: TimeZone::system(),
            clock: SystemTime::now,
            password_form: None,
            recovery_key: None,
            recovery_key_is_copied: false,
            copied_secret: CopiedSecret::default(),
            import: ImportFlow::default(),
            export: ExportFlow::default(),
            encrypting: None,
            idle_lock: IdleLock::default(),
            stretching: Stretching::Full,
        };
        let problems: Vec<String> = flags
            .config_problem
            .into_iter()
            .inspect(|problem| tracing::warn!(target: "pothi::config", "{problem}"))
            .chain(pothi.apply_config(flags.config))
            .collect();
        if let Some(first) = problems.into_iter().next() {
            pothi.session.fail(fl!("config-problem", problem = first));
        }
        let work = match (flags.path, flags.last_place) {
            (Some(path), _) => pothi.start_at(&path),
            (None, Some(place)) => pothi.resume(place),
            (None, None) => Task::none(),
        };
        let title = pothi.refresh_title();
        (pothi, Task::batch([work, title]))
    }

    /// The header's buttons and the menu bar, as one element: libcosmic
    /// keeps the menu bar's state by its place among its siblings, and the
    /// file tree's toggle joins the header before them once a vault opens,
    /// which would move the bar one place along.
    fn header_start(&self) -> Vec<Element<'_, Message>> {
        let spacing = cosmic::theme::spacing().space_xxxs;
        vec![
            cosmic::iced::widget::Row::with_children(self.header_buttons())
                .spacing(spacing)
                .align_y(Alignment::Center)
                .into(),
        ]
    }

    fn context_drawer(&self) -> ContextDrawer<'_, Message> {
        if let Some(settings) = &self.settings {
            let close = Message::Window(WindowEvent::ShowSettings(false));
            return context_drawer(self.settings_view(), close)
                .title(fl!("settings"))
                .footer(self.settings_footer(settings));
        }
        context_drawer(self.context_panel(), Message::ShowContext(false))
            .title(fl!("context-panel"))
    }

    /// The status bar (D37): the open note's save state on the left; the
    /// caret's place, the word count and the Context panel's button, which
    /// shows how many notes link to the open one, on the right.
    fn footer(&self) -> Option<Element<'_, Message>> {
        let status = NoteStatus::of(&self.session);
        let state = status.save.map_or_else(String::new, |save| match save {
            SaveState::Saved => fl!("saved"),
            SaveState::Unsaved => fl!("unsaved"),
            SaveState::Saving => fl!("saving"),
        });
        let words = if status.counts_selection {
            fl!("selected-words", count = status.words)
        } else {
            fl!("word-count", count = status.words)
        };
        let caret = fl!("caret-place", line = status.line, column = status.column);
        let mut bar = cosmic::iced::widget::row![text::caption(state)]
            .spacing(16)
            .align_y(Alignment::Center);
        if let Some(report) = self.session.link_report()
            && !report.updated.is_empty()
        {
            let count = report.updated.len();
            bar = bar.push(text::caption(fl!("links-updated", count = count)));
        }
        bar = bar
            .push(cosmic::iced::widget::space().width(Length::Fill))
            .push(text::caption(caret))
            .push(text::caption(words));
        if self.vault.is_some() {
            let shown = self.shows_context_panel();
            let mut panel_icon = icon::from_svg_bytes(CONTEXT_PANEL_ICON);
            panel_icon.symbolic = true;
            let button = button::icon(panel_icon)
                .label(fl!("context-panel"))
                .selected(shown)
                .on_press(Message::ShowContext(!shown));
            bar = bar.push(widget::tooltip(
                button,
                widget::text(self.context_hint()),
                tooltip::Position::Top,
            ));
        }
        Some(bar.into())
    }

    fn nav_bar_enabled(&self) -> bool {
        self.vault.is_some()
    }

    /// The file tree, drawn by Pothi in the navigation bar's place so a note
    /// can be dragged from it into the open note to be linked (D40, D45).
    /// Each row is a button that opens or selects its entry on a click and
    /// offers the entry's menu on a right-click; pressing a note's row
    /// starts watching for a drag. While a file is pressed, the list
    /// reports where the pointer is over it, so the file can be dropped on
    /// a folder (D57); the strip under the last row stands for the vault's
    /// top level.
    fn nav_bar(&self) -> Element<'_, cosmic::Action<Message>> {
        let Some(vault) = &self.vault else {
            return cosmic::iced::widget::space().into();
        };
        let space = cosmic::theme::active().cosmic().spacing;
        let highlighted = self.explorer.highlighted(self.session.note());
        let drop_folder = self.file_drag.as_ref().and_then(FileDrag::drop_folder);
        let rows = self.explorer.visible().map(|entry| {
            let takes_drop =
                matches!(drop_folder, Some(DropFolder::Within(folder)) if *folder == entry.path);
            self.tree_row(entry, takes_drop || highlighted == Some(&entry.path))
        });
        let under_rows = cosmic::iced::widget::space()
            .width(Length::Fill)
            .height(ROW_HEIGHT);
        let hint_text = if self.explorer.tree().entries().is_empty() {
            Some(fl!("vault-empty"))
        } else if self.explorer.visible().next().is_none() {
            Some(fl!("tree-filter-none"))
        } else {
            None
        };
        let hint =
            hint_text.map(|hint| widget::container(text::body(hint)).padding(space.space_xs));
        let list = widget::column::with_children(rows.collect::<Vec<_>>())
            .push_maybe(hint)
            .push(under_rows)
            .spacing(space.space_xxs)
            .padding(space.space_xxs);
        // The areas are always there, so the rows keep their state when a
        // press starts; they report the pointer only while a file is
        // pressed.
        let is_pressed = self.file_drag.is_some();
        let top = f32::from(space.space_xxs);
        let mut list = widget::mouse_area(list);
        if is_pressed {
            list = list.on_move(move |point| {
                cosmic::Action::App(Message::TreeDrag(TreeDrag::OverRows(point.y - top)))
            });
        }
        let scroll = widget::scrollable(list)
            .class(cosmic::style::iced::Scrollable::Minimal)
            .height(Length::Fill);
        let header = self.tree_header(vault).map(cosmic::Action::App);
        // Typing narrows the tree to the names that hold it (D98).
        let filter = widget::container(
            widget::search_input(fl!("tree-filter"), self.explorer.filter())
                .on_input(|filter| {
                    cosmic::Action::App(Message::Window(WindowEvent::FilterTree(filter)))
                })
                .on_clear(cosmic::Action::App(Message::Window(
                    WindowEvent::FilterTree(String::new()),
                ))),
        )
        .padding([0, space.space_xs, space.space_xxs, space.space_xs]);
        // libcosmic shrinks the bar's place to its content, where a name
        // that fills its row would have no width: the tree sets its own.
        let tree = widget::container(cosmic::iced::widget::column![header, filter, scroll])
            .width(TREE_WIDTH)
            .height(Length::Fill)
            .class(cosmic::theme::Container::custom(nav_bar::nav_bar_style));
        let mut tree = widget::mouse_area(tree);
        if is_pressed {
            tree = tree.on_exit(cosmic::Action::App(Message::TreeDrag(TreeDrag::LeftTree)));
        }
        // The dragged file's name follows the pointer. It comes after the
        // tree, so the tree keeps its place in the row and with it its
        // state.
        let held = self.file_drag.as_ref().and_then(FileDrag::held);
        let label =
            held.map(|(file, (x, y))| drag_label(file.stem(), cosmic::iced::Point::new(x, y)));
        cosmic::iced::widget::row![tree].push_maybe(label).into()
    }

    fn on_app_exit(&mut self) -> Option<Message> {
        Some(Message::CloseRequested)
    }

    fn on_escape(&mut self) -> Task<Message> {
        if self.file_drag.take().is_some() {
            Task::none()
        } else if self.records_a_shortcut() {
            self.update(Message::Settings(SettingsEvent::StopRecording))
        } else if self.session.prompt().is_some() {
            self.update(Message::Answer(Answer::Cancel))
        } else if self.shows_about {
            self.shows_about = false;
            Task::none()
        } else if self.link_question.take().is_some() {
            Task::none()
        } else if self.recovery_key.is_some() {
            // The key shows once: only its own button closes it.
            Task::none()
        } else if self.password_form.is_some() {
            self.update(Message::EncryptedVault(EncryptedVaultEvent::Password(
                PasswordEvent::Cancel,
            )))
        } else if self.import.is_active() {
            // The question where an import goes and a report close;
            // copying stops by its button, and a question about a taken
            // name waits for its answer.
            self.import.close();
            Task::none()
        } else if self.export.is_active() {
            // The question whether to export and a report close; writing
            // stops by its button.
            self.export.close();
            Task::none()
        } else if self.form.is_some() {
            self.update(Message::FormCancel)
        } else if self.switcher.take().is_some() {
            Task::none()
        } else if self.vault_search.is_shown() {
            // A question about replacing is taken back first.
            if !self.vault_replace.cancel() {
                self.close_vault_search();
            }
            Task::none()
        } else if !self.search.is_shown() {
            Task::none()
        } else {
            self.update(Message::Search(SearchEvent::Close))
        }
    }

    fn dialog(&self) -> Option<Element<'_, Message>> {
        // A question about the open note shows over a file dialog, which
        // comes back once it is answered.
        if self.session.prompt().is_none() {
            if self.shows_about {
                return Some(about_dialog(self.config_file.as_deref()));
            }
            if let Some(question) = &self.link_question {
                return Some(link_question_dialog(question));
            }
            if let Some(key) = &self.recovery_key {
                return Some(recovery_key_dialog(key, self.recovery_key_is_copied));
            }
            if let Some(form) = &self.password_form {
                let encrypts = self.encrypting.as_ref().map(|plan| plan.source.as_path());
                return Some(password_dialog(form, encrypts));
            }
            if let Some(stage) = self.import.stage() {
                return Some(import_dialog(
                    &stage,
                    self.explorer.tree(),
                    self.has_encrypted_vault(),
                ));
            }
            if let Some(stage) = self.export.stage() {
                return Some(export_dialog(&stage, self.has_encrypted_vault()));
            }
        }
        match (self.session.prompt(), &self.form, &self.switcher) {
            (Some(prompt), _, _) => Some(self.prompt_dialog(prompt)),
            (None, Some(form), _) => Some(self.form_dialog(form)),
            (None, None, Some(switcher)) => Some(self.switcher_dialog(switcher)),
            (None, None, None) => self
                .vault_search
                .is_shown()
                .then(|| self.vault_search_dialog()),
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        let watch = self
            .vault
            .clone()
            .map(|vault| Subscription::run_with(vault, watch_changes));
        // The timer runs only while there is something to save (D47).
        let autosave = self
            .session
            .is_dirty()
            .then(|| cosmic::iced::time::every(AUTOSAVE_TICK).map(|_| Message::AutosaveTick));
        // Presses are watched only while the switcher shows, to close it on
        // one outside it (D48).
        let presses = self
            .shows_switcher()
            .then(|| event::listen_with(pointer_press));
        // The pointer is followed only while a note in the tree is pressed.
        let pointer = self
            .file_drag
            .as_ref()
            .map(|_| event::listen_with(file_drag_pointer));
        // Only an open encrypted vault counts the time it is left alone
        // (D56).
        let idle = self.has_encrypted_vault().then(|| {
            Subscription::batch([
                cosmic::iced::time::every(IDLE_TICK)
                    .map(|now| Message::EncryptedVault(EncryptedVaultEvent::IdleTick(now))),
                event::listen_with(activity),
            ])
        });
        // A copied recovery key counts down to leaving the clipboard (D70).
        let clipboard = self.copied_secret.is_held().then(|| {
            cosmic::iced::time::every(CLIPBOARD_TICK)
                .map(|now| Message::EncryptedVault(EncryptedVaultEvent::ClipboardTick(now)))
        });
        // The search bar's fields take every key they are given, so while
        // the bar shows, its shortcuts are read from the keys widgets
        // took.
        let taken_keys = self
            .search
            .is_shown()
            .then(|| event::listen_with(taken_key));
        Subscription::batch(
            [
                keyboard::listen().map(Message::Key),
                event::listen_with(mouse_navigation),
                window::close_requests().map(|_| Message::CloseRequested),
            ]
            .into_iter()
            .chain(watch)
            .chain(autosave)
            .chain(presses)
            .chain(pointer)
            .chain(idle)
            .chain(clipboard)
            .chain(taken_keys),
        )
    }

    fn view(&self) -> Element<'_, Message> {
        let editor = live_preview(self.session.document())
            .id(EDITOR.clone())
            .embeds(|embed| {
                let from = self.session.note();
                self.embeds
                    .view(embed, from, &self.index)
                    .unwrap_or_else(|| self.images.view(embed, from, &self.index))
            })
            .on_action(Message::Edit)
            .on_follow(Message::Follow)
            .suggestions(
                self.links.items(self.session.document()),
                Message::Suggestion,
            )
            .shortcuts(&self.shortcuts)
            .reveal(self.reveal)
            .marks(self.search.marks())
            .text_size(f32::from(self.config.editor.text_size().0))
            // While a shortcut is recorded the keys are the settings screen's.
            .covered(self.dialog().is_some() || self.records_a_shortcut());
        // A dragged note can only be linked from an open note (D38).
        let is_linking = self.session.note().is_some()
            && self
                .file_drag
                .as_ref()
                .is_some_and(|drag| drag.dragged().is_some());
        let editor = if is_linking {
            editor.on_link_drop(|at| Message::TreeDrag(TreeDrag::Dropped(at)))
        } else {
            editor
        };
        let mut view = cosmic::iced::widget::column![];
        if let Some(error) = self.session.error() {
            view = view.push(widget::warning(error).on_close(Message::Dismiss(Notice::Error)));
        }
        if let Some(report) = self.session.link_report()
            && !report.missed.is_empty()
        {
            let (names, more) = report.missed_names(MISSED_NAMES_SHOWN);
            let notes = if more == 0 {
                names
            } else {
                fl!("names-and-more", names = names, count = more)
            };
            let count = report.missed.len();
            view = view.push(
                widget::warning(fl!("links-missed", count = count, notes = notes))
                    .on_close(Message::Dismiss(Notice::LinkReport)),
            );
        }
        if !self.session.tabs().is_empty() {
            view = view.push(self.tab_strip());
        }
        if self.search.is_shown() {
            view = view.push(self.search_bar());
        }
        // A right click in the note opens the editor's menu (D71).
        let entries = editor_menu::entries(self.session.document())
            .into_iter()
            .map(|entry| entry.map(Command::Editor))
            .collect();
        let editor_menu = menu::items(&self.key_binds, menu_items(entries));
        let editor = self.pane(editor.into(), Some(editor_menu));
        let Some(beside) = self.split.beside() else {
            return view.push(editor).into();
        };
        // The split view (D96): each note keeps its side.
        let other = self.pane_beside(beside);
        let (left, right) = if beside.is_left {
            (other, editor)
        } else {
            (editor, other)
        };
        let half = |pane| widget::container(pane).width(Length::FillPortion(1));
        view.push(cosmic::iced::widget::row![
            half(left),
            widget::divider::vertical::default(),
            half(right)
        ])
        .into()
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let handled = self.apply(message);
        // Any message may change the note's headings or bring the outline
        // into view, and the view only borrows, so the outline is read
        // here; it costs nothing while the text stays as it is (D59).
        if self.shows_context_panel() && self.sections.is_open(ContextSection::Outline) {
            self.outline.refresh(self.session.document());
        }
        // Any message may change the note's text or show another note, so
        // the places the search shades are read here; it costs a
        // comparison while both stay as they are.
        if self.search.is_shown() {
            self.search.refresh(self.session.document());
        }
        // Any message may bring the note a found line or a followed link
        // leads into (D79, D80), or change which note the search's dialog
        // previews.
        self.arrive_at_spot();
        // Any message may open another note or close a tab, which the
        // split view follows (D96).
        self.split.follow(self.session.note(), self.session.tabs());
        let preview = self.read_preview();
        // Any message may add, resolve or drop an embed (an edit, another
        // note, a new index), so the open note's images are checked after
        // each one (D55).
        Task::batch([handled, preview, self.read_images(), self.read_embeds()])
    }
}

impl Pothi {
    /// Applies one message to Pothi's state, returning the work it starts.
    fn apply(&mut self, message: Message) -> Task<Message> {
        let effect = match message {
            Message::Edit(action) => {
                self.edit(action);
                None
            }
            Message::Suggestion(event) => {
                self.suggestion(event);
                None
            }
            Message::Save => self.session.save(),
            Message::AutosaveTick => self.session.autosave(),
            Message::Go(direction) => self.session.go(direction),
            Message::Key(event) => return self.key_pressed(&event),
            Message::FolderChosen(None)
            | Message::DesktopAnswered(Ok(()))
            | Message::PlaceKept(Ok(())) => None,
            Message::PlaceKept(Err(error)) => {
                log_place_not_kept(&error);
                None
            }
            Message::OpenSwitcher => return self.open_switcher(),
            Message::Switcher(event) => return self.follow_switcher(event),
            Message::Search(event) => return self.search_event(event),
            Message::VaultSearch(event) => return self.vault_search_event(event),
            Message::NewNote => return self.open_form_for_new(FileForm::new_note),
            Message::NewFolder => return self.open_form_for_new(FileForm::new_folder),
            Message::Entry(action) => return self.picked_from_menu(action),
            Message::EntryClicked(entry) => return self.entry_clicked(entry),
            Message::EntryMenu(entry) => {
                self.menu_entry = Some(entry);
                None
            }
            Message::Window(event) => return self.window_event(event),
            Message::Surface(action) => {
                return cosmic::task::message(cosmic::Action::Surface(action));
            }
            Message::TreeDrag(step) => self.follow_tree_drag(step),
            Message::FormName(name) => {
                if let Some(form) = &mut self.form {
                    form.set_name(name);
                }
                None
            }
            Message::FormFolder(index) => {
                if let Some(form) = &mut self.form {
                    form.choose_folder(self.explorer.tree(), index);
                }
                None
            }
            Message::FormSubmit => self.submit_form(),
            Message::FormCancel => {
                self.form = None;
                None
            }
            Message::Scanned(ticket, listing) => return self.scanned(ticket, listing),
            Message::Answer(answer) => self.session.answer(answer),
            Message::ChooseFolder => {
                return choose_folder(fl!("choose-folder"), Message::FolderChosen);
            }
            Message::FolderChosen(Some(folder)) => self.session.request(Intent::OpenVault(folder)),
            Message::Done(outcome) => return self.work_done(outcome),
            Message::Indexed(ticket, index) => return self.indexed(ticket, index),
            Message::Follow(position) => return self.follow(position),
            Message::OpenNote(note) => self.session.request(Intent::Open(note)),
            Message::Tab(event) => return self.tab_event(event),
            Message::Template(event) => return self.template_event(event),
            Message::ShowContext(show) => return self.show_context_panel(show),
            Message::Context(event) => return self.context_event(event),
            Message::Settings(event) => return self.settings_event(event),
            Message::Plugin(event) => return self.plugin_event(event),
            Message::History(event) => return self.history_event(event),
            Message::FilesChanged => return self.files_changed(),
            Message::DesktopAnswered(Err(error)) | Message::WatchFailed(error) => {
                self.session.fail(error);
                None
            }
            Message::VaultOpened(ticket, opening) => return self.vault_opened(ticket, opening),
            Message::EncryptedVault(event) => return self.encrypted_vault_event(event),
            Message::Import(event) => return self.import_event(event),
            Message::Export(event) => return self.export_event(event),
            Message::CloseRequested => self.session.request(Intent::Exit),
            Message::Dismiss(notice) => {
                self.dismiss(notice);
                None
            }
            Message::OpenLink(opens) => return self.answer_link_question(opens),
            Message::ImageRead(path, ticket, read) => {
                self.images.read(path, ticket, read);
                None
            }
            Message::EmbedRead(path, ticket, text) => return self.embed_read(&path, ticket, text),
        };
        self.finish(effect)
    }

    /// Shows or hides the Context panel, in the settings screen's place
    /// when that shows, and lists the open note's versions for it.
    fn show_context_panel(&mut self, show: bool) -> Task<Message> {
        self.settings = None;
        self.core.set_show_context(show);
        self.list_versions()
    }

    /// Opens the dialog `form` makes for a new entry in the folder the user
    /// is working in.
    fn open_form_for_new(&mut self, form: fn(Option<VaultPath>) -> FileForm) -> Task<Message> {
        let folder = self.explorer.working_folder(self.session.note());
        self.open_form(form(folder))
    }

    /// Takes the index built from the scan `ticket` names; one built from
    /// an older listing, or for a vault since closed, is dropped.
    fn indexed(&mut self, ticket: FlightTicket, index: Option<Arc<Index>>) -> Task<Message> {
        let Some(landing) = self.indexing.landed(ticket) else {
            return Task::none();
        };
        // An index read while the vault changed again is taken in all the
        // same: the read that follows shares everything it got right.
        let mut search = Task::none();
        if let Some(index) = index {
            self.index = index;
            // The tags a search goes by are the index's (D84).
            if self.vault_search.filters_by_tag() {
                search = self.search_vault_again();
            }
            // What a plugin lists is the index's too.
            search = Task::batch([search, self.refresh_plugins()]);
        }
        Task::batch([search, self.index_in_background(landing.next)])
    }

    /// Carries out one step of making, unlocking or locking an encrypted
    /// vault (D56). Locking is asked of the session, which saves the open
    /// note first; with a plain vault or none open there is nothing to lock.
    fn encrypted_vault_event(&mut self, event: EncryptedVaultEvent) -> Task<Message> {
        let locks = match event {
            EncryptedVaultEvent::New => {
                return choose_folder(fl!("choose-new-vault-folder"), |folder| {
                    Message::EncryptedVault(EncryptedVaultEvent::FolderChosen(folder))
                });
            }
            EncryptedVaultEvent::FolderChosen(Some(folder)) => {
                // A folder in use is refused here, before a password is
                // typed for it.
                if let Err(error) = Vault::ensure_free_for_encrypted(&folder) {
                    self.session.fail(shown_failure(&error));
                    return Task::none();
                }
                self.encrypting = None;
                return self
                    .ask_password(PasswordForm::new(folder, password_form::Purpose::Create));
            }
            EncryptedVaultEvent::EncryptFolder => {
                return choose_folder(fl!("choose-folder-to-encrypt"), |folder| {
                    Message::EncryptedVault(EncryptedVaultEvent::FolderToEncrypt(folder))
                });
            }
            EncryptedVaultEvent::FolderToEncrypt(Some(folder)) => {
                return self.encrypt_folder(&folder);
            }
            EncryptedVaultEvent::Password(event) => return self.password_event(event),
            EncryptedVaultEvent::FolderChosen(None)
            | EncryptedVaultEvent::FolderToEncrypt(None) => false,
            EncryptedVaultEvent::RecoveryKeyKept => {
                self.recovery_key = None;
                self.recovery_key_is_copied = false;
                false
            }
            EncryptedVaultEvent::CopyRecoveryKey => {
                let Some(key) = self.recovery_key.clone() else {
                    return Task::none();
                };
                // The toolkit takes a plain string, which Pothi can't wipe.
                let text = key.as_str().to_owned();
                self.copied_secret.copied(key, Instant::now());
                self.recovery_key_is_copied = true;
                return clipboard::write(text);
            }
            EncryptedVaultEvent::ClipboardTick(now) => {
                if self.copied_secret.is_due(now) {
                    return clipboard::read().map(|text| {
                        cosmic::Action::App(Message::EncryptedVault(
                            EncryptedVaultEvent::ClipboardRead(text.map(SecretText::from)),
                        ))
                    });
                }
                false
            }
            EncryptedVaultEvent::ClipboardRead(text) => {
                if self.copied_secret.checked(text.as_ref()) {
                    return clipboard::write(String::new());
                }
                false
            }
            EncryptedVaultEvent::Activity(now) => {
                self.idle_lock.active(now);
                false
            }
            EncryptedVaultEvent::Lock => true,
            EncryptedVaultEvent::IdleTick(now) => self.idle_lock.is_due(now),
        };
        let effect = (locks && self.has_encrypted_vault())
            .then(|| self.session.request(Intent::Lock))
            .flatten();
        self.finish(effect)
    }

    /// Settles where the folder `folder` is encrypted to and asks for the
    /// new vault's password (D74); a folder that can't be encrypted is
    /// reported and nothing is asked. The copying starts once the vault
    /// opens ([`Self::vault_opened`]).
    fn encrypt_folder(&mut self, folder: &Path) -> Task<Message> {
        match FolderEncryption::of(folder) {
            Ok(plan) => {
                let form = PasswordForm::new(plan.vault.clone(), password_form::Purpose::Create);
                self.encrypting = Some(plan);
                self.ask_password(form)
            }
            Err(refusal) => {
                self.session.fail(match refusal {
                    Refusal::Unreadable(error) => shown_failure(&error),
                    Refusal::AlreadyEncrypted(folder) => fl!(
                        "encrypt-already-encrypted",
                        folder = folder.display().to_string()
                    ),
                    Refusal::NoPlaceBeside(folder) => {
                        fl!("encrypt-no-place", folder = folder.display().to_string())
                    }
                });
                Task::none()
            }
        }
    }

    /// Lists the vault again and lets the session check the open note,
    /// after another program changed the vault's files.
    fn files_changed(&mut self) -> Task<Message> {
        let scan = self.rescan();
        self.embeds.files_changed();
        let effect = self.session.files_changed();
        Task::batch([scan, self.finish(effect), self.search_vault_again()])
    }

    /// Starts reading the open note's images that are not read yet (D55),
    /// a few at a time, each off the UI thread.
    fn read_images(&mut self) -> Task<Message> {
        let Some(vault) = &self.vault else {
            return Task::none();
        };
        let started =
            self.images
                .start_reading(self.session.document(), self.session.note(), &self.index);
        Task::batch(started.into_iter().map(|(path, ticket)| {
            let vault = vault.clone();
            in_background(move || {
                let read = note_images::read_image(&vault, &path);
                Message::ImageRead(path, ticket, read)
            })
        }))
    }

    /// Takes in a read of a note the open note embeds (D95); what its
    /// embeds show follows when the embeds are next brought in line.
    fn embed_read(
        &mut self,
        path: &VaultPath,
        ticket: EmbedTicket,
        text: Option<String>,
    ) -> Task<Message> {
        self.embeds.read(path, ticket, text);
        Task::none()
    }

    /// Starts reading the notes the open note embeds that are not read
    /// yet, or changed since (D95), a few at a time, each off the UI
    /// thread; what each holds arrives as [`Message::EmbedRead`].
    fn read_embeds(&mut self) -> Task<Message> {
        let Some(vault) = &self.vault else {
            return Task::none();
        };
        let started =
            self.embeds
                .start_reading(self.session.document(), self.session.note(), &self.index);
        Task::batch(started.into_iter().map(|(path, ticket)| {
            let vault = vault.clone();
            in_background(move || {
                let text = vault.read(&path).ok().map(|read| read.text);
                Message::EmbedRead(path, ticket, text)
            })
        }))
    }

    /// Opens what the command line named: a folder as the vault, or a note
    /// with its folder as the vault.
    fn start_at(&mut self, path: &Path) -> Task<Message> {
        // A path that names nothing is reported rather than opening its
        // parent: a typo such as `pothi ~/nwe.md` would otherwise scan the
        // whole home folder as a vault.
        match std::fs::metadata(path) {
            Ok(found) if found.is_dir() => return self.open_vault_at(path.to_path_buf(), None),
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
        self.open_vault_at(folder.to_path_buf(), Some(path))
    }

    /// Reopens the vault and note Pothi had open when it last ran (D49). A
    /// vault that is gone is reported and the welcome note stays; it is
    /// still remembered, so a vault on a disk that is not plugged in opens
    /// again once it is. A note that is gone is passed over quietly, and
    /// the vault opens with no note.
    fn resume(&mut self, place: LastPlace) -> Task<Message> {
        let folder = place.vault.display().to_string();
        let problem = match std::fs::metadata(&place.vault) {
            Ok(found) if found.is_dir() => None,
            Ok(_) => Some(VaultError::NotAFolder(folder.clone()).to_string()),
            Err(error) => Some(error.to_string()),
        };
        if let Some(reason) = problem {
            self.session
                .fail(fl!("reopen-failed", folder = folder, reason = reason));
            return Task::none();
        }
        let note = place
            .note
            .map(|note| place.vault.join(note.as_str()))
            .filter(|path| path.is_file());
        self.tabs_to_restore = Some((place.vault.clone(), place.tabs));
        self.open_vault_at(place.vault, note)
    }

    /// Opens `folder` as the vault in the background, then `note` in it
    /// when one is given (a path inside `folder`).
    fn open_vault_at(&mut self, folder: PathBuf, note: Option<PathBuf>) -> Task<Message> {
        match self.session.request(Intent::OpenVault(folder)) {
            Some(Effect::OpenVault { folder, ticket }) => {
                Task::batch([self.open(folder, ticket, note), self.refresh_title()])
            }
            effect => self.finish(effect),
        }
    }

    /// Whether the vault open is an encrypted one.
    fn has_encrypted_vault(&self) -> bool {
        self.vault.as_ref().is_some_and(Vault::is_encrypted)
    }

    /// Opens `folder` in the background under `ticket`: with what the
    /// password dialog holds for it, when the user just submitted that,
    /// and as any folder otherwise.
    fn open(&mut self, folder: PathBuf, ticket: Ticket, note: Option<PathBuf>) -> Task<Message> {
        let submission = self
            .password_form
            .as_mut()
            .and_then(|form| form.take_waiting(&folder, ticket));
        match submission {
            Some(submission) => open_with_password(folder, ticket, submission, self.stretching),
            None => open_in_background(folder, ticket, note),
        }
    }

    /// Shows the dialog that asks for a vault's password, its first field
    /// focused.
    fn ask_password(&mut self, form: PasswordForm) -> Task<Message> {
        // From the first secret typed, no other program reads Pothi's
        // memory (D56).
        private_memory::close();
        let first = form.fields()[0];
        self.password_form = Some(form);
        text_input::focus(password_field(first))
    }

    /// Applies what the user did in the password dialog. Events for a
    /// dialog already closed change nothing.
    fn password_event(&mut self, event: PasswordEvent) -> Task<Message> {
        let Some(form) = &mut self.password_form else {
            return Task::none();
        };
        match event {
            PasswordEvent::Typed(field, text) => form.type_in(field, text),
            PasswordEvent::ToggleShown => form.toggle_shown(),
            PasswordEvent::ToggleRecovery => {
                form.toggle_recovery();
                return text_input::focus(password_field(form.fields()[0]));
            }
            PasswordEvent::Submit => {
                if form.submit() {
                    // The session clears the way first: the open note is
                    // saved before another vault takes its place.
                    let folder = form.folder().to_path_buf();
                    let effect = self.session.request(Intent::OpenVault(folder));
                    return self.finish(effect);
                }
            }
            PasswordEvent::Cancel => {
                if let Some(ticket) = form.working() {
                    self.session.abandon_opening(ticket);
                }
                self.password_form = None;
                self.encrypting = None;
                return self.finish(None);
            }
        }
        Task::none()
    }

    /// Carries out one step of an import (D66): asking what to bring in,
    /// copying it in the background, the questions about files whose
    /// names are taken, and the report. A run that copies counts as the
    /// vault being used, so an encrypted vault never locks under it.
    fn import_event(&mut self, event: ImportEvent) -> Task<Message> {
        match event {
            ImportEvent::ChooseFiles => {
                let into = self.explorer.working_folder(self.session.note());
                return self.ask_what_to_import(Wanted::Files, into);
            }
            ImportEvent::ChooseFolder => {
                let into = self.explorer.working_folder(self.session.note());
                return self.ask_what_to_import(Wanted::Folder, into);
            }
            ImportEvent::Chosen(into, sources) => {
                if self.vault.is_some() {
                    self.import.propose(sources, into);
                }
            }
            ImportEvent::Folder(index) => self.import.choose_folder(self.explorer.tree(), index),
            ImportEvent::Confirm => {
                let Some(vault) = self.vault.clone() else {
                    return Task::none();
                };
                if let Some((run, sources, into)) = self.import.confirm(self.explorer.tree()) {
                    return import_in_background(Import::of(vault, sources, into.as_ref()), run);
                }
            }
            ImportEvent::Progress(ticket, so_far) => {
                if self.import.progress(ticket, so_far) {
                    self.idle_lock.active(Instant::now());
                }
            }
            ImportEvent::Finished(ticket, report) => {
                if self.import.finish(ticket, report) {
                    self.idle_lock.active(Instant::now());
                    let check = self.import.checking().zip(self.vault.clone());
                    let check = check.map_or_else(Task::none, |((run, folder), vault)| {
                        check_in_background(CopyCheck::of(vault, &folder), run)
                    });
                    return Task::batch([self.rescan(), check]);
                }
            }
            ImportEvent::CheckProgress(ticket, so_far) => {
                if self.import.check_progress(ticket, so_far) {
                    self.idle_lock.active(Instant::now());
                }
            }
            ImportEvent::Checked(ticket, found) => {
                if self.import.checked(ticket, found) {
                    self.idle_lock.active(Instant::now());
                }
            }
            ImportEvent::TrashOriginal => {
                if let Some(folder) = self.import.trash_original() {
                    return in_background(move || {
                        let outcome = folder.move_to_trash().map_err(|error| error.to_string());
                        Message::Import(ImportEvent::OriginalTrashed(outcome))
                    });
                }
            }
            ImportEvent::OriginalTrashed(outcome) => self.import.original_trashed(outcome),
            ImportEvent::Stop => self.import.stop(),
            ImportEvent::ForAll(for_all) => self.import.set_for_all(for_all),
            ImportEvent::Choice(choice) => {
                let kept = self.import.choose(choice).zip(self.vault.clone());
                if let Some(((run, kept), vault)) = kept {
                    return import_in_background(Import::beside(vault, kept), run);
                }
            }
            ImportEvent::Close => self.import.close(),
        }
        Task::none()
    }

    /// Carries out one step of an export (D75): asking where it goes,
    /// settling its place in the background, the question whether to
    /// write it, the writing, and the report. A run that writes counts as
    /// the vault being used, so an encrypted vault never locks under it.
    fn export_event(&mut self, event: ExportEvent) -> Task<Message> {
        match event {
            ExportEvent::ChooseForVault => return self.ask_where_to_export(None),
            ExportEvent::Into(what, Some(into)) => {
                if let Some(vault) = self.vault.clone() {
                    return in_background(move || {
                        let planned = Export::of(vault, what.as_ref(), &into);
                        Message::Export(ExportEvent::Planned(planned.map_err(
                            |error| match error {
                                VaultError::IntoItself(_) => fl!("export-inside-vault"),
                                error => fl!("export-failed", reason = error.to_string()),
                            },
                        )))
                    });
                }
            }
            ExportEvent::Into(_, None) => {}
            ExportEvent::Planned(Ok(export)) => {
                if self.vault.is_some() {
                    self.export.propose(export);
                }
            }
            ExportEvent::Planned(Err(reason)) => self.session.fail(reason),
            ExportEvent::Confirm => {
                if let Some((run, export)) = self.export.confirm() {
                    return export_in_background(export, run);
                }
            }
            ExportEvent::Progress(ticket, so_far) => {
                if self.export.progress(ticket, so_far) {
                    self.idle_lock.active(Instant::now());
                }
            }
            ExportEvent::Finished(ticket, report) => {
                if self.export.finish(ticket, report) {
                    self.idle_lock.active(Instant::now());
                }
            }
            ExportEvent::Stop => self.export.stop(),
            ExportEvent::Close => self.export.close(),
        }
        Task::none()
    }

    /// Asks the user for the folder to write the entry at `what` into as
    /// plain files, or the whole vault for `None`; the answer arrives as
    /// [`ExportEvent::Into`]. Nothing is asked without a vault, or while
    /// another export is under way.
    fn ask_where_to_export(&self, what: Option<VaultPath>) -> Task<Message> {
        if self.vault.is_none() || self.export.is_active() {
            return Task::none();
        }
        choose(
            fl!("choose-export-folder"),
            Wanted::Folder,
            move |folders| Message::Export(ExportEvent::Into(what, folders.into_iter().next())),
        )
    }

    /// Asks the user which files, or which folder, to bring into the vault
    /// folder `into` (the vault's top level for `None`); the answer arrives
    /// as [`ImportEvent::Chosen`]. Nothing is asked without a vault, or
    /// while another import is under way.
    fn ask_what_to_import(&self, wanted: Wanted, into: Option<VaultPath>) -> Task<Message> {
        if self.vault.is_none() || self.import.is_active() {
            return Task::none();
        }
        let title = match wanted {
            Wanted::Files => fl!("choose-import-files"),
            Wanted::Folder => fl!("choose-import-folder"),
        };
        choose(title, wanted, move |sources| {
            Message::Import(ImportEvent::Chosen(into, sources))
        })
    }

    /// Forgets the open vault and everything read from it: its key, its
    /// listing and index, and what the panels and dialogs hold about its
    /// notes. The session starts over on its own.
    fn forget_vault(&mut self) {
        self.vault = None;
        self.explorer.reset(Tree::default());
        self.index = Arc::default();
        self.indexing.abandon();
        self.form = None;
        self.menu_entry = None;
        self.file_drag = None;
        self.switcher = None;
        // What the search found is note text: none of it outlives the
        // vault being open (D79).
        self.vault_search.hide();
        self.vault_search.forget();
        self.vault_replace.forget();
        // A tag's name is note text too.
        self.tags.forget();
        // A plugin's memory and its panel hold note text as well.
        self.plugins.forget();
        self.split.close();
        self.awaited_spot = None;
        // The address asked about is note text too.
        self.link_question = None;
        self.links = LinkSuggestions::default();
        self.history.forget();
        self.images.forget();
        self.embeds.forget();
        self.outline = NoteOutline::default();
        self.reveal = None;
        self.import.abandon();
        self.export.abandon();
    }

    /// Locks the encrypted vault (D56), once the session has saved the open
    /// note and started over: the vault and all read from it are
    /// forgotten, and the dialog asks for the password again.
    fn lock(&mut self) -> Task<Message> {
        let Some(folder) = self
            .vault
            .as_ref()
            .map(|vault| vault.folder().to_path_buf())
        else {
            return Task::none();
        };
        self.forget_vault();
        self.ask_password(PasswordForm::new(folder, password_form::Purpose::Unlock))
    }

    /// Remembers the vault and note open in the state file (D49) when they
    /// changed, writing in the background. Nothing is remembered while no
    /// vault is open, so a vault that is missing for now is tried again at
    /// the next start.
    fn keep_place(&mut self) -> Task<Message> {
        let (Some(file), Some(vault)) = (&self.state_file, &self.vault) else {
            return Task::none();
        };
        let place = LastPlace::of(vault, self.session.note(), self.session.tabs());
        if self.place_kept.as_ref() == Some(&place) {
            return Task::none();
        }
        self.place_kept = Some(place.clone());
        let file = file.clone();
        in_background(move || {
            Message::PlaceKept(state_file::save(&file, &place).map_err(|error| error.to_string()))
        })
    }

    /// Carries out the session's effect, if any, and keeps the title current.
    fn finish(&mut self, effect: Option<Effect>) -> Task<Message> {
        let work = match effect {
            Some(Effect::Work(work)) => match self.vault.clone() {
                Some(vault) => in_background(move || Message::Done(work.run(&vault))),
                None => Task::none(),
            },
            Some(Effect::OpenVault { folder, ticket }) => self.open(folder, ticket, None),
            Some(Effect::Lock) => self.lock(),
            Some(Effect::Exit) => cosmic::iced::exit(),
            None => Task::none(),
        };
        Task::batch([work, self.refresh_title(), self.keep_place()])
    }

    /// Switches to a vault opened in the background, if the session still
    /// wants it, and opens the note the command line named in it. An
    /// encrypted vault asks for its password first, and again after a
    /// wrong one. A failure is reported and the current vault stays.
    fn vault_opened(&mut self, ticket: Ticket, opening: Opening) -> Task<Message> {
        let opened = match opening {
            Opening::Opened(opened) => opened,
            Opening::Locked(folder) => {
                if !self.session.abandon_opening(ticket) {
                    return Task::none();
                }
                let form = PasswordForm::new(folder, password_form::Purpose::Unlock);
                return Task::batch([self.ask_password(form), self.finish(None)]);
            }
            Opening::Refused => {
                if self.session.abandon_opening(ticket)
                    && let Some(form) = &mut self.password_form
                {
                    form.refused(ticket);
                }
                return self.finish(None);
            }
            Opening::Failed(error) => {
                let waited = |form: &PasswordForm| form.working() == Some(ticket);
                if self.password_form.as_ref().is_some_and(waited) {
                    self.password_form = None;
                    self.encrypting = None;
                }
                self.session.vault_opened(ticket, Err(error));
                return self.finish(None);
            }
        };
        if !self.session.vault_opened(ticket, Ok(())) {
            return self.finish(None);
        }
        let OpenedVault {
            vault,
            tree,
            note,
            recovery_key,
        } = opened;
        self.forget_vault();
        self.password_form = None;
        self.session.keep_names_secret(vault.is_encrypted());
        self.idle_lock.active(Instant::now());
        // A vault made for a folder takes that folder's contents (D74).
        let copying = self
            .encrypting
            .take()
            .filter(|plan| plan.vault == vault.folder() && vault.is_encrypted())
            .and_then(|plan| {
                let import = Import::contents(vault.clone(), &plan.source);
                let run = self.import.copy_whole(plan.source)?;
                Some(import_in_background(import, run))
            })
            .unwrap_or_else(Task::none);
        // The tabs remembered for this vault come back with it (D91),
        // less the notes that are gone.
        if let Some((_, tabs)) = self
            .tabs_to_restore
            .take()
            .filter(|(folder, _)| folder == vault.folder())
        {
            let listed: Vec<VaultPath> = tabs
                .into_iter()
                .filter(|tab| tree.kind_of(tab) == Some(EntryKind::Note))
                .collect();
            self.session.restore_tabs(&listed);
        }
        self.vault = Some(vault);
        self.explorer.reset(tree);
        self.recovery_key = recovery_key;
        let effect = note.and_then(|note| self.session.request(Intent::Open(note)));
        let plugins = self.start_plugins();
        Task::batch([self.rescan(), self.finish(effect), copying, plugins])
    }

    /// The question about the open note's text, with its answers.
    fn prompt_dialog(&self, prompt: Prompt) -> Element<'_, Message> {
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
            return dialog.into();
        }
        let (title, body, keep, discard) = match prompt {
            Prompt::SaveFailed | Prompt::UnsavedScratch => (
                fl!("save-failed-title", note = note),
                fl!(
                    "save-failed-body",
                    reason = self.session.error().unwrap_or_default()
                ),
                button::suggested(fl!("try-again")),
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
        dialog.into()
    }

    /// The file dialog: a name and a folder for a new or renamed entry, or
    /// the question before moving one to the trash.
    fn form_dialog<'a>(&'a self, form: &'a FileForm) -> Element<'a, Message> {
        let tree = self.explorer.tree();
        let submit = form.change(tree).map(|_| Message::FormSubmit);
        let (title, primary) = match form.purpose() {
            Purpose::NewNote => (fl!("new-note"), button::suggested(fl!("create"))),
            Purpose::NewFolder => (fl!("new-folder"), button::suggested(fl!("create"))),
            Purpose::Rename(entry) => (
                fl!("rename-title", name = entry.path.stem()),
                button::suggested(fl!("rename")),
            ),
            Purpose::Trash(entry) => (
                fl!("trash-title", name = entry.path.stem()),
                button::destructive(fl!("move-to-trash")),
            ),
        };
        let dialog = widget::dialog()
            .title(title)
            .primary_action(primary.on_press_maybe(submit))
            .secondary_action(button::standard(fl!("cancel")).on_press(Message::FormCancel));
        match form.purpose() {
            Purpose::Trash(entry) if entry.kind == EntryKind::Folder => {
                dialog.body(fl!("trash-folder-body"))
            }
            Purpose::Trash(_) => dialog.body(fl!("trash-note-body")),
            _ => dialog.control(form_fields(form, tree)),
        }
        .into()
    }

    /// Opens the file dialog for `action`, picked from the menu of the entry
    /// right-clicked last.
    fn picked_from_menu(&mut self, action: EntryAction) -> Task<Message> {
        let Some(entry) = self.menu_entry.clone() else {
            return Task::none();
        };
        let form = match action {
            EntryAction::NewNote => FileForm::new_note(file_form::folder_for_new(&entry)),
            EntryAction::NewFolder => FileForm::new_folder(file_form::folder_for_new(&entry)),
            EntryAction::ImportFiles => {
                return self.ask_what_to_import(Wanted::Files, file_form::folder_for_new(&entry));
            }
            EntryAction::ImportFolder => {
                return self.ask_what_to_import(Wanted::Folder, file_form::folder_for_new(&entry));
            }
            EntryAction::Export => return self.ask_where_to_export(Some(entry.path)),
            EntryAction::Rename => FileForm::rename(entry),
            EntryAction::Trash => FileForm::trash(entry),
            EntryAction::ShowInFolder => {
                let on_disk = self
                    .vault
                    .as_ref()
                    .and_then(|vault| vault.disk_path(&entry.path));
                return on_disk.map_or_else(Task::none, show_in_folder);
            }
            EntryAction::CopyFullPath => {
                let on_disk = self
                    .vault
                    .as_ref()
                    .and_then(|vault| vault.disk_path(&entry.path));
                return on_disk.map_or_else(Task::none, |full| {
                    clipboard::write(full.to_string_lossy().into_owned())
                });
            }
            EntryAction::CopyRelativePath => {
                return clipboard::write(entry.path.as_str().to_owned());
            }
        };
        self.open_form(form)
    }

    /// Hands finished background work to the session and carries out what
    /// follows. Files may have changed even when a change failed part way (a
    /// trash across disks copies, then deletes), so the vault is listed
    /// again after every change.
    fn work_done(&mut self, outcome: Outcome) -> Task<Message> {
        let changed_files = matches!(outcome, Outcome::Changed { .. });
        let effect = self.session.finish(outcome);
        if let Some(change) = self.session.take_made_change() {
            self.explorer.follow(&change);
            self.split.follow_change(&change);
        }
        let scan = if changed_files {
            self.rescan()
        } else {
            Task::none()
        };
        Task::batch([scan, self.list_versions(), self.finish(effect)])
    }

    /// Carries out what the user did with the tabs (D91). Closing the only
    /// tab leaves no note open at once, with no work to wait for, so the
    /// versions listed follow here.
    fn tab_event(&mut self, event: TabEvent) -> Task<Message> {
        let effect = match event {
            TabEvent::Close(note) => self.session.close_tab(&note),
            TabEvent::CloseShown => {
                let shown = self.session.note().cloned();
                shown.and_then(|note| self.session.close_tab(&note))
            }
            TabEvent::Step(forward) => self.session.step_tab(forward),
            TabEvent::ToggleSplit => {
                self.toggle_split();
                None
            }
            TabEvent::FocusOther => {
                let Some(beside) = self.split.beside().map(|beside| beside.note.clone()) else {
                    return Task::none();
                };
                // The note beside becomes the open one, and typing goes
                // on in it.
                let effect = self.session.request(Intent::Open(beside));
                return Task::batch([
                    self.finish(effect),
                    cosmic::iced::widget::operation::focus(EDITOR.clone()),
                ]);
            }
        };
        Task::batch([self.list_versions(), self.finish(effect)])
    }

    /// Splits the window, showing beside the open note the tab shown
    /// last before it, or the first other tab when none was shown yet,
    /// or ends the split (D96). With no other tab there is nothing to
    /// show beside.
    fn toggle_split(&mut self) {
        if self.split.beside().is_some() {
            self.split.close();
            return;
        }
        let Some(open) = self.session.note() else {
            return;
        };
        let tabs = self.session.tabs();
        // After a start no other tab was shown yet: any other tab then.
        let beside = self
            .session
            .recent_notes()
            .iter()
            .chain(tabs)
            .find(|note| *note != open && tabs.contains(note));
        if let Some(note) = beside.cloned() {
            self.split.show(note);
        }
    }

    /// Carries out what happens with daily notes and templates (D94).
    fn template_event(&mut self, event: TemplateEvent) -> Task<Message> {
        match event {
            TemplateEvent::OpenToday => self.open_daily_note(),
            TemplateEvent::Choose => {
                if self.vault.is_none() || self.dialog().is_some() {
                    return Task::none();
                }
                self.switcher = Some(QuickSwitcher::for_templates());
                text_input::focus(switcher_field())
            }
            TemplateEvent::Read(None) => {
                self.session.fail(fl!("template-unreadable"));
                Task::none()
            }
            TemplateEvent::Read(Some(text)) => {
                let title = self
                    .session
                    .note()
                    .map_or_else(String::new, |note| note.stem().to_owned());
                if let Some(values) = TemplateValues::at((self.clock)(), &self.time_zone, &title) {
                    self.edit(Action::Insert(values.fill(&text)));
                }
                Task::batch([
                    self.finish(None),
                    cosmic::iced::widget::operation::focus(EDITOR.clone()),
                ])
            }
        }
    }

    /// Opens today's note (D94): the note named by the day in the daily
    /// folder, which is created when the day has none yet, starting with
    /// the daily template's text. Without a vault there is nowhere to
    /// keep one.
    fn open_daily_note(&mut self) -> Task<Message> {
        if self.vault.is_none() {
            return Task::none();
        }
        let daily = &self.config.daily_notes;
        let today = TemplateValues::at((self.clock)(), &self.time_zone, "")
            .and_then(|values| Some((daily.note_of(&values.date)?, values)));
        let Some((note, values)) = today else {
            return Task::none();
        };
        let effect = if self.explorer.tree().kind_of(&note) == Some(EntryKind::Note) {
            self.session.request(Intent::Open(note))
        } else {
            let values = values.titled(note.stem());
            self.session.change_files(FileChange::CreateFromTemplate {
                template: daily.template().0,
                note,
                values,
            })
        };
        self.finish(effect)
    }

    /// Reads the template `note` off the UI thread, to put its text into
    /// the open note; what it holds arrives as [`TemplateEvent::Read`].
    fn read_template(&self, note: VaultPath) -> Task<Message> {
        let Some(vault) = self.vault.clone() else {
            return Task::none();
        };
        in_background(move || {
            let text = vault.read(&note).ok().map(|read| read.text);
            Message::Template(TemplateEvent::Read(text))
        })
    }

    /// One side of the note's area: `content` under a context menu, or
    /// under none. Both sides of a split are built alike, so each keeps
    /// its widget's state (where it is scrolled to) when the note in it
    /// stops or starts being the open one.
    fn pane<'a>(
        &self,
        content: Element<'a, Message>,
        items: Option<Vec<menu::Tree<Message>>>,
    ) -> Element<'a, Message> {
        let mut pane = widget::context_menu(content, items).on_surface_action(Message::Surface);
        pane.item_width = menu::ItemWidth::Uniform(MENU_WIDTH);
        if let Some(window) = self.core.main_window_id() {
            pane = pane.window_id(window);
        }
        pane.into()
    }

    /// The side of a split that shows the note beside the open one (D96):
    /// its document as its tab keeps it, to read. Anything done in it (a
    /// click, a key) goes to that note, making it the open one, where it
    /// is then edited. A note whose tab was not read yet says so.
    fn pane_beside<'a>(&'a self, beside: &'a Beside) -> Element<'a, Message> {
        let content: Element<'a, Message> = match self.session.kept_document(&beside.note) {
            Some(document) => live_preview(document)
                .on_action(|_| Message::Tab(TabEvent::FocusOther))
                .text_size(f32::from(self.config.editor.text_size().0))
                .covered(self.dialog().is_some() || self.records_a_shortcut())
                .into(),
            None => widget::container(
                button::standard(fl!("split-show", note = beside.note.stem()))
                    .on_press(Message::Tab(TabEvent::FocusOther)),
            )
            .center(Length::Fill)
            .into(),
        };
        self.pane(content, None)
    }

    /// The strip of tabs over the note (D91): one per open note, in the
    /// order they were opened, wrapping onto more rows when they do not
    /// fit. A press on a name shows its note and the cross beside it
    /// closes the tab. The tab showing is shaded as the file tree shades
    /// the open note, with a dot while it has unsaved changes; two notes
    /// of one name show their paths.
    fn tab_strip(&self) -> Element<'_, Message> {
        let open = self.session.note();
        let notes = self.session.tabs();
        let tabs = notes.iter().map(|note| {
            let is_shown = Some(note) == open;
            let shares_its_name = notes
                .iter()
                .any(|other| other != note && other.stem() == note.stem());
            let mut name = if shares_its_name {
                without_md(note.as_str()).to_owned()
            } else {
                note.stem().to_owned()
            };
            if is_shown && self.session.is_dirty() {
                name.push_str(UNSAVED_MARK);
            }
            let label = button::custom(text::body(name))
                .padding([TAB_PADDING, 2 * TAB_PADDING])
                .class(row_class(is_shown))
                .on_press(Message::OpenNote(note.clone()));
            let close = button::icon(icon::from_name("window-close-symbolic"))
                .extra_small()
                .on_press(Message::Tab(TabEvent::Close(note.clone())));
            cosmic::iced::widget::row![label, close]
                .align_y(Alignment::Center)
                .into()
        });
        let strip = cosmic::iced::widget::Row::with_children(tabs)
            .spacing(2 * TAB_PADDING)
            .wrap();
        widget::container(strip)
            .padding([TAB_PADDING, 2 * TAB_PADDING])
            .into()
    }

    /// Lists the open note's versions again while the Context panel shows:
    /// after a save, a load or a change on disk, any of which may add a
    /// version or open another note.
    fn list_versions(&mut self) -> Task<Message> {
        if !self.shows_context_panel() {
            return Task::none();
        }
        let work = self.history.list(self.session.note());
        self.read_history(work)
    }

    /// Takes in what happened to the version history: background work done,
    /// a version opened or closed, or the opened version restored.
    fn history_event(&mut self, event: HistoryEvent) -> Task<Message> {
        match event {
            HistoryEvent::Done(outcome) => {
                self.history.finish(outcome);
                Task::none()
            }
            HistoryEvent::Open(index) => {
                let work = self
                    .history
                    .open(index, self.session.document().file_text());
                self.read_history(work)
            }
            HistoryEvent::Close => {
                self.history.close();
                Task::none()
            }
            HistoryEvent::Restore => {
                let text = self.history.restorable().map(str::to_owned);
                self.history.close();
                let effect = text.and_then(|text| self.session.restore(&text));
                self.finish(effect)
            }
        }
    }

    /// Runs `work` on the version history in the background.
    fn read_history(&self, work: Option<HistoryWork>) -> Task<Message> {
        match (work, self.vault.clone()) {
            (Some(work), Some(vault)) => {
                in_background(move || Message::History(HistoryEvent::Done(work.run(&vault))))
            }
            _ => Task::none(),
        }
    }

    /// The Context panel's content: what Pothi knows around the open note,
    /// in sections: its headings (D59), the notes that link to it, and its
    /// earlier versions (D53). A version opened to compare takes the
    /// panel's place.
    /// What stays in view under the settings screen's list: what went
    /// wrong with the last change, or else where changes are saved.
    fn settings_footer(&self, settings: &SettingsScreen) -> Element<'_, Message> {
        if let Some(notice) = settings.notice() {
            return widget::warning(notice.text())
                .on_close(Message::Settings(SettingsEvent::DismissNotice))
                .into();
        }
        let file = match &self.config_file {
            Some(file) => fl!("settings-file", path = file.display().to_string()),
            None => fl!("settings-no-file"),
        };
        text::caption(file).into()
    }

    /// The settings screen (D73): the note's text size, when an encrypted
    /// vault left alone locks, the plugins (D104), and every command with
    /// its shortcuts. Each change is saved into the config file as it is
    /// made.
    fn settings_view(&self) -> Element<'_, Message> {
        let recording = self.settings.as_ref().and_then(SettingsScreen::recording);
        let size = self.config.editor.text_size().0;
        let text_size = widget::spin_button(
            size.to_string(),
            fl!("settings-text-size"),
            size,
            1,
            *TEXT_SIZES.start(),
            *TEXT_SIZES.end(),
            |size| Message::Settings(SettingsEvent::TextSize(size)),
        );
        let minutes = self.idle_lock.minutes();
        let choices = settings_screen::lock_choices(minutes);
        let selected = choices.iter().position(|each| *each == minutes);
        let labels: Vec<String> = choices
            .into_iter()
            .map(|count| fl!("settings-minutes", count = count))
            .collect();
        let lock = widget::dropdown(labels, selected, |index| {
            Message::Settings(SettingsEvent::LockAfter(index))
        });
        let mut sections: Vec<Element<'_, Message>> = vec![
            widget::settings::section()
                .title(fl!("settings-editor"))
                .add(widget::settings::item(fl!("settings-text-size"), text_size))
                .into(),
            widget::settings::section()
                .title(fl!("settings-encrypted-vaults"))
                .add(widget::settings::item(fl!("settings-lock-after"), lock))
                .into(),
        ];
        sections.push(self.plugin_settings());
        for group in shortcut_groups(&self.keymap, &self.config) {
            let section = group.rows.into_iter().fold(
                widget::settings::section().title(group.title),
                |section, row| section.add(shortcut_row(row, recording)),
            );
            sections.push(section.into());
        }
        widget::settings::view_column(sections).into()
    }

    fn context_panel(&self) -> Element<'_, Message> {
        if let Some(opened) = self.history.opened() {
            return self.version_view(opened);
        }
        let mut sections = cosmic::iced::widget::column![
            self.section(ContextSection::Outline, fl!("outline"), || self
                .outline_section()),
            self.section(ContextSection::Backlinks, fl!("backlinks"), || self
                .backlinks_section()),
        ]
        .spacing(12);
        if self.session.note().is_some() {
            sections =
                sections.push(self.section(ContextSection::Versions, fl!("versions"), || {
                    self.versions_section()
                }));
        }
        sections = sections
            .push(self.section(ContextSection::Tasks, fl!("tasks"), || self.tasks_section()))
            .push(self.section(ContextSection::Tags, fl!("tags"), || self.tags_section()));
        for (name, panel) in self.plugins.panels() {
            sections = sections.push(self.plugin_section(name, panel));
        }
        sections.into()
    }

    /// The tags section: every tag the vault's notes carry, with how many
    /// carry it, each a button that shows its notes under it or puts them
    /// away; a note there is a button that opens it (D87). The index is
    /// read in the background, so a tag typed shows once the note is
    /// saved and read.
    fn tags_section(&self) -> Element<'_, Message> {
        let rows = self.tags.rows(&self.index);
        if rows.is_empty() {
            return text::body(fl!("tags-none")).into();
        }
        let mut list = list::list_column();
        for row in rows {
            let title = cosmic::iced::widget::row![
                text::body(format!("#{}", row.name)).width(Length::Fill),
                text::caption(row.notes.to_string()),
            ]
            .spacing(8)
            .align_y(Alignment::Center);
            list = list.add(list::button(title).on_press(Message::Context(
                ContextEvent::ToggleTag(row.name.to_owned()),
            )));
            let Some(opened) = row.opened else {
                continue;
            };
            for note in opened.shown {
                let mut lines: Vec<Element<'_, Message>> = vec![text::heading(note.stem()).into()];
                if let Some(folder) = note.parent() {
                    lines.push(text::caption(folder.as_str().to_owned()).into());
                }
                let lines = cosmic::iced::widget::Column::with_children(lines).spacing(4);
                list = list.add(
                    list::button(widget::container(lines).padding([0, 0, 0, TAGGED_NOTE_INDENT]))
                        .on_press(Message::OpenNote(note.clone())),
                );
            }
            if opened.more > 0 {
                let count: usize = opened.more;
                list = list.add(text::caption(fl!("tags-more", count = count)));
            }
        }
        list.into()
    }

    /// One section of the Context panel: its title as a button that folds
    /// the section away or opens it again, over its content while open.
    fn section<'a>(
        &'a self,
        section: ContextSection,
        title: String,
        content: impl FnOnce() -> Element<'a, Message>,
    ) -> Element<'a, Message> {
        let toggle = Message::Context(ContextEvent::ToggleSection(section));
        folding_section(self.sections.is_open(section), toggle, title, content)
    }

    /// The outline section: the headings of the note in the editor, set in
    /// by level, each a row that goes to its heading; the heading the caret
    /// is under is shaded as the file tree shades the open note.
    fn outline_section(&self) -> Element<'_, Message> {
        let document = self.session.document();
        let entries = self.outline.entries(document);
        if entries.is_empty() {
            return text::body(fl!("outline-none")).into();
        }
        let space = cosmic::theme::spacing();
        let current = self.outline.section_of_caret(document);
        let mut rows = cosmic::iced::widget::column![].spacing(2);
        for (index, entry) in entries.iter().enumerate() {
            let label = if entry.text.is_empty() {
                fl!("outline-untitled")
            } else {
                entry.text.clone()
            };
            let content = widget::container(cosmic::iced::widget::row![
                cosmic::iced::widget::space().width(INDENT * f32::from(entry.depth)),
                text::body(label),
            ])
            .padding([space.space_xxs, space.space_s])
            .width(Length::Fill);
            rows = rows.push(
                button::custom(content)
                    .padding(0)
                    .width(Length::Fill)
                    .class(row_class(Some(index) == current))
                    .on_press(Message::Context(ContextEvent::GoToLine(entry.line))),
            );
        }
        rows.into()
    }

    /// Carries out what the user did in the Context panel's sections. A
    /// heading picked in the outline puts the caret at the start of its
    /// line, which shows the line when it was folded away, and asks the
    /// editor to bring the line to the top of its view and take the
    /// keyboard.
    fn context_event(&mut self, event: ContextEvent) -> Task<Message> {
        match event {
            ContextEvent::ToggleSection(section) => self.sections.toggle(section),
            ContextEvent::ToggleTag(tag) => self.tags.toggle(&tag),
            ContextEvent::GoToLine(line) => {
                self.edit(Action::MoveTo {
                    position: Position::new(line, 0),
                    select: false,
                });
                self.reveal = Some(Reveal::new(self.session.document(), line));
            }
            ContextEvent::ShowTasks => {
                if !self.sections.is_open(ContextSection::Tasks) {
                    self.sections.toggle(ContextSection::Tasks);
                }
                return self.show_context_panel(true);
            }
            ContextEvent::OpenTask { note, line } => {
                return self.show_spot(SpotInNote {
                    note,
                    spot: NoteSpot::Run { line, bytes: 0..0 },
                });
            }
            ContextEvent::TickTask { note, line, text } => {
                return self.tick_task(note, line, &text);
            }
            // The note changed on disk: the tree's marks, the index and
            // with it the list follow.
            ContextEvent::Ticked(Ok(())) => return self.files_changed(),
            ContextEvent::Ticked(Err(reason)) => self.session.fail(reason),
        }
        Task::none()
    }

    /// Marks done the task of `note` that the todo list showed on `line`
    /// reading `text` (D97). In the open note it is ticked in the editor,
    /// as a click on its checkbox is, one step to undo. Any other note is
    /// rewritten off the UI thread, only if it is still as read and only
    /// once its text from before is kept as a version; how that went
    /// arrives as [`ContextEvent::Ticked`]. A line that no longer holds
    /// the task is left alone.
    fn tick_task(&mut self, note: VaultPath, line: usize, text: &str) -> Task<Message> {
        if self.session.note() == Some(&note) {
            let still_there = todo_list::ticked(&self.session.document().text(), line, text);
            if still_there.is_some() {
                self.edit(Action::ToggleTask { line });
            }
            return self.finish(None);
        }
        let text = text.to_owned();
        let stale = fl!("task-changed", note = note.stem());
        self.rewrite_line(note, stale, move |read| {
            todo_list::ticked(read, line, &text)
        })
    }

    /// Changes one line of `note`, a note that is not open, off the UI
    /// thread: `changed` gives the note's new text from the text read, or
    /// `None` when the line is not as expected any more, which the user
    /// is told as `stale`. The note is written only if it is still as
    /// read and only once its text from before is kept as a version
    /// (D86); how it went arrives as [`ContextEvent::Ticked`].
    fn rewrite_line(
        &mut self,
        note: VaultPath,
        stale: String,
        changed: impl FnOnce(&str) -> Option<String> + Send + 'static,
    ) -> Task<Message> {
        let Some(vault) = self.vault.clone() else {
            return Task::none();
        };
        in_background(move || {
            let written = vault
                .read(&note)
                .map_err(|error| error.to_string())
                .and_then(|read| {
                    let text = changed(&read.text).ok_or(stale)?;
                    vault
                        .rewrite_once_kept(&note, &text, read.fingerprint)
                        .map(|_| ())
                        .map_err(|error| error.to_string())
                });
            Message::Context(ContextEvent::Ticked(written))
        })
    }

    /// The vault as a plugin called now is shown it: the index, and the
    /// open note as the editor holds it.
    fn vault_view(&self) -> VaultView {
        let open = self.session.note();
        VaultView {
            index: Arc::clone(&self.index),
            open: open.map(|note| (note.clone(), self.session.document().text())),
        }
    }

    /// Starts the plugins the settings turn on (D101), off the UI
    /// thread: each is read from the plugins folder, compiled and asked
    /// for its commands and its panel. How it went arrives as
    /// [`PluginEvent::Started`].
    fn start_plugins(&mut self) -> Task<Message> {
        let granted = self.config.plugins.granted().0;
        let Some(vault) = self.vault.clone() else {
            return Task::none();
        };
        if granted.is_empty() {
            return Task::none();
        }
        let installed = self.installed.clone();
        let (run, view) = (self.plugins.run(), self.vault_view());
        in_background(move || {
            let limits = pothi_plugins::Limits::default();
            let starts = running_plugins::start(&installed, &granted, &vault, &view, limits);
            Message::Plugin(PluginEvent::Started(run, starts))
        })
    }

    /// Tells the plugin `name` of `gesture`, off the UI thread, showing
    /// it the vault as it is now. Its answer arrives as
    /// [`PluginEvent::Answered`]; a plugin that is not running is not
    /// called.
    fn call_plugin(&mut self, name: &PluginName, gesture: Gesture) -> Task<Message> {
        let Some(handle) = self.plugins.handle(name) else {
            return Task::none();
        };
        let (plugin, run, view) = (name.clone(), self.plugins.run(), self.vault_view());
        let is_command = matches!(gesture, Gesture::Run(_));
        in_background(move || {
            let outcome = handle.answer(&gesture, view);
            Message::Plugin(PluginEvent::Answered(running_plugins::Answer {
                plugin,
                run,
                is_command,
                outcome,
            }))
        })
    }

    /// Asks every running plugin for its panel again: the vault changed.
    fn refresh_plugins(&mut self) -> Task<Message> {
        let names = self.plugins.names();
        Task::batch(
            names
                .iter()
                .map(|name| self.call_plugin(name, Gesture::Refresh)),
        )
    }

    /// Follows what happened with the plugins (D101, D104). A plugin that was
    /// not started or that stopped is told to the user and logged by its
    /// name; a plugin's answer is followed to the place it names, and the
    /// edits it asked for are made. After a command that leads nowhere
    /// the Context panel shows, with the plugin's section in it.
    fn plugin_event(&mut self, event: PluginEvent) -> Task<Message> {
        match event {
            PluginEvent::Started(run, starts) => {
                for (name, reason) in self.plugins.started(run, starts) {
                    tracing::warn!(target: "pothi::plugins", "{name} was not started: {reason:?}");
                    self.session.fail(reason.told(&name));
                }
                // The index may have arrived while the plugins started.
                Task::batch([self.refresh_plugins(), self.finish(None)])
            }
            PluginEvent::Call(name, gesture) => self.call_plugin(&name, gesture),
            PluginEvent::ToggleSection(name) => {
                self.plugins.toggle_section(name);
                Task::none()
            }
            PluginEvent::Listed(listed) => {
                self.plugin_list.read(listed);
                Task::none()
            }
            PluginEvent::Turn(name, on) => {
                let change = self.plugin_list.turned(&name, on);
                if !change.is_some_and(|change| self.change_config(&change)) {
                    return Task::none();
                }
                // The plugins run as the settings now say, at once.
                self.plugins.forget();
                Task::batch([self.start_plugins(), self.finish(None)])
            }
            PluginEvent::Answered(answer) => {
                let name = answer.plugin.clone();
                if let Err(failure) = &answer.outcome {
                    tracing::warn!(target: "pothi::plugins", "{name} stopped: {failure:?}");
                }
                match self.plugins.answered(answer) {
                    running_plugins::Outcome::Stale => Task::none(),
                    running_plugins::Outcome::Stopped => {
                        self.session
                            .fail(fl!("plugin-stopped", name = name.as_str()));
                        self.finish(None)
                    }
                    running_plugins::Outcome::Follow(place, edits, shows_panel) => {
                        let mut work: Vec<Task<Message>> = edits
                            .into_iter()
                            .map(|edit| self.make_plugin_edit(edit))
                            .collect();
                        if shows_panel {
                            work.push(self.show_context_panel(true));
                        }
                        if let Some(place) = place {
                            let line = usize::try_from(place.line).unwrap_or(usize::MAX);
                            work.push(self.show_spot(SpotInNote {
                                note: place.note,
                                spot: NoteSpot::Run { line, bytes: 0..0 },
                            }));
                        }
                        Task::batch(work)
                    }
                }
            }
        }
    }

    /// Makes an edit a plugin asked for (D99), as Pothi makes its own
    /// tick (D97): in the editor when the note is open, one step to undo,
    /// and otherwise on disk through [`Self::rewrite_line`]. An edit that
    /// does not fit the note's text any more changes nothing.
    fn make_plugin_edit(&mut self, edit: LineEdit) -> Task<Message> {
        if self.session.note() == Some(edit.note()) {
            if let Some(place) = edit.place_in(&self.session.document().text()) {
                let replaced = vec![(place, edit.replacement().to_owned())];
                self.edit(Action::ReplaceRanges(replaced));
            }
            return self.finish(None);
        }
        let note = edit.note().clone();
        let stale = fl!("plugin-edit-stale", note = note.stem());
        self.rewrite_line(note, stale, move |read| edit.applied_to(read))
    }

    /// A plugin's section of the Context panel (D101): its panel's rows
    /// under its title: an item is a button that tells the plugin of the
    /// press, with a checkbox before it when the plugin gave it one; a
    /// heading and a line of text are drawn and not pressed. At most
    /// [`running_plugins::ROWS_DRAWN`] rows are drawn; the rest are
    /// counted under them.
    fn plugin_section<'a>(
        &'a self,
        name: &'a PluginName,
        panel: &'a Panel,
    ) -> Element<'a, Message> {
        let title = running_plugins::section_title(name, panel).to_owned();
        let toggle = Message::Plugin(PluginEvent::ToggleSection(name.clone()));
        folding_section(self.plugins.is_open(name), toggle, title, || {
            let call = |gesture| Message::Plugin(PluginEvent::Call(name.clone(), gesture));
            let mut rows = list::list_column();
            for row in panel.rows.iter().take(running_plugins::ROWS_DRAWN) {
                let row = match row {
                    PanelRow::Item(item) => item,
                    PanelRow::Heading(heading) => {
                        let title = text::heading(heading.text.clone()).into();
                        rows = rows.add(captioned(title, heading.caption.as_ref(), 4));
                        continue;
                    }
                    PanelRow::Text(line) => {
                        rows = rows.add(text::body(line.clone()));
                        continue;
                    }
                };
                let label = text::body(row.text.clone()).into();
                let label = button::custom(captioned(label, row.caption.as_ref(), 2))
                    .class(cosmic::theme::Button::Text)
                    .padding(0)
                    .on_press(call(Gesture::Pressed(row.id.clone())));
                let Some(checked) = row.checked else {
                    rows = rows.add(label);
                    continue;
                };
                let tick = call(Gesture::Toggled(row.id.clone()));
                rows = rows.add(
                    cosmic::iced::widget::row![
                        widget::checkbox(checked).on_toggle(move |_| tick.clone()),
                        label,
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                );
            }
            let count: usize = running_plugins::rows_not_drawn(panel);
            if count > 0 {
                rows = rows.add(text::caption(fl!("plugin-rows-more", count = count)));
            }
            rows.into()
        })
    }

    /// The tasks section (D97): every task of the vault not yet done,
    /// under its note. A press on a task's text goes to its line; its
    /// checkbox marks it done in its note. The index is read in the
    /// background, so a task typed or ticked shows once the note is
    /// saved and read.
    fn tasks_section(&self) -> Element<'_, Message> {
        let list = todo_list::todo_list(&self.index);
        if list.notes.is_empty() {
            return text::body(fl!("tasks-none")).into();
        }
        let mut rows = list::list_column();
        for group in list.notes {
            let mut lines: Vec<Element<'_, Message>> =
                vec![text::heading(group.note.stem()).into()];
            if let Some(folder) = group.note.parent() {
                lines.push(text::caption(folder.as_str().to_owned()).into());
            }
            rows = rows.add(cosmic::iced::widget::Column::with_children(lines).spacing(4));
            for (line, task) in group.tasks {
                let note = group.note.clone();
                let tick = ContextEvent::TickTask {
                    note: note.clone(),
                    line,
                    text: task.to_owned(),
                };
                let shown = if task.is_empty() {
                    fl!("tasks-untitled")
                } else {
                    task.to_owned()
                };
                rows = rows.add(
                    cosmic::iced::widget::row![
                        widget::checkbox(false).on_toggle(move |_| Message::Context(tick.clone())),
                        button::custom(text::body(shown))
                            .class(cosmic::theme::Button::Text)
                            .padding(0)
                            .on_press(Message::Context(ContextEvent::OpenTask { note, line })),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                );
            }
        }
        if list.more > 0 {
            let count: usize = list.more;
            rows = rows.add(text::caption(fl!("tasks-more", count = count)));
        }
        rows.into()
    }

    /// The versions section: the open note's earlier versions, newest
    /// first, each a button that opens it to compare.
    fn versions_section(&self) -> Element<'_, Message> {
        if let Some(failure) = self.history.failure() {
            return text::body(fl!("versions-failed", reason = failure)).into();
        }
        let versions = self.history.versions();
        if versions.is_empty() {
            return text::body(if self.history.is_listing() {
                fl!("versions-reading")
            } else {
                fl!("versions-none")
            })
            .into();
        }
        let now = SystemTime::now();
        let mut rows = list::list_column();
        for (index, version) in versions.iter().enumerate() {
            rows = rows.add(
                list::button(text::body(self.version_label(version.saved_at(), now)))
                    .on_press(Message::History(HistoryEvent::Open(index))),
            );
        }
        rows.into()
    }

    /// When a version was kept, as the version history names it.
    fn version_label(&self, saved_at: SystemTime, now: SystemTime) -> String {
        match VersionTime::of(saved_at, now, &self.time_zone) {
            Some(VersionTime {
                day: VersionDay::Today,
                clock,
            }) => fl!("version-today", time = clock),
            Some(VersionTime {
                day: VersionDay::Yesterday,
                clock,
            }) => fl!("version-yesterday", time = clock),
            Some(VersionTime {
                day: VersionDay::On(date),
                clock,
            }) => fl!("version-on", date = date, time = clock),
            None => fl!("version-unknown-time"),
        }
    }

    /// A version opened to compare: when it was kept, what restoring it
    /// would change, and the button that restores it.
    fn version_view<'a>(&'a self, opened: &'a OpenedVersion) -> Element<'a, Message> {
        let back = button::icon(icon::from_name("go-previous-symbolic"))
            .label(fl!("all-versions"))
            .on_press(Message::History(HistoryEvent::Close));
        let when = self.version_label(opened.version.saved_at(), SystemTime::now());
        let view =
            cosmic::iced::widget::column![back, text::heading(fl!("version-from", when = when))]
                .spacing(12);
        match &opened.reading {
            Reading::Waiting(_) => view.push(text::body(fl!("versions-reading"))),
            Reading::Failed(reason) => {
                view.push(text::body(fl!("version-failed", reason = reason.as_str())))
            }
            Reading::Read { comparison, .. } if comparison.is_same() => {
                view.push(text::body(fl!("version-same")))
            }
            Reading::Read { comparison, .. } => view
                .push(text::body(fl!(
                    "version-changes",
                    added = comparison.added,
                    removed = comparison.removed
                )))
                .push(
                    button::suggested(fl!("restore-version"))
                        .on_press(Message::History(HistoryEvent::Restore)),
                )
                .push(comparison_rows(comparison)),
        }
        .into()
    }

    /// What the Context panel's button says on hover: how many notes link
    /// to the open note, or the panel's name with no note open.
    fn context_hint(&self) -> String {
        self.session.note().map_or_else(
            || fl!("context-panel"),
            |note| fl!("backlink-count", count = self.linking_notes(note)),
        )
    }

    /// How many notes link to `note`, for the status bar.
    fn linking_notes(&self, note: &VaultPath) -> usize {
        self.index
            .backlinks(note)
            .chunk_by(|one, other| one.from == other.from)
            .count()
    }

    /// The backlinks section: each note that links to the open note, with
    /// the line every such link sits on, as a button that opens it. The
    /// index is read in the background, so a note's newest links show once
    /// the reading that follows a change lands.
    fn backlinks_section(&self) -> Element<'_, Message> {
        let Some(note) = self.session.note() else {
            return text::body(fl!("backlinks-no-note")).into();
        };
        let backlinks = self.index.backlinks(note);
        if backlinks.is_empty() {
            return text::body(fl!("backlinks-none")).into();
        }
        let mut notes = list::list_column();
        for mentions in backlinks.chunk_by(|one, other| one.from == other.from) {
            let Some(first) = mentions.first() else {
                continue;
            };
            let mut lines: Vec<Element<'_, Message>> =
                vec![text::heading(first.from.stem()).into()];
            if let Some(folder) = first.from.parent() {
                lines.push(text::caption(folder.as_str().to_owned()).into());
            }
            lines.extend(
                mentions
                    .iter()
                    .map(|mention| text::body(mention.context).into()),
            );
            notes = notes.add(
                list::button(cosmic::iced::widget::Column::with_children(lines).spacing(4))
                    .on_press(Message::OpenNote(first.from.clone())),
            );
        }
        notes.into()
    }

    /// Submits the file dialog: closes it and makes the change it describes,
    /// or keeps it open while its name or folder can't be used (it says why).
    fn submit_form(&mut self) -> Option<Effect> {
        let change = self
            .form
            .as_ref()
            .and_then(|form| form.change(self.explorer.tree()))?;
        self.form = None;
        self.session.change_files(change)
    }

    /// Carries out what happened to the window around the note.
    fn window_event(&mut self, event: WindowEvent) -> Task<Message> {
        match event {
            WindowEvent::Run(Command::App(command)) => {
                return self.update(self.message_for(command));
            }
            WindowEvent::Run(Command::Editor(command)) => {
                // The press that opened the menu bar took the keyboard
                // from the editor; typing goes on in the note.
                return Task::batch([
                    self.run_editor_command(command),
                    cosmic::iced::widget::operation::focus(EDITOR.clone()),
                ]);
            }
            WindowEvent::ToggleFileTree => self.core.nav_bar_toggle(),
            WindowEvent::CollapseFolders => self.explorer.collapse_all(),
            WindowEvent::FilterTree(filter) => self.explorer.set_filter(filter),
            WindowEvent::ShowAbout(shows) => self.shows_about = shows,
            WindowEvent::ShowSettings(shows) => {
                self.settings = shows.then(SettingsScreen::default);
                self.core.set_show_context(shows);
                self.plugin_list = PluginList::default();
                if shows {
                    return self.list_plugins();
                }
            }
        }
        Task::none()
    }

    /// Runs an editor command picked from a menu on the open note, as its
    /// shortcut would in the editor.
    fn run_editor_command(&mut self, command: EditorCommand) -> Task<Message> {
        match command.step(self.session.document()) {
            CommandStep::Perform(action) => self.edit(action),
            CommandStep::Copy { cut } => {
                if let Some(text) = self.session.document().selected_text() {
                    if cut {
                        self.edit(Action::Backspace);
                    }
                    return clipboard::write(text);
                }
            }
            CommandStep::Paste => {
                return clipboard::read().and_then(|text| {
                    cosmic::task::message(cosmic::Action::App(Message::Edit(Action::Insert(text))))
                });
            }
            CommandStep::Nothing => {}
        }
        Task::none()
    }

    /// Applies an edit from the editor, then brings the link suggestions up
    /// to date: typing in a link offers notes for it (D38).
    fn edit(&mut self, action: Action) {
        let revision = self.session.document().revision();
        self.session.edit(action);
        let typed = self.session.document().revision() != revision;
        let scope = Scope {
            tree: self.explorer.tree(),
            recent: self.session.recent_notes(),
            open: self.session.note(),
        };
        self.links
            .update(self.session.document(), typed, scope, &self.index);
    }

    /// Carries out the user's answer to the link suggestions: a pick writes
    /// the note or heading into the link ([`LinkSuggestions::pick`], D38,
    /// D85); a dismissal hides them for this link.
    fn suggestion(&mut self, event: SuggestionEvent) {
        match event {
            SuggestionEvent::Dismissed => self.links.dismiss(self.session.document()),
            SuggestionEvent::Picked(index) => {
                let actions = self.links.pick(
                    index,
                    self.session.document(),
                    &self.index,
                    self.session.note(),
                );
                for action in actions.into_iter().flatten() {
                    self.edit(action);
                }
            }
        }
    }

    /// Whether the question about a web link is the dialog showing, so
    /// Enter answers it.
    fn asks_about_a_link(&self) -> bool {
        self.link_question.is_some() && self.session.prompt().is_none()
    }

    /// Takes the user's answer to the question about a web link (D82):
    /// agreed, the address is handed to the desktop to open (D81);
    /// either way the question closes.
    fn answer_link_question(&mut self, opens: bool) -> Task<Message> {
        match self.link_question.take() {
            Some(question) if opens => open_address(question.address()),
            _ => Task::none(),
        }
    }

    /// Clears a notice the user has read.
    fn dismiss(&mut self, notice: Notice) {
        match notice {
            Notice::Error => self.session.dismiss_error(),
            Notice::LinkReport => self.session.dismiss_link_report(),
        }
    }

    /// Follows the link at `position` in the open note: opens its note, at
    /// the heading the link names when it names one (D80), or asks for the
    /// missing note it names, with the name and folder filled in, so a
    /// misclick never leaves an empty note behind. A link to a heading of
    /// the open note goes there, and a link to a web page or a mail
    /// address asks whether to open it (D82).
    fn follow(&mut self, position: Position) -> Task<Message> {
        if let Some(address) = self.session.web_address_at(position) {
            self.link_question = Some(LinkQuestion::new(address));
            return Task::none();
        }
        let Some((from, link)) = self.session.note().zip(self.session.link_at(position)) else {
            return Task::none();
        };
        if let Some(place) = heading_spot(&link, from, &self.index) {
            return self.show_spot(place);
        }
        let destination = destination(&link, from, &self.index, self.explorer.tree());
        destination.map_or_else(Task::none, |destination| self.go_to(destination))
    }

    /// Opens `destination`'s note, or asks for the note it would create with
    /// its name and folder filled in, so a stray pick never leaves an empty
    /// note behind. The open note itself needs nothing.
    fn go_to(&mut self, destination: Destination) -> Task<Message> {
        match destination {
            Destination::Note(note) if self.session.note() == Some(&note) => Task::none(),
            Destination::Note(note) => {
                let effect = self.session.request(Intent::Open(note));
                self.finish(effect)
            }
            Destination::NewNote { folder, name } => {
                let mut form = FileForm::new_note(folder);
                form.set_name(name);
                self.open_form(form)
            }
        }
    }

    /// Takes in a listing of the vault: the tree shows it, and notes gone
    /// from it leave the way back and forward.
    fn scanned(&mut self, ticket: FlightTicket, listing: Result<Tree, String>) -> Task<Message> {
        let scanned = self.explorer.scanned(ticket, listing);
        let search = match scanned.outcome {
            Ok(true) => {
                let tree = self.explorer.tree();
                self.session
                    .forget_missing(|note| tree.kind_of(note) == Some(EntryKind::Note));
                // The listing may hold notes the search's last reading
                // had not.
                self.search_vault_again()
            }
            Ok(false) => Task::none(),
            Err(error) => {
                self.session.fail(error);
                Task::none()
            }
        };
        Task::batch([self.list_in_background(scanned.next), search])
    }

    /// Takes `config` into use (D43, D44): the keymap it describes, when a
    /// vault left alone locks, the note's text size. What it holds that
    /// can't be used is logged and given back, for the caller to tell the
    /// user.
    fn apply_config(&mut self, config: Config) -> Vec<String> {
        let (keymap, keymap_problems) = pothi_keymap::keymap(&config.keymap, is_known);
        self.shortcuts = Shortcuts::new(&keymap);
        self.key_binds = menu_shortcuts::key_binds(&keymap);
        self.keymap = keymap;
        let (idle_lock, idle_problem) = IdleLock::new(&config.encrypted_vaults);
        self.idle_lock = idle_lock.since(&self.idle_lock);
        let (_, text_problem) = config.editor.text_size();
        let template_problems = [
            config.daily_notes.folder().1,
            config.daily_notes.template().1,
            config.templates.folder().1,
        ];
        let plugin_problems = config.plugins.granted().1;
        self.config = config;
        let problems: Vec<String> = keymap_problems
            .iter()
            .map(ToString::to_string)
            .chain(idle_problem)
            .chain(text_problem)
            .chain(template_problems.into_iter().flatten())
            .chain(plugin_problems)
            .collect();
        for problem in &problems {
            tracing::warn!(target: "pothi::config", "{problem}");
        }
        problems
    }

    /// Makes `change` in the config file and takes the settings the file
    /// then holds into use (D73), telling the settings screen how it went.
    /// The file is a few lines and is written here, so two changes made
    /// one after the other reach it in that order. Says whether the
    /// change was made.
    fn change_config(&mut self, change: &ConfigChange) -> bool {
        let outcome = match &self.config_file {
            None => Err(SettingsNotice::NoFile),
            Some(file) => config_file::change(file, change).map_err(SettingsNotice::NotSaved),
        };
        let outcome = outcome.map(|config| self.apply_config(config));
        let is_made = outcome.is_ok();
        if let Some(settings) = &mut self.settings {
            settings.changed(outcome);
        }
        is_made
    }

    /// Reads the plugins there are to turn on for the settings screen
    /// (D104), off the UI thread: each is compiled to learn what it asks
    /// for. They arrive as [`PluginEvent::Listed`].
    fn list_plugins(&mut self) -> Task<Message> {
        let installed = self.installed.clone();
        let turned_on = self.config.plugins.granted().0;
        in_background(move || {
            let sandbox = Sandbox::new(pothi_plugins::Limits::default());
            let listed =
                sandbox.map(|sandbox| plugin_list::listed(&sandbox, &installed, &turned_on));
            Message::Plugin(PluginEvent::Listed(listed.unwrap_or_default()))
        })
    }

    /// The settings screen's plugins (D104): each plugin there is to turn
    /// on with where it comes from and what it asks for, and a switch
    /// that turns it on, allowing just that, or off.
    fn plugin_settings(&self) -> Element<'_, Message> {
        let mut section = widget::settings::section().title(fl!("settings-plugins"));
        let granted = self.config.plugins.granted().0;
        match self.plugin_list.rows(&granted) {
            None => section = section.add(text::body(fl!("settings-plugins-reading"))),
            Some(rows) => {
                for row in rows {
                    let name = row.name.clone();
                    let turn = move |on| Message::Plugin(PluginEvent::Turn(name.clone(), on));
                    section = section.add(
                        widget::settings::item::builder(row.name.to_string())
                            .description(row.description)
                            .toggler_maybe(row.is_on, row.can_turn.then_some(turn)),
                    );
                }
            }
        }
        let trust = match self.installed.folder() {
            Some(folder) => {
                fl!(
                    "settings-plugins-folder",
                    folder = folder.display().to_string()
                )
            }
            None => fl!("settings-plugins-no-folder"),
        };
        section.add(text::caption(trust)).into()
    }

    /// Takes in something done in the settings screen, and makes the
    /// change it asks for. Events for a screen already closed change
    /// nothing.
    fn settings_event(&mut self, event: SettingsEvent) -> Task<Message> {
        let minutes = self.idle_lock.minutes();
        let change = self
            .settings
            .as_mut()
            .and_then(|settings| settings.follow(event, minutes));
        if let Some(change) = change {
            let _ = self.change_config(&change);
        }
        self.finish(None)
    }

    /// Whether the Context panel shows: the drawer open on the open
    /// note's context, which the settings screen shares the place of.
    fn shows_context_panel(&self) -> bool {
        self.core.show_context() && self.settings.is_none()
    }

    /// Whether a command in the settings screen waits for its new
    /// shortcut, so key presses are the screen's.
    fn records_a_shortcut(&self) -> bool {
        self.settings
            .as_ref()
            .is_some_and(|settings| settings.recording().is_some())
    }

    /// The message that carries out `command`.
    fn message_for(&self, command: AppCommand) -> Message {
        match command {
            AppCommand::SaveNote => Message::Save,
            AppCommand::NewNote => Message::NewNote,
            AppCommand::NewFolder => Message::NewFolder,
            AppCommand::OpenVault => Message::ChooseFolder,
            AppCommand::NewEncryptedVault => Message::EncryptedVault(EncryptedVaultEvent::New),
            AppCommand::LockVault => Message::EncryptedVault(EncryptedVaultEvent::Lock),
            AppCommand::EncryptFolder => {
                Message::EncryptedVault(EncryptedVaultEvent::EncryptFolder)
            }
            AppCommand::ImportFiles => Message::Import(ImportEvent::ChooseFiles),
            AppCommand::ImportFolder => Message::Import(ImportEvent::ChooseFolder),
            AppCommand::ExportVault => Message::Export(ExportEvent::ChooseForVault),
            AppCommand::OpenSwitcher => Message::OpenSwitcher,
            AppCommand::ToggleContextPanel => Message::ShowContext(!self.shows_context_panel()),
            AppCommand::GoBack => Message::Go(Direction::Back),
            AppCommand::GoForward => Message::Go(Direction::Forward),
            AppCommand::ToggleFileTree => Message::Window(WindowEvent::ToggleFileTree),
            AppCommand::ShowAbout => Message::Window(WindowEvent::ShowAbout(true)),
            AppCommand::Quit => Message::CloseRequested,
            AppCommand::OpenSettings => {
                Message::Window(WindowEvent::ShowSettings(self.settings.is_none()))
            }
            AppCommand::FindInNote => Message::Search(SearchEvent::Show { replaces: false }),
            AppCommand::ReplaceInNote => Message::Search(SearchEvent::Show { replaces: true }),
            AppCommand::FindNext => Message::Search(SearchEvent::Step(Step::Next)),
            AppCommand::FindPrevious => Message::Search(SearchEvent::Step(Step::Previous)),
            AppCommand::FindInVault => Message::VaultSearch(VaultSearchEvent::Show),
            AppCommand::ReplaceInVault => replace_event(VaultReplaceEvent::Show),
            AppCommand::CloseTab => Message::Tab(TabEvent::CloseShown),
            AppCommand::NextTab => Message::Tab(TabEvent::Step(true)),
            AppCommand::PreviousTab => Message::Tab(TabEvent::Step(false)),
            AppCommand::OpenCommands => Message::Switcher(SwitcherEvent::ShowCommands),
            AppCommand::ShowTasks => Message::Context(ContextEvent::ShowTasks),
            AppCommand::ToggleSplit => Message::Tab(TabEvent::ToggleSplit),
            AppCommand::FocusOtherPane => Message::Tab(TabEvent::FocusOther),
            AppCommand::OpenDailyNote => Message::Template(TemplateEvent::OpenToday),
            AppCommand::InsertTemplate => Message::Template(TemplateEvent::Choose),
        }
    }

    /// The buttons for what is done most (back, forward, a new note,
    /// finding a note), then the menu bar (D72). The bar comes last because
    /// libcosmic folds it into one button by the room it is handed, and a
    /// row hands each child what the ones before it left: placed first, the
    /// bar keeps its width and the buttons are cut off.
    fn header_buttons(&self) -> Vec<Element<'_, Message>> {
        let menus = main_menu::menus(self.menu_state(), self.session.document())
            .into_iter()
            .map(|menu| (menu.label, menu_items(menu.entries)))
            .collect();
        let menu_bar = widget::responsive_menu_bar()
            .item_width(menu::ItemWidth::Uniform(MENU_WIDTH))
            .into_element(
                &self.core,
                &self.key_binds,
                MENU_BAR.clone(),
                Message::Surface,
                menus,
            );
        let navigation = self.session.navigation();
        let back = button::icon(icon::from_name("go-previous-symbolic")).on_press_maybe(
            navigation
                .can_go(Direction::Back)
                .then_some(Message::Go(Direction::Back)),
        );
        let forward = button::icon(icon::from_name("go-next-symbolic")).on_press_maybe(
            navigation
                .can_go(Direction::Forward)
                .then_some(Message::Go(Direction::Forward)),
        );
        let has_vault = self.vault.is_some();
        let new_note = button::icon(icon::from_name("document-new-symbolic"))
            .on_press_maybe(has_vault.then_some(Message::NewNote));
        let find = button::icon(icon::from_name("system-search-symbolic"))
            .on_press_maybe(has_vault.then_some(Message::OpenSwitcher));
        vec![
            with_tooltip(back, self.hint(fl!("go-back"), AppCommand::GoBack)),
            with_tooltip(forward, self.hint(fl!("go-forward"), AppCommand::GoForward)),
            with_tooltip(new_note, self.hint(fl!("new-note"), AppCommand::NewNote)),
            with_tooltip(find, self.hint(fl!("find-note"), AppCommand::OpenSwitcher)),
            menu_bar,
        ]
    }

    /// What the menu bar needs to know of the app to tell which of its
    /// entries apply.
    fn menu_state(&self) -> MenuState {
        let navigation = self.session.navigation();
        let has_vault = self.vault.is_some();
        MenuState {
            has_vault,
            has_encrypted_vault: self.has_encrypted_vault(),
            // One import runs at a time.
            can_import: has_vault && !self.import.is_active(),
            can_export: has_vault && !self.export.is_active(),
            can_save: self.session.is_dirty(),
            can_go_back: navigation.can_go(Direction::Back),
            can_go_forward: navigation.can_go(Direction::Forward),
            shows_file_tree: self.core.nav_bar_active(),
            shows_context_panel: self.shows_context_panel(),
            open_tabs: self.session.tabs().len(),
            is_split: self.split.beside().is_some(),
        }
    }

    /// Carries out a click on an entry in the file tree: a folder is
    /// selected and opens or closes, a note opens. A release that ends a
    /// drag back on the note it started from is no click.
    fn entry_clicked(&mut self, entry: Entry) -> Task<Message> {
        if self
            .file_drag
            .take()
            .is_some_and(|drag| drag.dragged().is_some())
        {
            return Task::none();
        }
        self.explorer.select(&entry, self.session.note());
        match entry.kind {
            EntryKind::Folder => {
                self.explorer.toggle(entry.path);
                Task::none()
            }
            EntryKind::Note => {
                let effect = self.session.request(Intent::Open(entry.path));
                self.finish(effect)
            }
            // An image is shown where a note embeds it (D55); a click only
            // selects it.
            EntryKind::Image => Task::none(),
        }
    }

    /// Follows a note pressed in the file tree (D45): the press becomes a
    /// drag once the pointer moves far enough, any release ends it, and a
    /// drop over the open note links the dragged note there, as one edit
    /// that undoes in one step. A release over a folder in the tree moves
    /// the file there (D57), as the file dialog's move does, links
    /// included; a folder that has an entry of that name says so.
    fn follow_tree_drag(&mut self, step: TreeDrag) -> Option<Effect> {
        match step {
            TreeDrag::Pressed(file) => self.file_drag = Some(FileDrag::pressed(file)),
            TreeDrag::Moved(x, y) => {
                if let Some(drag) = &mut self.file_drag {
                    drag.moved((x, y));
                }
            }
            TreeDrag::OverRows(offset) => {
                let pitch =
                    ROW_HEIGHT + f32::from(cosmic::theme::active().cosmic().spacing.space_xxs);
                let folder = DropFolder::under(self.explorer.entry_at(offset, pitch));
                if let Some(drag) = &mut self.file_drag {
                    drag.over(folder);
                }
            }
            TreeDrag::LeftTree => {
                if let Some(drag) = &mut self.file_drag {
                    drag.left_tree();
                }
            }
            TreeDrag::Released => {
                let drag = self.file_drag.take()?;
                match drag.released(self.explorer.tree())? {
                    TreeDrop::Move(change) => return self.session.change_files(change),
                    TreeDrop::Taken(path) => {
                        let folder = folder_label(path.parent().as_ref());
                        self.session
                            .fail(fl!("drop-taken", name = path.name(), folder = folder));
                    }
                }
            }
            TreeDrag::Dropped(at) => {
                let drag = self.file_drag.take();
                let actions = drag
                    .as_ref()
                    .and_then(FileDrag::dragged)
                    .zip(self.session.note())
                    .map(|(note, from)| link_drop(note, at, from, &self.index));
                for action in actions.into_iter().flatten() {
                    self.edit(action);
                }
            }
        }
        None
    }

    /// The strip over the file tree, which says which vault the tree
    /// lists: the name of the folder of `vault`, after a padlock when the
    /// vault is an encrypted one, and the tree's buttons.
    fn tree_header(&self, vault: &Vault) -> Element<'_, Message> {
        let space = cosmic::theme::active().cosmic().spacing;
        let padlock = vault.is_encrypted().then(|| {
            with_tooltip(
                icon::from_name("changes-prevent-symbolic").size(16).icon(),
                fl!("encrypted-vault"),
            )
        });
        let name = text::heading(shown_name(vault.folder()))
            .wrapping(cosmic::iced::widget::text::Wrapping::None)
            .ellipsize(ONE_LINE)
            .width(Length::Fill);
        cosmic::iced::widget::row![]
            .push_maybe(padlock)
            .push(name)
            .extend(self.tree_buttons())
            .spacing(space.space_xxs)
            .padding([space.space_xxs, space.space_xs])
            .align_y(Alignment::Center)
            .into()
    }

    /// The buttons over the file tree, in their order: a new note, a new
    /// folder, and every folder closed.
    fn tree_buttons(&self) -> Vec<Element<'_, Message>> {
        let new_note = button::icon(icon::from_name("document-new-symbolic"))
            .extra_small()
            .on_press(Message::NewNote);
        let new_folder = button::icon(icon::from_name("folder-new-symbolic"))
            .extra_small()
            .on_press(Message::NewFolder);
        let mut arrows = icon::from_svg_bytes(COLLAPSE_ALL_ICON);
        arrows.symbolic = true;
        let has_open_folders = self.explorer.has_open_folders();
        let collapse = button::icon(arrows).extra_small().on_press_maybe(
            has_open_folders.then_some(Message::Window(WindowEvent::CollapseFolders)),
        );
        vec![
            with_tooltip(new_note, self.hint(fl!("new-note"), AppCommand::NewNote)),
            with_tooltip(
                new_folder,
                self.hint(fl!("new-folder"), AppCommand::NewFolder),
            ),
            with_tooltip(collapse, fl!("collapse-folders")),
        ]
    }

    /// One row of the file tree, in the navigation bar's style: indented
    /// by depth, with the entry's mark and its name on one line, cut short
    /// with an ellipsis where the row has no room for it, shaded when
    /// `is_highlighted` or hovered. Resting the pointer on the row shows
    /// the entry's whole path, and a right-click its menu.
    fn tree_row(
        &self,
        entry: &Entry,
        is_highlighted: bool,
    ) -> Element<'_, cosmic::Action<Message>> {
        let space = cosmic::theme::active().cosmic().spacing;
        let mark: Element<'_, Message> = self.explorer.mark(entry).icon_name().map_or_else(
            || cosmic::iced::widget::space().width(MARK_SIZE).into(),
            |name| icon::from_name(name).size(MARK_SIZE).icon().into(),
        );
        let depth = u16::try_from(entry.path.depth()).unwrap_or(u16::MAX);
        let label = cosmic::iced::widget::row![
            cosmic::iced::widget::space().width(INDENT * f32::from(depth)),
            mark,
            text::body(entry.path.stem().to_owned())
                .wrapping(cosmic::iced::widget::text::Wrapping::None)
                .ellipsize(ONE_LINE)
                .width(Length::Fill),
        ]
        .spacing(space.space_xxs)
        .align_y(Alignment::Center);
        let content = widget::container(label)
            .padding([0, space.space_s])
            .height(ROW_HEIGHT)
            .width(Length::Fill)
            .align_y(Alignment::Center);
        let mut row = button::custom(content)
            .padding(0)
            .width(Length::Fill)
            .class(row_class(is_highlighted))
            .on_press(Message::EntryClicked(entry.clone()));
        if matches!(entry.kind, EntryKind::Note | EntryKind::Image) {
            row = row.on_press_down(Message::TreeDrag(TreeDrag::Pressed(entry.path.clone())));
        }
        let path = widget::text(entry.path.as_str().to_owned());
        let row = widget::tooltip(row, path, tooltip::Position::Right).delay(ROW_TOOLTIP_DELAY);
        let row = Element::from(row).map(cosmic::Action::App);
        let mut menu = widget::context_menu(
            row,
            Some(entry_menu(entry.kind, self.has_encrypted_vault())),
        )
        .on_open(cosmic::Action::App(Message::EntryMenu(entry.clone())))
        .on_surface_action(|action| cosmic::Action::Surface(action.flatten()));
        if let Some(window) = self.core.main_window_id() {
            menu = menu.window_id(window);
        }
        menu.into()
    }

    /// `label` with the first shortcut that runs `command`, for a tooltip:
    /// "Back (Alt+Left)".
    fn hint(&self, label: String, command: AppCommand) -> String {
        match self.keymap.chords(command.id()).first() {
            Some(chord) => format!("{label} ({chord})"),
            None => label,
        }
    }

    /// The app's command that the keymap runs for the key press `event`,
    /// when the press is a shortcut of one.
    fn command_of(&self, event: &keyboard::Event) -> Option<AppCommand> {
        let keyboard::Event::KeyPressed {
            key,
            physical_key,
            modifiers,
            ..
        } = event
        else {
            return None;
        };
        Chord::of_press(key, *physical_key, *modifiers)
            .filter(Chord::is_shortcut)
            .and_then(|chord| self.keymap.command(&chord))
            .and_then(AppCommand::from_id)
    }

    /// Carries out what happened to the search in the open note (D77).
    /// A step selects the place it leads to, which the editor brings
    /// into view; a replacement is an edit like any other, undone in one
    /// step.
    fn search_event(&mut self, event: SearchEvent) -> Task<Message> {
        match event {
            SearchEvent::Show { replaces } => return self.show_search(replaces),
            // With nothing looked for yet, a step asks for the text.
            SearchEvent::Step(_) if self.search.query().is_empty() => {
                return self.show_search(false);
            }
            SearchEvent::Close => {
                self.search.hide();
                return cosmic::iced::widget::operation::focus(EDITOR.clone());
            }
            SearchEvent::Tab(from) => {
                let to = match from {
                    SearchField::Query if self.search.replaces() => replacement_field(),
                    SearchField::Query | SearchField::Replacement => query_field(),
                };
                return text_input::focus(to);
            }
            SearchEvent::Key(press) => return self.search_key(&press),
            SearchEvent::Query(query) => {
                self.search.set_query(query);
                let actions = self.search.resume(self.session.document());
                self.select_found(actions);
            }
            SearchEvent::Toggle(switch) => {
                self.search.toggle(switch);
                let actions = self.search.resume(self.session.document());
                self.select_found(actions);
            }
            SearchEvent::Replacement(text) => self.search.set_replacement(text),
            SearchEvent::ToggleReplaces => self.search.toggle_replaces(),
            SearchEvent::Step(step) => {
                let actions = self.search.step(self.session.document(), step);
                self.select_found(actions);
            }
            SearchEvent::Replace => self.replace_found(),
            SearchEvent::ReplaceAll => {
                if let Some(edit) = self.search.replace_all(self.session.document()) {
                    self.edit(edit);
                }
            }
        }
        self.finish(None)
    }

    /// Shows the search bar over the note with its field focused and the
    /// field's text selected, so typing looks for other text. A dialog
    /// that shows keeps the keyboard.
    fn show_search(&mut self, replaces: bool) -> Task<Message> {
        if self.dialog().is_some() {
            return Task::none();
        }
        self.search.show(self.session.document(), replaces);
        text_input::focus(query_field()).chain(text_input::select_all(query_field()))
    }

    /// Performs the `actions` that select a place the search found, and
    /// tells the search where the selection came to rest.
    fn select_found(&mut self, actions: Vec<Action>) {
        if actions.is_empty() {
            return;
        }
        for action in actions {
            self.edit(action);
        }
        self.search.arrived(self.session.document());
    }

    /// Puts the replacement in the place the user is at and goes on to
    /// the next place; with the selection on no place, goes to the next
    /// one and changes nothing.
    fn replace_found(&mut self) {
        let actions = match self.search.replace_here(self.session.document()) {
            Some((edit, after)) => {
                self.edit(edit);
                self.search.seek(self.session.document(), after)
            }
            None => self.search.step(self.session.document(), Step::Next),
        };
        self.select_found(actions);
    }

    /// Carries out a key press some widget took while the search bar
    /// shows: Escape closes the bar, and the search's own shortcuts run,
    /// which the bar's fields keep from reaching the app as shortcuts.
    fn search_key(&mut self, press: &keyboard::Event) -> Task<Message> {
        if self.dialog().is_some() || self.records_a_shortcut() {
            return Task::none();
        }
        let is_escape = matches!(
            press,
            keyboard::Event::KeyPressed {
                key: Key::Named(keyboard::key::Named::Escape),
                ..
            }
        );
        if is_escape {
            return self.update(Message::Search(SearchEvent::Close));
        }
        self.command_of(press)
            .filter(|command| command.searches_note())
            .map_or_else(Task::none, |command| self.update(self.message_for(command)))
    }

    /// The search bar over the note (D77): the switch for its second
    /// row, the field for the text looked for, what was found, the
    /// switches for the case of letters, whole words and patterns, the
    /// ways to the place before and after, and the button that closes
    /// it; in the second row, the field for the text to put in and the
    /// buttons that put it there.
    fn search_bar(&self) -> Element<'_, Message> {
        let search = &self.search;
        let tally = match search.tally(self.session.document()) {
            Tally::Idle => String::new(),
            Tally::Invalid => fl!("search-invalid-pattern"),
            Tally::Nothing => fl!("search-nothing"),
            Tally::Found(count) => fl!("search-found", count = count),
            Tally::At(place, count) => fl!("search-at", place = place, count = count),
        };
        let has_places = !search.marks().is_empty();
        let when_found = |event: SearchEvent| has_places.then_some(Message::Search(event));
        let rows_arrow = if search.replaces() {
            "pan-down-symbolic"
        } else {
            "pan-end-symbolic"
        };
        let rows = button::icon(icon::from_name(rows_arrow))
            .extra_small()
            .on_press(Message::Search(SearchEvent::ToggleReplaces));
        let query = widget::search_input(fl!("search-placeholder"), search.query())
            .id(query_field())
            .on_input(|query| Message::Search(SearchEvent::Query(query)))
            .on_submit(|_| Message::Search(SearchEvent::Step(Step::Next)))
            .on_tab(Message::Search(SearchEvent::Tab(SearchField::Query)))
            .width(Length::Fill);
        let [case, whole_words, pattern] = match_switches(search.matching(), |switch| {
            Message::Search(SearchEvent::Toggle(switch))
        });
        let previous = button::icon(icon::from_name("go-up-symbolic"))
            .on_press_maybe(when_found(SearchEvent::Step(Step::Previous)));
        let next = button::icon(icon::from_name("go-down-symbolic"))
            .on_press_maybe(when_found(SearchEvent::Step(Step::Next)));
        let close = button::icon(icon::from_name("window-close-symbolic"))
            .on_press(Message::Search(SearchEvent::Close));
        let first = cosmic::iced::widget::row![
            with_tooltip(rows, fl!("search-toggle-replace")),
            query,
            text::body(tally),
            case,
            whole_words,
            pattern,
            with_tooltip(
                previous,
                self.hint(fl!("find-previous"), AppCommand::FindPrevious)
            ),
            with_tooltip(next, self.hint(fl!("find-next"), AppCommand::FindNext)),
            with_tooltip(close, fl!("search-close")),
        ]
        .spacing(SEARCH_BAR_SPACING)
        .align_y(Alignment::Center);
        let mut bar = cosmic::iced::widget::column![first].spacing(SEARCH_BAR_SPACING);
        if search.replaces() {
            let replacement =
                widget::text_input(fl!("search-replacement-placeholder"), search.replacement())
                    .id(replacement_field())
                    .on_input(|text| Message::Search(SearchEvent::Replacement(text)))
                    .on_submit(|_| Message::Search(SearchEvent::Replace))
                    .on_tab(Message::Search(SearchEvent::Tab(SearchField::Replacement)))
                    .width(Length::Fill);
            let one = button::standard(fl!("search-replace"))
                .on_press_maybe(when_found(SearchEvent::Replace));
            let all = button::standard(fl!("search-replace-all"))
                .on_press_maybe(when_found(SearchEvent::ReplaceAll));
            bar = bar.push(
                cosmic::iced::widget::row![replacement, one, all]
                    .spacing(SEARCH_BAR_SPACING)
                    .align_y(Alignment::Center),
            );
        }
        widget::container(bar)
            .padding([SEARCH_BAR_SPACING, 2 * SEARCH_BAR_SPACING])
            .into()
    }

    /// Carries out a key press no widget took: Pothi's shortcuts, and the
    /// arrow keys moving the selection of the quick switcher or of the
    /// vault's search while one shows.
    fn key_pressed(&mut self, event: &keyboard::Event) -> Task<Message> {
        let keyboard::Event::KeyPressed {
            key,
            physical_key,
            modifiers,
            ..
        } = event
        else {
            return Task::none();
        };
        if self.records_a_shortcut() {
            let change = Chord::of_press(key, *physical_key, *modifiers).and_then(|chord| {
                let settings = self.settings.as_mut()?;
                settings.pressed(chord, &self.keymap)
            });
            if let Some(change) = change {
                self.change_config(&change);
            }
            return Task::none();
        }
        if let Some(command) = self.command_of(event) {
            return self.update(self.message_for(command));
        }
        let forward = match key {
            Key::Named(keyboard::key::Named::ArrowDown) => true,
            Key::Named(keyboard::key::Named::ArrowUp) => false,
            // Enter opens the selected line when a press in the dialog
            // took the keyboard from its fields.
            Key::Named(keyboard::key::Named::Enter) if self.vault_search.is_shown() => {
                return self.update(Message::VaultSearch(VaultSearchEvent::Open));
            }
            Key::Named(keyboard::key::Named::Enter) if self.asks_about_a_link() => {
                return self.update(Message::OpenLink(true));
            }
            _ => return Task::none(),
        };
        if self.vault_search.is_shown() {
            if forward {
                self.vault_search.select_next();
            } else {
                self.vault_search.select_previous();
            }
            return self.show_selected_row();
        }
        let count = self.switcher_choices().len();
        if let Some(switcher) = &mut self.switcher {
            if forward {
                switcher.select_next(count);
            } else {
                switcher.select_previous(count);
            }
        }
        Task::none()
    }

    /// Applies what happened to the quick switcher. Events for a switcher
    /// already closed change nothing, but the one that shows it looking
    /// for a command (D93), over no other dialog and with or without a
    /// vault.
    fn follow_switcher(&mut self, event: SwitcherEvent) -> Task<Message> {
        if matches!(event, SwitcherEvent::ShowCommands) {
            if self.dialog().is_some() {
                return Task::none();
            }
            self.switcher = Some(QuickSwitcher::for_commands());
            return text_input::focus(switcher_field());
        }
        let Some(switcher) = &mut self.switcher else {
            return Task::none();
        };
        match event {
            SwitcherEvent::ShowCommands => {}
            SwitcherEvent::Query(query) => switcher.set_query(query),
            SwitcherEvent::Submit => return self.switcher_pick(None),
            SwitcherEvent::Pick(index) => return self.switcher_pick(Some(index)),
            SwitcherEvent::PressedInside => switcher.pressed_inside(),
            SwitcherEvent::Pressed => {
                if switcher.press_landed_outside() {
                    self.switcher = None;
                }
            }
        }
        Task::none()
    }

    /// Applies what happened to the search across the vault (D79), and
    /// starts the reading of the vault it asks for.
    fn vault_search_event(&mut self, event: VaultSearchEvent) -> Task<Message> {
        if matches!(
            event,
            VaultSearchEvent::Query(_)
                | VaultSearchEvent::Toggle(_)
                | VaultSearchEvent::Names(_)
                | VaultSearchEvent::Tags(_)
                | VaultSearchEvent::Folder(_)
        ) {
            // A question or a report about replacing was about the search
            // as it stood.
            self.vault_replace.settle();
        }
        let reading = match event {
            VaultSearchEvent::Show => return self.show_vault_search(false),
            VaultSearchEvent::Replace(event) => return self.vault_replace_event(event),
            VaultSearchEvent::Query(query) => self.vault_search.set_query(query),
            VaultSearchEvent::Toggle(switch) => self.vault_search.toggle(switch),
            VaultSearchEvent::Names(names) => self.vault_search.set_names(names),
            VaultSearchEvent::Tags(tags) => self.vault_search.set_tags(tags),
            VaultSearchEvent::Folder(index) => {
                self.vault_search.choose_folder(self.explorer.tree(), index)
            }
            VaultSearchEvent::Read(ticket, found) => {
                self.vault_search.finished(ticket, found);
                self.vault_replace
                    .found_again(self.vault_search.settled_tally());
                None
            }
            VaultSearchEvent::Press(index) => {
                return match self.vault_search.pressed(index) {
                    Some(place) => self.open_found(place),
                    // The press took the keyboard from the field.
                    None => text_input::focus(vault_query_field()),
                };
            }
            VaultSearchEvent::Previewed(note, text) => {
                self.vault_search.previewed(&note, text.as_deref());
                None
            }
            VaultSearchEvent::Open => {
                return match self.vault_search.place() {
                    Some(place) => self.open_found(place),
                    None => Task::none(),
                };
            }
            VaultSearchEvent::Close => {
                self.close_vault_search();
                None
            }
        };
        self.read_vault(reading)
    }

    /// Closes the vault search's dialog; a question or a report about
    /// replacing goes with it, and a replacement under way goes on.
    fn close_vault_search(&mut self) {
        self.vault_search.hide();
        self.vault_replace.settle();
    }

    /// Carries out what happens to the part of the vault search's dialog
    /// that replaces (D86).
    fn vault_replace_event(&mut self, event: VaultReplaceEvent) -> Task<Message> {
        match event {
            VaultReplaceEvent::Show => return self.show_vault_search(true),
            VaultReplaceEvent::Toggle => self.vault_replace.toggle(),
            VaultReplaceEvent::Template(template) => self.vault_replace.set_template(template),
            VaultReplaceEvent::Ask => self.vault_replace.ask(self.vault_search.settled_tally()),
            VaultReplaceEvent::Answer(true) => return self.replace_in_vault(),
            VaultReplaceEvent::Answer(false) => {
                self.vault_replace.cancel();
            }
            VaultReplaceEvent::Stop => self.vault_replace.stop(),
            VaultReplaceEvent::Done(ticket, on_disk) => {
                if self.vault_replace.finished(ticket, on_disk) {
                    // The notes changed: the tree's marks, the index and
                    // what the search lists follow.
                    return self.files_changed();
                }
            }
        }
        Task::none()
    }

    /// Starts the replacement the user agreed to (D86): the open note
    /// changes in the editor, as one step to undo, and every other note
    /// the search reads is rewritten off the UI thread, which ends with
    /// [`VaultReplaceEvent::Done`].
    fn replace_in_vault(&mut self) -> Task<Message> {
        let Some(vault) = self.vault.clone() else {
            return Task::none();
        };
        let open = self
            .session
            .note()
            .map(|note| (note, self.session.document()));
        let Some((replacing, edit)) = self
            .vault_replace
            .begin(self.vault_search.looked_for(), open)
        else {
            return Task::none();
        };
        if let Some(edit) = edit {
            self.edit(edit);
        }
        let tree = self.explorer.tree().clone();
        let index = Arc::clone(&self.index);
        let rewriting = in_background(move || {
            let on_disk = replacing.carried_out(&vault, &tree, &index);
            replace_event(VaultReplaceEvent::Done(replacing.run.ticket, on_disk))
        });
        Task::batch([self.finish(None), rewriting])
    }

    /// Shows the dialog that searches the vault, its field focused with
    /// its text selected, over no other dialog; `replaces` says whether
    /// it opens with the part that replaces (D86). What was typed last is
    /// looked for again, since the notes may have changed. Without a
    /// vault there are no notes to search.
    fn show_vault_search(&mut self, replaces: bool) -> Task<Message> {
        if self.vault.is_none() || self.dialog().is_some() {
            return Task::none();
        }
        self.vault_replace.set_shown(replaces);
        let reading = self.vault_search.show();
        Task::batch([
            self.read_vault(reading),
            text_input::focus(vault_query_field())
                .chain(text_input::select_all(vault_query_field())),
        ])
    }

    /// Carries out a reading of the vault's notes off the UI thread, the
    /// open note read as the editor holds it; with no reading there is
    /// nothing to start. What it finds arrives as
    /// [`VaultSearchEvent::Read`].
    fn read_vault(&self, reading: Option<vault_search::Reading>) -> Task<Message> {
        let (Some(vault), Some(reading)) = (self.vault.clone(), reading) else {
            return Task::none();
        };
        let tree = self.explorer.tree().clone();
        let index = Arc::clone(&self.index);
        let open = self
            .session
            .note()
            .map(|note| (note.clone(), self.session.document().text()));
        in_background(move || {
            let open = open.as_ref().map(|(note, text)| (note, text.as_str()));
            let found = reading.carried_out(&vault, &tree, &index, open);
            Message::VaultSearch(VaultSearchEvent::Read(reading.run.ticket, found))
        })
    }

    /// Reads the vault again for the search its dialog shows, after the
    /// vault's files changed, or its index when the search goes by tags.
    fn search_vault_again(&mut self) -> Task<Message> {
        if !self.vault_search.is_shown() {
            return Task::none();
        }
        let reading = self.vault_search.read_again();
        self.read_vault(reading)
    }

    /// Hands the search's dialog the note of its selected line, when it
    /// waits for one: the open note as the editor holds it, any other
    /// read off the UI thread, arriving as
    /// [`VaultSearchEvent::Previewed`].
    fn read_preview(&mut self) -> Task<Message> {
        if !self.vault_search.is_shown() {
            return Task::none();
        }
        let (Some(vault), Some(note)) = (self.vault.clone(), self.vault_search.preview_wanted())
        else {
            return Task::none();
        };
        if self.session.note() == Some(&note) {
            let text = self.session.document().text();
            self.vault_search.previewed(&note, Some(&text));
            return Task::none();
        }
        in_background(move || {
            let text = vault.read(&note).ok().map(|note| note.text);
            Message::VaultSearch(VaultSearchEvent::Previewed(note, text))
        })
    }

    /// Scrolls the list of lines found to the selected one, after the
    /// keyboard moved the selection.
    fn show_selected_row(&self) -> Task<Message> {
        let row = u16::try_from(self.vault_search.first_row_to_show()).unwrap_or(u16::MAX);
        scrollable::scroll_to(
            vault_results(),
            scrollable::AbsoluteOffset {
                x: None,
                y: Some(ROW_HEIGHT * f32::from(row)),
            },
        )
    }

    /// Closes the search's dialog and takes the editor to `place`, the
    /// run of a line it found.
    fn open_found(&mut self, place: SpotInNote) -> Task<Message> {
        self.close_vault_search();
        self.show_spot(place)
    }

    /// Takes the editor to `place`: at once in the open note, and in any
    /// other once it has opened.
    fn show_spot(&mut self, place: SpotInNote) -> Task<Message> {
        if self.session.note() == Some(&place.note) {
            self.go_to_spot(&place.spot);
            return Task::none();
        }
        let note = place.note.clone();
        self.awaited_spot = Some(AwaitedSpot::new(place, self.session.document().id()));
        self.go_to(Destination::Note(note))
    }

    /// Puts the caret or the selection on `spot` of the open note and
    /// asks the editor to bring it into view and take the keyboard. A
    /// heading the note does not have changes nothing.
    fn go_to_spot(&mut self, spot: &NoteSpot) {
        let Some(shown) = spot.shown_in(self.session.document()) else {
            return;
        };
        for action in shown.actions {
            self.edit(action);
        }
        self.reveal = Some(shown.reveal);
    }

    /// Takes the editor to the spot that waits for its note, once the
    /// note shows, and gives the spot up when the note will not come.
    fn arrive_at_spot(&mut self) {
        let Some(awaited) = &self.awaited_spot else {
            return;
        };
        let wait = awaited.wait(
            self.session.note(),
            self.session.document().id(),
            self.session.is_going_elsewhere(),
        );
        if wait == Wait::Going {
            return;
        }
        if let Some(awaited) = self.awaited_spot.take()
            && wait == Wait::Arrived
        {
            self.go_to_spot(&awaited.place.spot);
        }
    }

    /// The dialog that searches the vault's notes (D79): the text with
    /// its switches, the folder and the names that say which notes are
    /// read, the lines found, and the selected line's note under them.
    /// The fields of the vault search's dialog: the text looked for with
    /// its switches, which notes are read, and the part that replaces
    /// (D86) while it shows: the text to put in and its button, then the
    /// question, the replacement under way or its report.
    fn vault_search_fields(&self) -> Element<'_, Message> {
        let search = &self.vault_search;
        let replace = &self.vault_replace;
        let tree = self.explorer.tree();
        let rows_arrow = if replace.is_shown() {
            "pan-down-symbolic"
        } else {
            "pan-end-symbolic"
        };
        let rows = button::icon(icon::from_name(rows_arrow))
            .extra_small()
            .on_press(replace_event(VaultReplaceEvent::Toggle));
        let query = widget::search_input(fl!("vault-search-placeholder"), search.query())
            .id(vault_query_field())
            .on_input(|query| Message::VaultSearch(VaultSearchEvent::Query(query)))
            .on_submit(|_| Message::VaultSearch(VaultSearchEvent::Open))
            .width(Length::Fill);
        let switches = match_switches(search.matching(), |switch| {
            Message::VaultSearch(VaultSearchEvent::Toggle(switch))
        });
        let first = cosmic::iced::widget::Row::with_children(
            [Element::from(rows), Element::from(query)]
                .into_iter()
                .chain(switches),
        )
        .spacing(SEARCH_BAR_SPACING)
        .align_y(Alignment::Center);
        let folders: Vec<String> = VaultSearch::folder_choices(tree)
            .iter()
            .map(|folder| {
                folder.as_ref().map_or_else(
                    || fl!("vault-search-everywhere"),
                    |folder| folder.as_str().to_owned(),
                )
            })
            .collect();
        let folder = widget::dropdown(folders, search.folder_index(tree), |index| {
            Message::VaultSearch(VaultSearchEvent::Folder(index))
        });
        let names = text_input(fl!("vault-search-names"), search.names())
            .on_input(|names| Message::VaultSearch(VaultSearchEvent::Names(names)))
            .on_submit(|_| Message::VaultSearch(VaultSearchEvent::Open))
            .width(Length::Fill);
        let tags = text_input(fl!("vault-search-tags"), search.tags())
            .on_input(|tags| Message::VaultSearch(VaultSearchEvent::Tags(tags)))
            .on_submit(|_| Message::VaultSearch(VaultSearchEvent::Open))
            .width(Length::Fill);
        let filters = cosmic::iced::widget::row![folder, names, tags]
            .spacing(2 * SEARCH_BAR_SPACING)
            .align_y(Alignment::Center);
        let mut fields =
            cosmic::iced::widget::column![first, filters].spacing(2 * SEARCH_BAR_SPACING);
        if replace.is_shown() {
            let template = text_input(fl!("search-replacement-placeholder"), replace.template())
                .id(vault_template_field())
                .on_input(|template| replace_event(VaultReplaceEvent::Template(template)))
                .on_submit(|_| replace_event(VaultReplaceEvent::Ask))
                .width(Length::Fill);
            let all = button::standard(fl!("search-replace-all")).on_press_maybe(
                replace
                    .can_ask(search.settled_tally())
                    .then(|| replace_event(VaultReplaceEvent::Ask)),
            );
            fields = fields.push(
                cosmic::iced::widget::row![template, all]
                    .spacing(SEARCH_BAR_SPACING)
                    .align_y(Alignment::Center),
            );
            fields = fields.push_maybe(vault_replace_stage(replace.stage()));
        }
        fields.into()
    }

    fn vault_search_dialog(&self) -> Element<'_, Message> {
        let search = &self.vault_search;
        let event = |event: VaultSearchEvent| Message::VaultSearch(event);
        let fields = self.vault_search_fields();
        let selected = search.selected();
        let rows = cosmic::iced::widget::Column::with_children(
            search
                .lines()
                .iter()
                .enumerate()
                .map(|(index, found)| found_row(index, found, Some(index) == selected)),
        )
        // Room for the scroll bar beside the rows.
        .padding([0, 3 * SEARCH_BAR_SPACING, 0, 0]);
        let list = widget::container(
            widget::scrollable(rows)
                .id(vault_results())
                .width(Length::Fill),
        )
        .height(Length::FillPortion(1));
        let preview: Element<'_, Message> = match search.preview() {
            Some(preview) => live_preview(&preview.document)
                .marks(&preview.marks)
                .reveal(Some(preview.reveal))
                .text_size(f32::from(self.config.editor.text_size().0))
                // The keyboard stays with the dialog's fields.
                .covered(true)
                .into(),
            None => cosmic::iced::widget::space().into(),
        };
        let previewed = search
            .picked()
            .map_or_else(String::new, |found| found.note.as_str().to_owned());
        let preview = widget::container(preview)
            .class(cosmic::theme::Container::Card)
            .width(Length::Fill)
            .height(Length::FillPortion(1));
        let controls = cosmic::iced::widget::column![
            fields,
            text::caption(vault_tally_text(search.tally(), search.unread())),
            list,
            text::caption(previewed),
            preview,
        ]
        .spacing(2 * SEARCH_BAR_SPACING);
        widget::dialog()
            .title(fl!("vault-search-title"))
            .control(controls)
            .secondary_action(button::text(fl!("close")).on_press(event(VaultSearchEvent::Close)))
            .primary_action(
                button::suggested(fl!("vault-search-open"))
                    .on_press_maybe(selected.map(|_| event(VaultSearchEvent::Open))),
            )
            .width(Length::Fill)
            .max_width(VAULT_SEARCH_WIDTH)
            .height(Length::Fill)
            .max_height(VAULT_SEARCH_HEIGHT)
            .into()
    }

    /// Whether the quick switcher is the dialog showing: a question or the
    /// file dialog shows over it.
    fn shows_switcher(&self) -> bool {
        self.switcher.is_some() && self.session.prompt().is_none() && self.form.is_none()
    }

    fn open_switcher(&mut self) -> Task<Message> {
        if self.vault.is_none() || self.dialog().is_some() {
            return Task::none();
        }
        self.switcher = Some(QuickSwitcher::default());
        text_input::focus(switcher_field())
    }

    /// The quick switcher's choices, for what is typed in it; none while it
    /// is hidden.
    fn switcher_choices(&self) -> Vec<Choice> {
        let Some(switcher) = &self.switcher else {
            return Vec::new();
        };
        if switcher.finds_templates() {
            return switcher.template_choices(self.scope(), &self.index, &self.config.templates);
        }
        let here = self.explorer.working_folder(self.session.note());
        let plugin_commands = self.plugins.commands();
        let (scope, here) = (self.scope(), here.as_ref());
        switcher.choices(scope, &self.index, here, &self.commands, &plugin_commands)
    }

    /// The notes a lookup chooses from: the vault's listing, with the notes
    /// opened in this session and the open note.
    fn scope(&self) -> Scope<'_> {
        Scope {
            tree: self.explorer.tree(),
            recent: self.session.recent_notes(),
            open: self.session.note(),
        }
    }

    /// Closes the quick switcher and goes to its choice at `index`, or at
    /// the selection when `None`. With no such choice it stays open.
    fn switcher_pick(&mut self, index: Option<usize>) -> Task<Message> {
        let choices = self.switcher_choices();
        let Some(switcher) = self.switcher.take() else {
            return Task::none();
        };
        let index = index.or_else(|| switcher.selected(choices.len()));
        if let Some(choice) = index.and_then(|index| choices.into_iter().nth(index)) {
            match choice {
                Choice::Place { destination, .. } => self.go_to(destination),
                Choice::Command(command) => self.update(Message::Window(WindowEvent::Run(command))),
                Choice::Template(note) => self.read_template(note),
                Choice::PluginCommand(command) => {
                    self.call_plugin(&command.plugin, Gesture::Run(command.id))
                }
            }
        } else {
            self.switcher = Some(switcher);
            Task::none()
        }
    }

    /// What one of the switcher's choices shows: a note's name over its
    /// folder, or the alias it was found by over its note; the note a
    /// name would create; a command's name over its first shortcut.
    fn choice_lines<'a>(&self, choice: Choice) -> Vec<Element<'a, Message>> {
        match choice {
            Choice::Place {
                destination: Destination::Note(note),
                alias: Some(alias),
            } => vec![
                text::body(alias).into(),
                text::caption(without_md(note.as_str()).to_owned()).into(),
            ],
            Choice::Place {
                destination: Destination::Note(note),
                alias: None,
            }
            | Choice::Template(note) => std::iter::once(text::body(note.stem().to_owned()).into())
                .chain(
                    note.parent()
                        .map(|folder| text::caption(folder.as_str().to_owned()).into()),
                )
                .collect(),
            Choice::Place {
                destination: Destination::NewNote { name, .. },
                ..
            } => vec![text::body(fl!("switcher-create", name = name)).into()],
            Choice::PluginCommand(command) => vec![
                text::body(command.name).into(),
                text::caption(command.plugin.to_string()).into(),
            ],
            Choice::Command(command) => {
                let chords = self.keymap.chords(command.id());
                std::iter::once(text::body(command_names::name(command)).into())
                    .chain(
                        chords
                            .first()
                            .map(|chord| text::caption(chord.to_string()).into()),
                    )
                    .collect()
            }
        }
    }

    /// The quick switcher: a field for a few letters of a note's name, or
    /// of a command's after a `>` (D93), and what they match, the selected
    /// choice marked.
    fn switcher_dialog<'a>(&'a self, switcher: &'a QuickSwitcher) -> Element<'a, Message> {
        let choices = self.switcher_choices();
        let selected = switcher.selected(choices.len());
        let field = text_input(fl!("switcher-placeholder"), switcher.query())
            .id(switcher_field())
            .on_input(|query| Message::Switcher(SwitcherEvent::Query(query)))
            .on_submit(|_| Message::Switcher(SwitcherEvent::Submit));
        let list: Element<'a, Message> = if choices.is_empty() {
            text::body(if switcher.finds_templates() {
                let folder = self.config.templates.folder().0;
                fl!("switcher-no-template", folder = folder)
            } else if switcher.finds_commands() {
                fl!("switcher-no-command")
            } else {
                fl!("switcher-none")
            })
            .into()
        } else {
            let mut list = list::list_column();
            for (index, choice) in choices.into_iter().enumerate() {
                let lines = self.choice_lines(choice);
                list = list.add(
                    list::button(cosmic::iced::widget::Column::with_children(lines).spacing(2))
                        .selected(Some(index) == selected)
                        .on_press(Message::Switcher(SwitcherEvent::Pick(index))),
                );
            }
            list.into()
        };
        let dialog =
            widget::dialog().control(cosmic::iced::widget::column![field, list].spacing(12));
        press_sensor(dialog, Message::Switcher(SwitcherEvent::PressedInside)).into()
    }

    /// Lists and indexes the vault again in the background, as two jobs so
    /// the tree updates without waiting for every note to be read. Each
    /// job runs one at a time: asked for while it runs, it runs once more
    /// when it ends, so files changing fast (an import, a sync) never pile
    /// scans up. The listing arrives as [`Message::Scanned`] and the index
    /// as [`Message::Indexed`].
    fn rescan(&mut self) -> Task<Message> {
        if self.vault.is_none() {
            return Task::none();
        }
        let listing = self.explorer.request_scan();
        let index = self.indexing.request();
        Task::batch([
            self.list_in_background(listing),
            self.index_in_background(index),
        ])
    }

    /// Lists the vault off the UI thread for the scan `ticket` names; with
    /// no ticket there is no scan to start.
    fn list_in_background(&self, ticket: Option<FlightTicket>) -> Task<Message> {
        let (Some(vault), Some(ticket)) = (self.vault.clone(), ticket) else {
            return Task::none();
        };
        in_background(move || {
            Message::Scanned(ticket, listed(&vault).map_err(|error| error.to_string()))
        })
    }

    /// Reads the vault's index off the UI thread for the run `ticket`
    /// names, sharing with the index held whatever did not change; with no
    /// ticket there is no run to start.
    fn index_in_background(&self, ticket: Option<FlightTicket>) -> Task<Message> {
        let (Some(vault), Some(ticket)) = (self.vault.clone(), ticket) else {
            return Task::none();
        };
        let previous = Arc::clone(&self.index);
        in_background(move || {
            let index = vault.scan().ok().map(|tree| {
                let started = Instant::now();
                let index = Arc::new(Index::read(&vault, &tree, &previous));
                tracing::debug!(
                    target: "pothi::app",
                    entries = tree.entries().len(),
                    took = ?started.elapsed(),
                    "indexed the vault"
                );
                index
            });
            Message::Indexed(ticket, index)
        })
    }

    /// Shows `form` with its name field focused and selected, so typing
    /// replaces the name. Without a vault there is nowhere for files to go.
    fn open_form(&mut self, form: FileForm) -> Task<Message> {
        if self.vault.is_none() {
            return Task::none();
        }
        self.form = Some(form);
        Task::batch([
            text_input::focus(name_field()),
            text_input::select_all(name_field()),
        ])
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

/// Asks the desktop portal for a folder, in a chooser titled `title`; the
/// answer arrives as the message `chosen` makes of it, `None` when the user
/// cancelled. Pothi's memory is open to the portal for as long as the
/// chooser shows (`private_memory`).
fn choose_folder(title: String, chosen: fn(Option<PathBuf>) -> Message) -> Task<Message> {
    choose(title, Wanted::Folder, move |folders| {
        chosen(folders.into_iter().next())
    })
}

/// What the desktop's chooser is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wanted {
    /// One folder.
    Folder,
    /// Any number of files.
    Files,
}

/// Asks the desktop's chooser, titled `title`, for what is `wanted`;
/// `chosen` makes the message from the paths picked, none when the user
/// chose nothing. Pothi's memory is open to the portal for as long as the
/// chooser shows (`private_memory`).
fn choose(
    title: String,
    wanted: Wanted,
    chosen: impl FnOnce(Vec<PathBuf>) -> Message + Send + 'static,
) -> Task<Message> {
    cosmic::task::future(async move {
        let _portal = private_memory::open_for_portal();
        let dialog = cosmic::dialog::file_chooser::open::Dialog::new().title(title);
        let urls = match wanted {
            Wanted::Folder => dialog
                .open_folder()
                .await
                .map(|response| vec![response.url().clone()]),
            Wanted::Files => dialog
                .open_files()
                .await
                .map(|response| response.urls().to_vec()),
        };
        chosen(
            urls.unwrap_or_default()
                .iter()
                .filter_map(|url| url.to_file_path().ok())
                .collect(),
        )
    })
}

/// Copies what `import` holds off the UI thread, as the run `run` names:
/// how far it is arrives as [`ImportEvent::Progress`] and its end as
/// [`ImportEvent::Finished`].
fn import_in_background(import: Import, run: Run) -> Task<Message> {
    cosmic::iced::runtime::task::blocking(move |mut sender| {
        let report = import_flow::copy(import, &run.stop, |so_far| {
            // A count that finds the channel full is dropped: a newer one
            // follows.
            let progress = ImportEvent::Progress(run.ticket, so_far);
            sender.try_send(Message::Import(progress)).ok();
        });
        // The end must arrive, so it waits for room in the channel. The
        // receiver is gone only when Pothi is closing.
        let end = Message::Import(ImportEvent::Finished(run.ticket, report));
        cosmic::iced::futures::executor::block_on(sender.send(end)).ok();
    })
    .map(cosmic::Action::App)
}

/// Writes what `export` holds off the UI thread, as the run `run` names
/// (D75): how far it is arrives as [`ExportEvent::Progress`] and its end
/// as [`ExportEvent::Finished`].
fn export_in_background(export: Export, run: Run) -> Task<Message> {
    cosmic::iced::runtime::task::blocking(move |mut sender| {
        let report = export_flow::write(export, &run.stop, |so_far| {
            let progress = ExportEvent::Progress(run.ticket, so_far);
            sender.try_send(Message::Export(progress)).ok();
        });
        // The end must arrive, so it waits for room in the channel.
        let end = Message::Export(ExportEvent::Finished(run.ticket, report));
        cosmic::iced::futures::executor::block_on(sender.send(end)).ok();
    })
    .map(cosmic::Action::App)
}

/// Reads the copies `check` holds back off the UI thread, as the run `run`
/// names (D74): how far it is arrives as [`ImportEvent::CheckProgress`]
/// and its end as [`ImportEvent::Checked`].
fn check_in_background(check: CopyCheck, run: Run) -> Task<Message> {
    cosmic::iced::runtime::task::blocking(move |mut sender| {
        let found = import_flow::check(check, &run.stop, |so_far| {
            let progress = ImportEvent::CheckProgress(run.ticket, so_far);
            sender.try_send(Message::Import(progress)).ok();
        });
        // The end must arrive, so it waits for room in the channel.
        let end = Message::Import(ImportEvent::Checked(run.ticket, found));
        cosmic::iced::futures::executor::block_on(sender.send(end)).ok();
    })
    .map(cosmic::Action::App)
}

/// The dialog that asks whether to open the web page or mail address a
/// click asked for (D82): the site it leads to, the address itself, and
/// the two answers.
fn link_question_dialog<'a>(question: &LinkQuestion) -> Element<'a, Message> {
    let site = question
        .site()
        .map(|site| text::body(fl!("link-question-site", site = site)));
    let address = text::monotext(question.shown())
        .wrapping(cosmic::iced::widget::text::Wrapping::WordOrGlyph);
    let facts = cosmic::iced::widget::column![]
        .push_maybe(site)
        .push(address)
        .spacing(4);
    widget::dialog()
        .title(fl!("link-question-title"))
        .body(fl!("link-question-body"))
        .control(facts)
        .primary_action(
            button::suggested(fl!("link-question-open")).on_press(Message::OpenLink(true)),
        )
        .secondary_action(button::standard(fl!("cancel")).on_press(Message::OpenLink(false)))
        .into()
}

/// Records that the vault and note open could not be written to the state
/// file (D49). Losing the place costs a click at the next start, so the
/// log is told and the user is not interrupted.
fn log_place_not_kept(error: &str) {
    tracing::warn!(target: "pothi::app", %error, "the vault and note open couldn't be remembered");
}

/// Asks the desktop to open `address`, a web page or a mail address a
/// note links to, in the program it has for it (the `OpenURI` portal);
/// the answer arrives as [`Message::DesktopAnswered`]. Nothing leaves the
/// computer by Pothi's own doing: the browser or the mail program does
/// the rest. The address goes into no log record, being a note's text.
fn open_address(address: &WebAddress) -> Task<Message> {
    let uri = ashpd::Uri::parse(address.as_str());
    cosmic::task::future(async move {
        let opened = match uri {
            Ok(uri) => {
                let _portal = private_memory::open_for_portal();
                OpenFileRequest::default()
                    .send_uri(&uri)
                    .await
                    .map(drop)
                    .map_err(|error| error.to_string())
            }
            Err(error) => Err(error.to_string()),
        };
        Message::DesktopAnswered(
            opened.map_err(|reason| fl!("open-address-failed", reason = reason)),
        )
    })
}

/// Asks the desktop to show `path` selected in its folder, in the file
/// manager (the `OpenURI` portal's `OpenDirectory`, which reveals and never
/// runs it); the answer arrives as [`Message::DesktopAnswered`]. Only a
/// plain note or folder is handed over, opened read-only for the handle
/// the portal takes: a link could lead out of the vault, and opening a pipe
/// would wait for a writer.
fn show_in_folder(path: PathBuf) -> Task<Message> {
    cosmic::task::future(async move {
        let shown = match std::fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_file() || meta.is_dir() => match std::fs::File::open(&path) {
                Ok(file) => {
                    let _portal = private_memory::open_for_portal();
                    OpenDirectoryRequest::default()
                        .send(&file)
                        .await
                        .map(drop)
                        .map_err(|error| error.to_string())
                }
                Err(error) => Err(error.to_string()),
            },
            Ok(_) => Err(fl!("not-a-note-or-folder")),
            Err(error) => Err(error.to_string()),
        };
        Message::DesktopAnswered(
            shown.map_err(|reason| fl!("show-in-folder-failed", reason = reason)),
        )
    })
}

/// Watches `vault` for changes other programs make, as messages: one
/// [`Message::FilesChanged`] per burst, or one [`Message::WatchFailed`] when
/// the watch cannot start. The watch lasts as long as the stream, so it
/// ends when the subscription for this vault does.
fn watch_changes(vault: &Vault) -> impl Stream<Item = Message> + use<> {
    let vault = vault.clone();
    stream::channel(1, async move |mut output: mpsc::Sender<Message>| {
        // A full channel already holds a signal for the next update, so a
        // signal that finds it full is dropped: bursts coalesce.
        let (mut signal, mut signals) = mpsc::channel(1);
        let watch = vault.watch(WATCH_WINDOW, move || {
            let _ = signal.try_send(());
        });
        match watch {
            Ok(_watch) => {
                while signals.next().await.is_some() {
                    if output.send(Message::FilesChanged).await.is_err() {
                        break;
                    }
                }
            }
            Err(error) => {
                let _ = output.send(Message::WatchFailed(error.to_string())).await;
            }
        }
    })
}

/// Opens and lists `folder` as the vault off the UI thread, so a large
/// vault never freezes the window, and finds `note` (a file the command line
/// named) in it. The result arrives as [`Message::VaultOpened`].
fn open_in_background(folder: PathBuf, ticket: Ticket, note: Option<PathBuf>) -> Task<Message> {
    in_background(move || {
        if Vault::is_encrypted_at(&folder) {
            return Message::VaultOpened(ticket, Opening::Locked(folder));
        }
        let opening = match Vault::open(&folder).and_then(|vault| opened(vault, None)) {
            Ok(mut opened) => {
                opened.note = note.and_then(|path| opened.vault.locate(&path));
                Opening::Opened(opened)
            }
            Err(error) => Opening::Failed(error.to_string()),
        };
        Message::VaultOpened(ticket, opening)
    })
}

/// What the user is told when an encrypted vault could not be made or
/// opened. A folder that already holds something comes with the way out:
/// a new folder, and an import for notes kept elsewhere.
fn shown_failure(error: &VaultError) -> String {
    match error {
        VaultError::NotEmpty(folder) => fl!("new-vault-folder-taken", folder = folder.as_str()),
        other => other.to_string(),
    }
}

/// Opens the encrypted vault at `folder` off the UI thread with what the
/// user typed in the password dialog: unlocking, recovering or making it.
/// A password costs about a second by design. A password or recovery key
/// that is not the vault's is told apart, so the dialog asks again. The
/// result arrives as [`Message::VaultOpened`].
fn open_with_password(
    folder: PathBuf,
    ticket: Ticket,
    submission: Submission,
    stretching: Stretching,
) -> Task<Message> {
    in_background(move || {
        let opening = match submission
            .open(&folder, stretching)
            .and_then(|(vault, recovery_key)| opened(vault, recovery_key))
        {
            Ok(opened) => Opening::Opened(opened),
            Err(error) if error.is_wrong_password() || error.is_wrong_recovery_key() => {
                Opening::Refused
            }
            Err(error) => Opening::Failed(shown_failure(&error)),
        };
        Message::VaultOpened(ticket, opening)
    })
}

/// `vault` with its listing, as the app takes a vault in.
fn opened(vault: Vault, recovery_key: Option<SecretText>) -> Result<OpenedVault, VaultError> {
    let tree = listed(&vault)?;
    Ok(OpenedVault {
        vault,
        tree,
        note: None,
        recovery_key,
    })
}

/// The vault's listing, with how long it took in the diagnostic log, so a
/// slow vault shows where its time goes.
fn listed(vault: &Vault) -> Result<Tree, VaultError> {
    let started = Instant::now();
    let tree = vault.scan()?;
    tracing::debug!(
        target: "pothi::app",
        entries = tree.entries().len(),
        took = ?started.elapsed(),
        "listed the vault"
    );
    Ok(tree)
}

/// What restoring a version changes, line by line (D53): lines it removes
/// marked `-` on the theme's destructive colour, lines it brings back
/// marked `+` on its success colour, and unchanged runs as counts.
fn comparison_rows(comparison: &Comparison) -> Element<'_, Message> {
    let mut rows = cosmic::iced::widget::Column::new().spacing(2);
    for row in &comparison.rows {
        rows = rows.push(match row {
            Row::Same(line) => diff_line("  ", line, None),
            Row::Removed(line) => diff_line(
                "- ",
                line,
                Some(cosmic::cosmic_theme::Theme::destructive_color),
            ),
            Row::Added(line) => {
                diff_line("+ ", line, Some(cosmic::cosmic_theme::Theme::success_color))
            }
            Row::Unchanged(count) => {
                let count = *count;
                text::caption(fl!("unchanged-lines", count = count)).into()
            }
        });
    }
    if comparison.rows_left_out > 0 {
        rows = rows.push(text::caption(fl!(
            "rows-left-out",
            count = comparison.rows_left_out
        )));
    }
    rows.into()
}

/// One line of a comparison in the editor's monospace font, after its
/// `mark`, on a faint ground of the `tint` colour when it changes.
fn diff_line<'a>(
    mark: &str,
    line: &str,
    tint: Option<fn(&cosmic::cosmic_theme::Theme) -> cosmic::cosmic_theme::palette::Srgba>,
) -> Element<'a, Message> {
    let content = text::monotext(format!("{mark}{line}"));
    let Some(tint) = tint else {
        return content.into();
    };
    widget::container(content)
        .width(Length::Fill)
        .class(cosmic::theme::Container::custom(move |theme| {
            cosmic::iced::widget::container::Style {
                background: Some(Background::Color(
                    tint(theme.cosmic()).with_alpha(0.2).into(),
                )),
                ..Default::default()
            }
        }))
        .into()
}

/// `line` with `caption`, when there is one, as a smaller line under it,
/// `spacing` apart.
fn captioned<'a>(
    line: Element<'a, Message>,
    caption: Option<&String>,
    spacing: u16,
) -> Element<'a, Message> {
    let mut lines = vec![line];
    if let Some(caption) = caption {
        lines.push(text::caption(caption.clone()).into());
    }
    cosmic::iced::widget::Column::with_children(lines)
        .spacing(spacing)
        .into()
}

/// A section of the Context panel: a header with `title` whose press
/// publishes `toggle`, and under it, while the section `is_open`, what
/// `content` builds.
fn folding_section<'a>(
    is_open: bool,
    toggle: Message,
    title: String,
    content: impl FnOnce() -> Element<'a, Message>,
) -> Element<'a, Message> {
    let arrow = if is_open {
        "go-down-symbolic"
    } else {
        "go-next-symbolic"
    };
    let header = button::icon(icon::from_name(arrow))
        .label(title)
        .on_press(toggle);
    let mut view = cosmic::iced::widget::column![header].spacing(8);
    if is_open {
        view = view.push(content());
    }
    view.into()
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

/// The switches beside a search's field (D77), each standing out while
/// `matching` has it: the case of letters, whole words, a regular
/// expression. `on_toggle` gives what a press on one publishes.
fn match_switches<'a>(
    matching: Matching,
    on_toggle: fn(MatchSwitch) -> Message,
) -> [Element<'a, Message>; 3] {
    let switch = |switch: MatchSwitch, mark: String, hint: String| {
        let button = match_switch(mark, matching.has(switch)).on_press(on_toggle(switch));
        with_tooltip(button, hint)
    };
    [
        switch(
            MatchSwitch::Case,
            fl!("search-case-mark"),
            fl!("search-match-case"),
        ),
        switch(
            MatchSwitch::WholeWords,
            fl!("search-words-mark"),
            fl!("search-whole-words"),
        ),
        switch(
            MatchSwitch::Pattern,
            fl!("search-pattern-mark"),
            fl!("search-pattern"),
        ),
    ]
}

/// A switch beside a search's field: `mark` on a button that stands out
/// while the switch `is_on`. The caller says what a press publishes.
fn match_switch<'a>(mark: String, is_on: bool) -> widget::Button<'a, Message> {
    let class = if is_on {
        cosmic::theme::Button::Suggested
    } else {
        cosmic::theme::Button::Text
    };
    button::custom(text::body(mark))
        .padding([4, 8])
        .class(class)
}

/// An icon button with its label shown on hover.
fn with_tooltip<'a>(
    content: impl Into<Element<'a, Message>>,
    label: String,
) -> Element<'a, Message> {
    widget::tooltip(content, widget::text(label), tooltip::Position::Bottom).into()
}

/// The Context panel's icon (D40): a window with its right-hand panel
/// filled. Pothi's own, since the COSMIC icon theme has no such icon;
/// marked symbolic so it takes the theme's colours.
const CONTEXT_PANEL_ICON: &[u8] = include_bytes!("../resources/icons/context-panel-symbolic.svg");

/// The icon of the file tree's button that closes every folder: two
/// arrows closing on a line. Pothi's own, since the COSMIC icon theme has
/// no such icon; marked symbolic so it takes the theme's colours.
const COLLAPSE_ALL_ICON: &[u8] = include_bytes!("../resources/icons/collapse-all-symbolic.svg");

/// How wide the file tree is, in pixels: libcosmic's navigation bar at
/// its widest.
const TREE_WIDTH: f32 = 280.0;

/// How wide and tall the mark before a file tree row's name is, in pixels.
const MARK_SIZE: u16 = 16;

/// A name kept to one line, ending in an ellipsis where it is cut.
const ONE_LINE: Ellipsize = Ellipsize::End(EllipsizeHeightLimit::Lines(1));

/// How long the pointer rests on a file tree's row before the entry's
/// path shows, so a pointer passing over the rows opens nothing.
const ROW_TOOLTIP_DELAY: Duration = Duration::from_millis(700);

/// How a folder or file outside the vault is named to the user: by its
/// last part, and by its whole path where it has none (the root folder).
fn shown_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// How far each level of folders indents the file tree's rows, as in
/// libcosmic's navigation bar.
const INDENT: f32 = 16.0;

/// The height of a row in the file tree, as in libcosmic's navigation bar.
const ROW_HEIGHT: f32 = 32.0;

/// `entries` as the toolkit's menu items.
fn menu_items<A: menu::Action>(entries: Vec<MenuEntry<A>>) -> Vec<menu::Item<A, String>> {
    entries
        .into_iter()
        .map(|entry| match entry {
            MenuEntry::Command {
                label,
                command,
                state,
            } => match state {
                EntryState::Enabled => menu::Item::Button(label, None, command),
                EntryState::Disabled => menu::Item::ButtonDisabled(label, None, command),
                EntryState::Ticked(is_ticked) => {
                    menu::Item::CheckBox(label, None, is_ticked, command)
                }
            },
            MenuEntry::Group { label, entries } => menu::Item::Folder(label, menu_items(entries)),
            MenuEntry::Divider => menu::Item::Divider,
        })
        .collect()
}

/// What Pothi is (D72): its version, its license and, when known, where
/// the user's settings live.
fn about_dialog<'a>(config_file: Option<&Path>) -> Element<'a, Message> {
    let config =
        config_file.map(|path| text::body(fl!("about-config", path = path.display().to_string())));
    let facts = cosmic::iced::widget::column![
        text::body(fl!("about-version", version = env!("CARGO_PKG_VERSION"))),
        text::body(fl!("about-license", license = env!("CARGO_PKG_LICENSE"))),
    ]
    .push_maybe(config)
    .spacing(4);
    widget::dialog()
        .title(fl!("about"))
        .body(fl!("about-body"))
        .control(facts)
        .primary_action(
            button::standard(fl!("close")).on_press(Message::Window(WindowEvent::ShowAbout(false))),
        )
        .into()
}

/// The choices in the menu of an entry of `kind` in the file tree. An
/// encrypted vault's entries lie on disk under random names, so their menu
/// leaves out the choices that lead to the file itself.
fn entry_menu(kind: EntryKind, is_encrypted: bool) -> Vec<menu::Tree<cosmic::Action<Message>>> {
    let mut items = Vec::new();
    if kind == EntryKind::Folder {
        items.push(menu::Item::Button(
            fl!("new-note"),
            None,
            EntryAction::NewNote,
        ));
        items.push(menu::Item::Button(
            fl!("new-folder"),
            None,
            EntryAction::NewFolder,
        ));
        items.push(menu::Item::Button(
            fl!("import-files"),
            None,
            EntryAction::ImportFiles,
        ));
        items.push(menu::Item::Button(
            fl!("import-folder"),
            None,
            EntryAction::ImportFolder,
        ));
        items.push(menu::Item::Divider);
    }
    if !is_encrypted {
        items.extend([
            menu::Item::Button(
                fl!("open-containing-folder"),
                None,
                EntryAction::ShowInFolder,
            ),
            menu::Item::Button(fl!("copy-full-path"), None, EntryAction::CopyFullPath),
        ]);
    }
    items.extend([
        menu::Item::Button(
            fl!("copy-relative-path"),
            None,
            EntryAction::CopyRelativePath,
        ),
        menu::Item::Button(fl!("export-entry"), None, EntryAction::Export),
        menu::Item::Divider,
        menu::Item::Button(fl!("rename"), None, EntryAction::Rename),
        menu::Item::Button(fl!("move-to-trash"), None, EntryAction::Trash),
    ]);
    menu::items(&HashMap::new(), items)
}

/// A file tree row's look, after libcosmic's navigation bar: shaded when
/// highlighted (the selected folder or the open note), more when hovered
/// or pressed, in the accent colour while shaded.
fn row_class(is_highlighted: bool) -> cosmic::theme::Button {
    let resting = is_highlighted.then_some(0.2);
    cosmic::theme::Button::Custom {
        active: Box::new(move |_, theme| row_style(theme, resting)),
        disabled: Box::new(move |theme| row_style(theme, resting)),
        hovered: Box::new(|_, theme| row_style(theme, Some(0.3))),
        pressed: Box::new(|_, theme| row_style(theme, Some(0.25))),
    }
}

/// A file tree row's style, with the theme's neutral shade at `shade`
/// opacity behind it, or none.
fn row_style(theme: &cosmic::Theme, shade: Option<f32>) -> button::Style {
    let cosmic = theme.cosmic();
    let mut style = button::Style::new();
    style.border_radius = cosmic.corner_radii.radius_m.into();
    if let Some(alpha) = shade {
        style.background = Some(Background::Color(
            cosmic.palette.neutral_5.with_alpha(alpha).into(),
        ));
        let accent = cosmic.accent_text_color().into();
        style.text_color = Some(accent);
        style.icon_color = Some(accent);
    }
    style
}

/// Follows the pointer while a note in the file tree is pressed, so the
/// press becomes a drag that links the note (D45), and ends the press when
/// the left button comes up anywhere.
#[expect(
    clippy::needless_pass_by_value,
    reason = "event::listen_with takes a fn that receives the event by value"
)]
fn file_drag_pointer(event: Event, _: event::Status, _: window::Id) -> Option<Message> {
    match event {
        Event::Mouse(mouse::Event::CursorMoved { position }) => {
            Some(Message::TreeDrag(TreeDrag::Moved(position.x, position.y)))
        }
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
            Some(Message::TreeDrag(TreeDrag::Released))
        }
        // No widget hears the pointer leave the window, so a file held
        // over a folder would still move there when let go outside.
        Event::Mouse(mouse::Event::CursorLeft) => Some(Message::TreeDrag(TreeDrag::LeftTree)),
        _ => None,
    }
}

/// The mouse's back and forward buttons go back and forward between notes
/// (D42), as in a browser.
#[expect(
    clippy::needless_pass_by_value,
    reason = "event::listen_with takes a fn that receives the event by value"
)]
fn mouse_navigation(event: Event, _: event::Status, _: window::Id) -> Option<Message> {
    match event {
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Back)) => {
            Some(Message::Go(Direction::Back))
        }
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Forward)) => {
            Some(Message::Go(Direction::Forward))
        }
        _ => None,
    }
}

/// A key press some widget took, for the search bar: its fields take
/// every key they are given, so the search's shortcuts are read here.
fn taken_key(event: Event, status: event::Status, _: window::Id) -> Option<Message> {
    match (event, status) {
        (Event::Keyboard(press @ keyboard::Event::KeyPressed { .. }), event::Status::Captured) => {
            Some(Message::Search(SearchEvent::Key(press)))
        }
        _ => None,
    }
}

/// Reports a press of any mouse button, or a touch, anywhere in the window.
#[expect(
    clippy::needless_pass_by_value,
    reason = "event::listen_with takes a fn that receives the event by value"
)]
fn pointer_press(event: Event, _: event::Status, _: window::Id) -> Option<Message> {
    matches!(
        event,
        Event::Mouse(mouse::Event::ButtonPressed(_))
            | Event::Touch(cosmic::iced::touch::Event::FingerPressed { .. })
    )
    .then_some(Message::Switcher(SwitcherEvent::Pressed))
}

/// Reports a key press, a button press, a scroll or a touch anywhere in the
/// window, with its moment: what keeps an encrypted vault from locking
/// (D56).
#[expect(
    clippy::needless_pass_by_value,
    reason = "event::listen_with takes a fn that receives the event by value"
)]
fn activity(event: Event, _: event::Status, _: window::Id) -> Option<Message> {
    matches!(
        event,
        Event::Keyboard(keyboard::Event::KeyPressed { .. })
            | Event::Mouse(mouse::Event::ButtonPressed(_) | mouse::Event::WheelScrolled { .. })
            | Event::Touch(cosmic::iced::touch::Event::FingerPressed { .. })
    )
    .then(|| Message::EncryptedVault(EncryptedVaultEvent::Activity(Instant::now())))
}

/// A field of the password dialog, named so it can take the focus.
fn password_field(field: Field) -> widget::Id {
    widget::Id::new(match field {
        Field::Password => "vault-password",
        Field::Confirmation => "vault-password-again",
        Field::RecoveryKey => "vault-recovery-key",
    })
}

/// The dialog that asks for an encrypted vault's password: to unlock the
/// vault, to recover it with its recovery key, or to make it (D56). A
/// vault made for the folder `encrypts` says what happens to that folder
/// (D74).
fn password_dialog<'a>(form: &'a PasswordForm, encrypts: Option<&Path>) -> Element<'a, Message> {
    use password_form::{Problem, Purpose};
    let event = |event| Message::EncryptedVault(EncryptedVaultEvent::Password(event));
    let folder = shown_name(form.folder());
    let (title, body, go, going) = match form.purpose() {
        Purpose::Unlock => (
            fl!("unlock-title", folder = folder),
            fl!("unlock-body"),
            fl!("unlock"),
            fl!("unlocking"),
        ),
        Purpose::Recover => (
            fl!("recover-title", folder = folder),
            fl!("recover-body"),
            fl!("set-password"),
            fl!("unlocking"),
        ),
        Purpose::Create => (
            fl!("new-vault-title", folder = folder),
            fl!("new-vault-body"),
            fl!("create"),
            fl!("creating-vault"),
        ),
    };
    let mut fields = cosmic::iced::widget::Column::new().spacing(8);
    if let Some(folder) = encrypts {
        let folder = folder.display().to_string();
        fields = fields.push(text::body(fl!("encrypt-password-note", folder = folder)));
    }
    for field in form.fields() {
        let field = *field;
        let placeholder = match (field, form.purpose()) {
            (Field::RecoveryKey, _) => fl!("recovery-key"),
            (Field::Confirmation, _) => fl!("repeat-password"),
            (Field::Password, Purpose::Unlock) => fl!("password"),
            (Field::Password, _) => fl!("new-password"),
        };
        let input = text_input::secure_input(
            placeholder,
            form.text(field),
            Some(event(PasswordEvent::ToggleShown)),
            !form.shows_typed(),
        )
        .id(password_field(field))
        .on_input(move |typed| event(PasswordEvent::Typed(field, typed.into())))
        .on_submit(move |_| event(PasswordEvent::Submit));
        fields = fields.push(input);
    }
    let problem = form.problem().map(|problem| match problem {
        Problem::WrongPassword => fl!("problem-wrong-password"),
        Problem::WrongRecoveryKey => fl!("problem-wrong-recovery-key"),
        Problem::NotARecoveryKey => fl!("problem-not-a-recovery-key"),
        Problem::TooShort => fl!(
            "problem-password-short",
            count = password_form::MIN_PASSWORD_CHARS
        ),
        Problem::Mismatch => fl!("problem-password-mismatch"),
    });
    if let Some(problem) = problem {
        fields = fields.push(widget::text(problem));
    }
    let label = if form.is_working() { going } else { go };
    let submit = form.can_submit().then(|| event(PasswordEvent::Submit));
    let dialog = widget::dialog()
        .title(title)
        .body(body)
        .control(fields)
        .primary_action(button::suggested(label).on_press_maybe(submit))
        .secondary_action(button::standard(fl!("cancel")).on_press(event(PasswordEvent::Cancel)));
    match form.purpose() {
        Purpose::Unlock => dialog.tertiary_action(
            button::text(fl!("use-recovery-key")).on_press(event(PasswordEvent::ToggleRecovery)),
        ),
        Purpose::Recover => dialog.tertiary_action(
            button::text(fl!("use-password")).on_press(event(PasswordEvent::ToggleRecovery)),
        ),
        Purpose::Create => dialog,
    }
    .into()
}

/// The recovery key of the vault just made, shown once for the user to
/// write down or copy (D56, D70). Only "I have written it down" closes
/// it; once the key `is_copied`, a line says when the clipboard is emptied
/// and that a clipboard history keeps it.
fn recovery_key_dialog(key: &SecretText, is_copied: bool) -> Element<'_, Message> {
    let seconds = copied_secret::HOLD.as_secs();
    let copied = is_copied.then(|| text::caption(fl!("recovery-key-copied", seconds = seconds)));
    let shown = cosmic::iced::widget::column![text::monotext(key.as_str())]
        .push_maybe(copied)
        .spacing(8);
    widget::dialog()
        .title(fl!("recovery-key-title"))
        .body(fl!("recovery-key-body"))
        .control(shown)
        .primary_action(button::suggested(fl!("recovery-key-kept")).on_press(
            Message::EncryptedVault(EncryptedVaultEvent::RecoveryKeyKept),
        ))
        .secondary_action(button::standard(fl!("recovery-key-copy")).on_press(
            Message::EncryptedVault(EncryptedVaultEvent::CopyRecoveryKey),
        ))
        .into()
}

/// How many files that differ a failed check of copies names in its
/// report (D74).
const DIFFERING_SHOWN: usize = 10;

/// How many left-out files an import's report names; the rest are counted,
/// so a report of thousands stays quick to lay out.
const LEFT_OUT_SHOWN: usize = 100;

/// How tall the report's list of left-out files grows before it scrolls.
const LEFT_OUT_LIST_HEIGHT: f32 = 200.0;

/// The dialog of an import under way or just over (D66): how far the
/// copying is, the question about a file whose name is taken, or the
/// report. `is_encrypted` says whether the vault is, so the report can say
/// that the originals stay readable.
fn import_dialog<'a>(stage: &Stage<'_>, tree: &Tree, is_encrypted: bool) -> Element<'a, Message> {
    match stage {
        Stage::Confirming { sources, into } => import_confirm_dialog(sources, *into, tree),
        Stage::Copying {
            brought_in,
            is_stopping,
            into,
        } => import_copying_dialog(*brought_in, *is_stopping, *into),
        Stage::Asking {
            clash,
            others,
            is_for_all,
        } => import_clash_dialog(clash, *others, *is_for_all),
        Stage::Checking {
            compared,
            is_stopping,
        } => import_checking_dialog(*compared, *is_stopping),
        Stage::Finished {
            report,
            was_stopped,
            into,
            original,
        } => import_report_dialog(report, *was_stopped, *into, is_encrypted, original.as_ref()),
    }
}

/// The dialog of an export at `stage` (D75): the question whether to
/// write the plain copy, how far the writing is, or the report. From an
/// encrypted vault each says that the copy is readable by other programs.
fn export_dialog<'a>(stage: &export_flow::Stage<'_>, is_encrypted: bool) -> Element<'a, Message> {
    let event = |event| Message::Export(event);
    let shown = |target: &Path| target.display().to_string();
    let mut lines = cosmic::iced::widget::Column::new().spacing(4);
    if is_encrypted {
        lines = lines.push(text::body(fl!("export-readable")));
    }
    match stage {
        export_flow::Stage::Confirming { target } => widget::dialog()
            .title(fl!("export-confirm-title"))
            .body(fl!("export-confirm-body", target = shown(target)))
            .control(lines.push(text::body(fl!("export-keeps"))))
            .primary_action(
                button::suggested(fl!("export-confirm")).on_press(event(ExportEvent::Confirm)),
            )
            .secondary_action(button::standard(fl!("cancel")).on_press(event(ExportEvent::Close)))
            .into(),
        export_flow::Stage::Writing {
            written,
            is_stopping,
            target,
        } => {
            let stop = if *is_stopping {
                button::standard(fl!("import-stopping"))
            } else {
                button::standard(fl!("import-stop")).on_press(event(ExportEvent::Stop))
            };
            let count: usize = *written;
            widget::dialog()
                .title(fl!("exporting"))
                .body(fl!("exporting-progress", count = count))
                .control(text::body(fl!("export-to", target = shown(target))))
                .primary_action(stop)
                .into()
        }
        export_flow::Stage::Finished {
            report,
            was_stopped,
            target,
        } => {
            let title = if *was_stopped {
                fl!("export-stopped")
            } else {
                fl!("export-finished")
            };
            lines = lines.push(text::body(fl!("export-to", target = shown(target))));
            if report.not_written_count > 0 {
                let count: usize = report.not_written_count;
                lines = lines.push(text::body(fl!("export-not-written", count = count)));
                lines = lines.push(not_written_list(report));
            }
            widget::dialog()
                .title(title)
                .body(fl!(
                    "export-summary",
                    notes = report.notes,
                    images = report.images,
                    folders = report.folders
                ))
                .control(lines)
                .primary_action(button::suggested(fl!("close")).on_press(event(ExportEvent::Close)))
                .into()
        }
    }
}

/// The list of what an export did not write: each by its place, with the
/// reason. The list scrolls once it is taller than
/// [`LEFT_OUT_LIST_HEIGHT`], and counts what is past [`LEFT_OUT_SHOWN`]
/// entries.
fn not_written_list<'a>(report: &ExportReport) -> Element<'a, Message> {
    let mut list = cosmic::iced::widget::Column::new()
        .spacing(4)
        .width(Length::Fill);
    for entry in report.not_written.iter().take(LEFT_OUT_SHOWN) {
        let name = entry.place.display().to_string();
        let reason = entry.reason.as_str();
        list = list.push(text::caption(fl!(
            "export-not-written-line",
            name = name,
            reason = reason
        )));
    }
    let shown = report.not_written.len().min(LEFT_OUT_SHOWN);
    if report.not_written_count > shown {
        let more = report.not_written_count - shown;
        list = list.push(text::caption(fl!("import-and-more", count = more)));
    }
    widget::container(widget::scrollable(list))
        .max_height(LEFT_OUT_LIST_HEIGHT)
        .into()
}

/// Tells how many copies of an encrypted folder have been read back and
/// compared with their originals so far (D74), with a button that stops
/// the check; the button waits once the check `is_stopping`.
fn import_checking_dialog<'a>(compared: usize, is_stopping: bool) -> Element<'a, Message> {
    let stop = if is_stopping {
        button::standard(fl!("import-stopping"))
    } else {
        button::standard(fl!("import-stop")).on_press(Message::Import(ImportEvent::Stop))
    };
    widget::dialog()
        .title(fl!("encrypt-checking"))
        .body(fl!("encrypt-checking-progress", count = compared))
        .primary_action(stop)
        .into()
}

/// Asks which folder of the vault `sources` go into, before anything is
/// copied: a dropdown of the folders of `tree` with `into` picked, so an
/// import never lands somewhere by surprise. Import waits while `into` is
/// not among them.
fn import_confirm_dialog<'a>(
    sources: &[PathBuf],
    into: Option<&VaultPath>,
    tree: &Tree,
) -> Element<'a, Message> {
    let body = match sources {
        [one] => {
            fl!("import-confirm-one", name = shown_name(one))
        }
        several => {
            let count: usize = several.len();
            fl!("import-confirm-several", count = count)
        }
    };
    let choices = file_form::folder_choices(tree, None);
    let picked = choices.iter().position(|folder| folder.as_ref() == into);
    let folders: Vec<String> = choices
        .iter()
        .map(|folder| folder_label(folder.as_ref()))
        .collect();
    let folder = widget::dropdown(folders, picked, |index| {
        Message::Import(ImportEvent::Folder(index))
    });
    let mut fields = cosmic::iced::widget::Column::new().spacing(8).push(folder);
    if picked.is_none() {
        fields = fields.push(widget::text(fl!("import-folder-gone")));
    }
    let confirm = picked.map(|_| Message::Import(ImportEvent::Confirm));
    widget::dialog()
        .title(fl!("import-confirm-title"))
        .body(body)
        .control(fields)
        .primary_action(button::suggested(fl!("import-confirm")).on_press_maybe(confirm))
        .secondary_action(
            button::standard(fl!("cancel")).on_press(Message::Import(ImportEvent::Close)),
        )
        .into()
}

/// Tells how many files and folders an import has brought into the folder
/// `into` so far, with a button that stops it; the button waits once the
/// run `is_stopping`.
fn import_copying_dialog<'a>(
    brought_in: usize,
    is_stopping: bool,
    into: Option<&VaultPath>,
) -> Element<'a, Message> {
    let stop = if is_stopping {
        button::standard(fl!("import-stopping"))
    } else {
        button::standard(fl!("import-stop")).on_press(Message::Import(ImportEvent::Stop))
    };
    widget::dialog()
        .title(fl!("importing"))
        .body(fl!("importing-progress", count = brought_in))
        .control(text::body(fl!("import-into", folder = folder_label(into))))
        .primary_action(stop)
        .into()
}

/// Asks whether the file of `clash`, whose name the vault has, stays out
/// or comes in beside the other; with `others` still to ask about, a
/// checkbox lets the answer go for them all.
fn import_clash_dialog<'a>(clash: &Clash, others: usize, is_for_all: bool) -> Element<'a, Message> {
    let choice = |choice| Message::Import(ImportEvent::Choice(choice));
    let mut dialog = widget::dialog()
        .title(fl!("import-clash-title", name = clash.path.name()))
        .body(fl!("import-clash-body", path = clash.path.as_str()))
        .primary_action(
            button::suggested(fl!("import-clash-keep-both"))
                .on_press(choice(ClashChoice::KeepBoth)),
        )
        .secondary_action(
            button::standard(fl!("import-clash-leave-out")).on_press(choice(ClashChoice::LeaveOut)),
        );
    if others > 0 {
        dialog = dialog.control(
            widget::checkbox(is_for_all)
                .label(fl!("import-clash-for-all", count = others))
                .on_toggle(|for_all| Message::Import(ImportEvent::ForAll(for_all))),
        );
    }
    dialog.into()
}

/// Tells what an import did: what came in and into which folder (`into`,
/// the vault's top level for `None`), that the originals remain
/// (readable by other programs, when the vault `is_encrypted`), and the
/// first files left out with the reason for each.
fn import_report_dialog<'a>(
    report: &ImportReport,
    was_stopped: bool,
    into: Option<&VaultPath>,
    is_encrypted: bool,
    original: Option<&Original<'_>>,
) -> Element<'a, Message> {
    let title = match (was_stopped, original) {
        (true, _) => fl!("import-stopped"),
        (false, Some(_)) => fl!("encrypt-finished"),
        (false, None) => fl!("import-finished"),
    };
    let place = match original {
        Some(original) => fl!(
            "encrypt-from",
            folder = original.folder.display().to_string()
        ),
        None => fl!("import-into", folder = folder_label(into)),
    };
    let originals = if is_encrypted {
        fl!("import-originals-readable")
    } else {
        fl!("import-originals")
    };
    let mut lines = cosmic::iced::widget::Column::new()
        .spacing(4)
        .push(text::body(place))
        .push(text::body(originals));
    let left_out = report.clashes.len() + report.left_out_count;
    if left_out > 0 {
        lines = lines.push(text::body(fl!("import-left-out", count = left_out)));
        lines = lines.push(left_out_list(report, left_out));
    }
    if let Some(original) = original {
        for line in original_lines(original, left_out) {
            lines = lines.push(text::body(line));
        }
    }
    let dialog = widget::dialog()
        .title(title)
        .body(fl!(
            "import-summary",
            notes = report.notes,
            images = report.images,
            folders = report.folders
        ))
        .control(lines)
        .primary_action(
            button::suggested(fl!("close")).on_press(Message::Import(ImportEvent::Close)),
        );
    // Keeping the folder is the suggested answer; the trash is the other.
    if original.is_some_and(Original::can_be_trashed) {
        return dialog
            .secondary_action(
                button::destructive(fl!("encrypt-move-to-trash"))
                    .on_press(Message::Import(ImportEvent::TrashOriginal)),
            )
            .into();
    }
    dialog.into()
}

/// What the report of a folder encrypted into a new vault says about the
/// folder (D74): what the check of its copies found, and how far its move
/// to the trash is. `left_out` counts the entries of the folder that are
/// not in the vault, which would go to the trash with it.
fn original_lines(original: &Original<'_>, left_out: usize) -> Vec<String> {
    let Some(check) = original.check else {
        return vec![fl!("encrypt-not-checked")];
    };
    if check.differing_count > 0 {
        let mut lines = vec![fl!("encrypt-check-failed", count = check.differing_count)];
        let listed = check.differing.iter().take(DIFFERING_SHOWN);
        lines.extend(listed.map(|file| file.display().to_string()));
        if check.differing_count > DIFFERING_SHOWN {
            let more = check.differing_count - DIFFERING_SHOWN;
            lines.push(fl!("import-and-more", count = more));
        }
        return lines;
    }
    let mut lines = vec![fl!("encrypt-check-passed", count = check.same)];
    match original.trash {
        OriginalTrash::Moving => lines.push(fl!("encrypt-trash-moving")),
        OriginalTrash::Moved => lines.push(fl!("encrypt-trash-moved")),
        OriginalTrash::NotAsked | OriginalTrash::Failed(_) => {
            if let OriginalTrash::Failed(reason) = original.trash {
                lines.push(fl!("encrypt-trash-failed", reason = reason.as_str()));
            }
            lines.push(fl!("encrypt-trash-offer"));
            if left_out > 0 {
                lines.push(fl!("encrypt-trash-left-out", count = left_out));
            }
        }
    }
    lines
}

/// The list of what an import left out, `left_out` entries in all: each
/// by its path from the file or folder that was chosen, with its reason,
/// and its whole path in a tooltip. The list scrolls once it is taller
/// than [`LEFT_OUT_LIST_HEIGHT`], and counts what is past
/// [`LEFT_OUT_SHOWN`] entries.
fn left_out_list<'a>(report: &ImportReport, left_out: usize) -> Element<'a, Message> {
    let clashes = report.clashes.iter().map(|clash| {
        (
            &clash.source,
            &clash.from_chosen,
            fl!("import-reason-clash"),
        )
    });
    let others = report.left_out.iter().map(|entry| {
        (
            &entry.source,
            &entry.from_chosen,
            left_out_reason(&entry.reason),
        )
    });
    let mut list = cosmic::iced::widget::Column::new()
        .spacing(4)
        .width(Length::Fill);
    let mut shown: usize = 0;
    for (source, from_chosen, reason) in clashes.chain(others).take(LEFT_OUT_SHOWN) {
        let name = from_chosen.display().to_string();
        let line = text::caption(fl!("import-left-out-line", name = name, reason = reason));
        list = list.push(with_tooltip(line, source.display().to_string()));
        shown += 1;
    }
    if left_out > shown {
        let more = left_out - shown;
        list = list.push(text::caption(fl!("import-and-more", count = more)));
    }
    widget::container(widget::scrollable(list))
        .max_height(LEFT_OUT_LIST_HEIGHT)
        .into()
}

/// Why an import left a file or folder out, in the user's language.
fn left_out_reason(reason: &LeftOutReason) -> String {
    match reason {
        LeftOutReason::Hidden => fl!("import-reason-hidden"),
        LeftOutReason::Link => fl!("import-reason-link"),
        LeftOutReason::Unsupported => fl!("import-reason-unsupported"),
        LeftOutReason::TooLarge => fl!("import-reason-too-large"),
        LeftOutReason::BadName => fl!("import-reason-bad-name"),
        LeftOutReason::InsideVault => fl!("import-reason-inside-vault"),
        LeftOutReason::NameTaken => fl!("import-reason-name-taken"),
        LeftOutReason::Failed(error) => fl!("import-reason-failed", error = error.as_str()),
    }
}

/// The file dialog's name field, named so it can take the focus.
fn name_field() -> widget::Id {
    widget::Id::new("file-name")
}

/// The quick switcher's field, so opening the switcher can focus it.
fn switcher_field() -> widget::Id {
    widget::Id::new("switcher-query")
}

/// The room around a tab's name, in pixels; twice as much at its sides
/// and between tabs.
const TAB_PADDING: u16 = 4;

/// What follows the name on the tab showing while its note has unsaved
/// changes.
const UNSAVED_MARK: &str = " \u{2022}";

/// How far a note listed under its tag in the Context panel is set in.
const TAGGED_NOTE_INDENT: u16 = 16;

/// How wide the dialog that searches the vault gets, in pixels: room
/// for a line of a note beside its name.
const VAULT_SEARCH_WIDTH: f32 = 820.0;

/// How tall the dialog that searches the vault gets, in pixels; in a
/// lower window it takes the window's height.
const VAULT_SEARCH_HEIGHT: f32 = 680.0;

/// How strongly a place found is shaded in the list of lines found.
const FOUND_PLACE_SHADE: f32 = 0.35;

/// What stands where a line found was cut short.
const CUT_MARK: &str = "...";

/// The field of the vault search's dialog for the text looked for, so
/// showing the dialog can focus it.
fn vault_query_field() -> widget::Id {
    widget::Id::new("vault-search-query")
}

/// The field of the vault search's dialog that takes the text to put in.
fn vault_template_field() -> widget::Id {
    widget::Id::new("vault-search-template")
}

/// The message for what happens to the part of the vault search's dialog
/// that replaces.
fn replace_event(event: VaultReplaceEvent) -> Message {
    Message::VaultSearch(VaultSearchEvent::Replace(event))
}

/// What the part of the vault search's dialog that replaces shows under
/// its field: the question with its answers, the replacement under way
/// with its Stop button, or the report. Nothing while none of them
/// stands.
fn vault_replace_stage<'a>(stage: ReplaceStage) -> Option<Element<'a, Message>> {
    let (told, buttons): (String, Vec<Element<'a, Message>>) = match stage {
        ReplaceStage::Idle => return None,
        ReplaceStage::Asking {
            lines,
            notes,
            is_cut,
        } => (
            if is_cut {
                fl!("vault-replace-question-cut", lines = lines)
            } else {
                fl!("vault-replace-question", lines = lines, notes = notes)
            },
            vec![
                button::destructive(fl!("search-replace"))
                    .on_press(replace_event(VaultReplaceEvent::Answer(true)))
                    .into(),
                button::standard(fl!("cancel"))
                    .on_press(replace_event(VaultReplaceEvent::Answer(false)))
                    .into(),
            ],
        ),
        ReplaceStage::Replacing => (
            fl!("vault-replace-running"),
            vec![
                button::standard(fl!("import-stop"))
                    .on_press(replace_event(VaultReplaceEvent::Stop))
                    .into(),
            ],
        ),
        ReplaceStage::Done(replaced) => (vault_replaced_text(replaced), Vec::new()),
    };
    let told = Element::from(text::body(told).width(Length::Fill));
    Some(
        cosmic::iced::widget::Row::with_children(std::iter::once(told).chain(buttons))
            .spacing(SEARCH_BAR_SPACING)
            .align_y(Alignment::Center)
            .into(),
    )
}

/// The report of a replacement across the vault: what it replaced, then
/// the notes it left as they were and those it could not read, when
/// there are any.
fn vault_replaced_text(replaced: Replaced) -> String {
    let Replaced {
        places,
        notes,
        missed,
        unread,
        is_stopped,
    } = replaced;
    let mut told = vec![if is_stopped {
        fl!("vault-replace-stopped", places = places, notes = notes)
    } else {
        fl!("vault-replace-done", places = places, notes = notes)
    }];
    if missed > 0 {
        told.push(fl!("vault-replace-missed", count = missed));
    }
    if unread > 0 {
        told.push(fl!("vault-search-unread", count = unread));
    }
    told.join(". ")
}

/// The list of lines the vault's search found, so the keyboard's
/// selection can be scrolled into view.
fn vault_results() -> widget::Id {
    widget::Id::new("vault-search-results")
}

/// What the vault search's dialog tells under its fields: how the
/// search stands, and how many notes it could not read.
fn vault_tally_text(tally: VaultTally, unread: usize) -> String {
    let told = match tally {
        VaultTally::Idle => fl!("vault-search-idle"),
        VaultTally::Invalid => fl!("search-invalid-pattern"),
        VaultTally::Reading => fl!("vault-search-reading"),
        VaultTally::Nothing => fl!("search-nothing"),
        VaultTally::Lines {
            lines,
            notes,
            is_cut: false,
        } => fl!("vault-search-found", lines = lines, notes = notes),
        VaultTally::Lines {
            lines,
            notes,
            is_cut: true,
        } => fl!("vault-search-cut", lines = lines, notes = notes),
    };
    if unread == 0 {
        told
    } else {
        format!("{told}. {}", fl!("vault-search-unread", count = unread))
    }
}

/// One line the vault's search found, as a row of the dialog's list:
/// the line's text with its places shaded, then its note and the line's
/// number. A press publishes [`VaultSearchEvent::Press`].
fn found_row(index: usize, found: &FoundLine, is_selected: bool) -> Element<'_, Message> {
    let shade: cosmic::iced::Color = cosmic::theme::active()
        .cosmic()
        .accent_color()
        .with_alpha(FOUND_PLACE_SHADE)
        .into();
    let excerpt = &found.excerpt;
    let mut spans: Vec<cosmic::iced::widget::text::Span<'_, (), cosmic::iced::Font>> = Vec::new();
    if excerpt.starts_cut {
        spans.push(cosmic::iced::widget::text::Span::new(CUT_MARK));
    }
    for (piece, is_place) in excerpt.pieces() {
        let piece = cosmic::iced::widget::text::Span::new(piece);
        spans.push(if is_place {
            piece.background(shade)
        } else {
            piece
        });
    }
    if excerpt.ends_cut {
        spans.push(cosmic::iced::widget::text::Span::new(CUT_MARK));
    }
    let line = cosmic::iced::widget::rich_text(spans)
        .wrapping(cosmic::iced::widget::text::Wrapping::None)
        .width(Length::Fill);
    let number: usize = found.line + 1;
    let place = text::caption(fl!(
        "vault-search-line",
        note = found.note.stem(),
        line = number
    ));
    let content = widget::container(
        cosmic::iced::widget::row![
            widget::container(line).width(Length::Fill).clip(true),
            place
        ]
        .spacing(3 * SEARCH_BAR_SPACING)
        .align_y(Alignment::Center),
    )
    .padding([0, 2 * SEARCH_BAR_SPACING])
    .height(ROW_HEIGHT)
    .width(Length::Fill)
    .align_y(Alignment::Center);
    button::custom(content)
        .padding(0)
        .width(Length::Fill)
        .class(row_class(is_selected))
        .on_press(Message::VaultSearch(VaultSearchEvent::Press(index)))
        .into()
}

/// The search bar's field for the text looked for, so showing the bar
/// can focus it.
fn query_field() -> widget::Id {
    widget::Id::new("search-query")
}

/// The search bar's field for the text to put in, which Tab leads to.
fn replacement_field() -> widget::Id {
    widget::Id::new("search-replacement")
}

/// The space between the search bar's parts, and around them.
const SEARCH_BAR_SPACING: u16 = 4;

/// The file dialog's name and folder fields, with what stands in the way of
/// the name, if anything.
fn form_fields<'a>(form: &'a FileForm, tree: &Tree) -> Element<'a, Message> {
    let name = widget::text_input(fl!("name"), form.name())
        .id(name_field())
        .on_input(Message::FormName)
        .on_submit(|_| Message::FormSubmit);
    let folders: Vec<String> = form
        .folder_choices(tree)
        .iter()
        .map(|folder| folder_label(folder.as_ref()))
        .collect();
    let folder = widget::dropdown(folders, form.folder_index(tree), Message::FormFolder);
    let mut fields = cosmic::iced::widget::column![name, folder].spacing(8);
    if let Some(problem) = form.problem(tree).and_then(problem_text) {
        fields = fields.push(widget::text(problem));
    }
    fields.into()
}

/// How a folder of the vault is named to the user: by its path, and the
/// vault's top level (`None`) in words.
fn folder_label(folder: Option<&VaultPath>) -> String {
    folder.map_or_else(|| fl!("vault-top"), |folder| folder.as_str().to_owned())
}

/// What to tell the user about a name that can't be used. An empty or
/// unchanged name only keeps the button disabled: there is nothing wrong
/// to point out.
fn problem_text(problem: Problem) -> Option<String> {
    match problem {
        Problem::Empty | Problem::Unchanged => None,
        Problem::Slash => Some(fl!("problem-slash")),
        Problem::Control => Some(fl!("problem-control")),
        Problem::Hidden => Some(fl!("problem-hidden")),
        Problem::Taken => Some(fl!("problem-taken")),
    }
}

#[cfg(test)]
mod tests;
