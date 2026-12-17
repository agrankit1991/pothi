// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pothi: write and link markdown notes, as a native COSMIC desktop app.
//!
//! `pothi [PATH]` opens the folder `PATH` as the vault, or, when `PATH` is a
//! note, opens the note with its folder as the vault. Without `PATH` a
//! welcome note shows until a folder is opened. The diagnostic log starts
//! first, so everything after it is recorded (D41).

mod app;
mod app_command;
mod background_run;
mod bundled_plugins;
mod command_names;
mod comparison;
mod config_change;
mod config_file;
mod context_sections;
mod copied_secret;
mod desktop;
mod destination;
mod diagnostic_log;
mod drag_label;
mod editor_menu;
mod editor_settings;
mod explorer;
mod export_flow;
mod file_change;
mod file_drag;
mod file_form;
mod file_tree_settings;
mod folder_encryption;
mod fuzzy_match;
mod i18n;
mod idle_lock;
mod image_decoding;
mod import_flow;
mod installed_plugins;
mod link_question;
mod link_suggestions;
mod link_update;
mod main_menu;
mod menu_entry;
mod menu_shortcuts;
mod navigation_history;
mod note_embeds;
mod note_folds;
mod note_images;
mod note_lookup;
mod note_outline;
mod note_search;
mod note_spot;
mod note_status;
mod note_tabs;
mod note_template;
mod password_form;
mod plugin_folder;
mod plugin_list;
mod plugin_name;
mod plugin_notes;
mod plugin_settings;
mod press_sensor;
mod private_memory;
mod quick_switcher;
mod recent_notes;
mod running_plugins;
mod secret_text;
mod session;
mod settings_screen;
mod single_flight;
mod split_view;
mod state_file;
mod table_menu;
mod tag_list;
mod template_settings;
mod text_query;
mod vault_replace;
mod vault_search;
mod version_history;
mod version_time;

use cosmic::iced::{Limits, Size};
use std::path::PathBuf;

fn main() -> cosmic::iced::Result {
    let setting = std::env::var(diagnostic_log::FILTER_VARIABLE).ok();
    let state_folder = state_file::folder();
    if let Err(error) =
        diagnostic_log::start(setting.as_deref(), state_folder.as_deref(), std::io::stderr)
    {
        eprintln!("pothi: the diagnostic log couldn't start: {error}");
    }
    i18n::init(&i18n_embed::DesktopLanguageRequester::requested_languages());
    let path = std::env::args_os().nth(1).map(PathBuf::from);
    let settings = cosmic::app::Settings::default()
        .size(Size::new(960.0, 720.0))
        .size_limits(Limits::NONE.min_width(360.0).min_height(240.0))
        // Closing goes through Pothi's unsaved-changes guard, which exits
        // itself once the note is safe.
        .exit_on_close(false);
    let config_file = config_file::path();
    let (config, config_problem) = config_file::load(config_file.as_deref());
    let state_file = state_folder.as_deref().map(state_file::path);
    // A folder or note named on the command line is opened instead.
    let last_place = path
        .is_none()
        .then(|| state_file.as_deref().and_then(state_file::load))
        .flatten();
    let flags = app::Flags {
        path,
        config,
        config_problem,
        last_place,
        state_file,
        config_file,
        plugin_folder: plugin_folder::path(),
        keymap_preset: pothi_keymap::SYSTEM_PRESET,
    };
    cosmic::app::run::<app::Pothi>(settings, flags)
}
