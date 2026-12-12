// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pothi's user-facing text, in the user's language where a translation
//! exists. Translations are Fluent files under `i18n/<language>/pothi.ftl`,
//! built into the binary; English is the fallback for any missing message.

use i18n_embed::LanguageLoader;
use i18n_embed::fluent::{FluentLanguageLoader, fluent_language_loader};
use i18n_embed::unic_langid::LanguageIdentifier;
use rust_embed::RustEmbed;
use std::sync::LazyLock;

/// The Fluent files, embedded at build time.
#[derive(RustEmbed)]
#[folder = "i18n/"]
struct Translations;

/// The loader every [`fl!`](crate::fl) lookup goes through.
pub(crate) static LOADER: LazyLock<FluentLanguageLoader> = LazyLock::new(|| {
    let loader = fluent_language_loader!();
    loader
        .load_fallback_language(&Translations)
        .expect("the embedded English Fluent file parses: `fl!` checks it at build time");
    loader
});

/// Switches the text to the best match among the user's preferred languages.
/// A failure leaves the English text in place and is reported on stderr.
pub(crate) fn init(requested: &[LanguageIdentifier]) {
    if let Err(error) = i18n_embed::select(&*LOADER, &Translations, requested) {
        eprintln!("Pothi's translations failed to load: {error}");
    }
}

/// Looks up a message by its Fluent ID, with optional `name = value`
/// arguments. The ID and arguments are checked against the English file at
/// build time.
#[macro_export]
macro_rules! fl {
    ($id:literal) => {{
        i18n_embed_fl::fl!($crate::i18n::LOADER, $id)
    }};
    ($id:literal, $($args:expr),*) => {{
        i18n_embed_fl::fl!($crate::i18n::LOADER, $id, $($args), *)
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_fill_in_their_arguments_in_any_requested_language() {
        for language in ["en-US", "xx"] {
            init(&[language.parse().expect("a valid language tag")]);
            assert_eq!(
                crate::fl!("window-title", note = "plan.md"),
                "\u{2068}plan.md\u{2069} - Pothi"
            );
        }
    }
}
