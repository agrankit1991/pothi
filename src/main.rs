// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pothi: write and link markdown notes, as a native COSMIC desktop app.
//!
//! `pothi [PATH]` opens the folder `PATH` as the vault, or, when `PATH` is a
//! note, opens the note with its folder as the vault. Without `PATH` a
//! welcome note shows until a folder is opened. The diagnostic log starts
//! first, so everything after it is recorded (D41).

mod app;
mod app_command;
mod config_file;
mod destination;
mod diagnostic_log;
mod explorer;
mod file_change;
mod file_form;
mod fuzzy_match;
mod i18n;
mod link_drag;
mod link_suggestions;
mod navigation_history;
mod note_lookup;
mod note_status;
mod press_sensor;
mod quick_switcher;
mod recent_notes;
mod session;

use cosmic::iced::{Limits, Size};
use std::path::PathBuf;

fn main() -> cosmic::iced::Result {
    let setting = std::env::var(diagnostic_log::FILTER_VARIABLE).ok();
    let folder = diagnostic_log::folder();
    if let Err(error) =
        diagnostic_log::start(setting.as_deref(), folder.as_deref(), std::io::stderr)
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
    let (config, config_problem) = config_file::load(config_file::path().as_deref());
    let flags = app::Flags {
        path,
        config,
        config_problem,
    };
    cosmic::app::run::<app::Pothi>(settings, flags)
}
