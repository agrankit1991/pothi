// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pothi: write and link markdown notes, as a native COSMIC desktop app.
//!
//! `pothi [NOTE]` opens the markdown file `NOTE`, or a welcome note when none
//! is named.

mod app;
mod i18n;

use cosmic::iced::{Limits, Size};
use std::path::PathBuf;

fn main() -> cosmic::iced::Result {
    i18n::init(&i18n_embed::DesktopLanguageRequester::requested_languages());
    let note = std::env::args_os().nth(1).map(PathBuf::from);
    let settings = cosmic::app::Settings::default()
        .size(Size::new(960.0, 720.0))
        .size_limits(Limits::NONE.min_width(360.0).min_height(240.0));
    cosmic::app::run::<app::Pothi>(settings, app::Flags { note })
}
