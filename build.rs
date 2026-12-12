// SPDX-License-Identifier: MIT OR Apache-2.0

//! Expands the desktop entry and app-store metadata templates with their
//! translations, so installed metadata matches the app's Fluent strings.

use std::{env, error::Error, fs, path::Path};
use xdgen::{App, Context, FluentString};

fn main() -> Result<(), Box<dyn Error>> {
    let ctx = Context::new("i18n", env::var("CARGO_PKG_NAME")?)?;
    let app = App::new(FluentString("app-title"))
        .comment(FluentString("app-comment"))
        .keywords(FluentString("app-keywords"));

    let desktop_entry = app.expand_desktop("resources/app.desktop", &ctx)?;
    let metainfo = app.expand_metainfo("resources/app.metainfo.xml", &ctx)?;

    let output = Path::new("target/xdgen/");
    fs::create_dir_all(output)?;
    fs::write(output.join("app.desktop"), desktop_entry)?;
    fs::write(output.join("app.metainfo.xml"), metainfo)?;
    Ok(())
}
