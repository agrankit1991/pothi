// SPDX-License-Identifier: MIT OR Apache-2.0

//! The question asked before a link leaves Pothi (D82). A note's label
//! can say one thing and its address another, and notes come from
//! anywhere, so a click on a web link first shows where it leads and
//! opens nothing until the user agrees.

use pothi_markdown::WebAddress;

/// The most characters of an address the question shows: more than any
/// address a person reads through, and few enough that the dialog keeps
/// its size for an address of 8 KiB.
pub(crate) const SHOWN_CHARS: usize = 240;

/// What stands for the rest of a text too long to show whole.
const CUT_MARK: &str = "...";

/// A web page or mail address a click asked for, waiting for the user's
/// answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LinkQuestion {
    address: WebAddress,
}

impl LinkQuestion {
    /// The question whether to open `address`.
    pub(crate) fn new(address: WebAddress) -> Self {
        Self { address }
    }

    /// The address asked about, for opening it once the user agrees.
    pub(crate) fn address(&self) -> &WebAddress {
        &self.address
    }

    /// The site a web page's address leads to, for a line of its own in
    /// the question: the part of an address that says whose page it is,
    /// which a long address or a name written before `@` hides. Cut to
    /// [`SHOWN_CHARS`] characters. `None` for a mail address.
    pub(crate) fn site(&self) -> Option<String> {
        self.address.site().map(shortened)
    }

    /// The address as the question shows it: whole up to [`SHOWN_CHARS`]
    /// characters, and past that its start followed by `...`.
    pub(crate) fn shown(&self) -> String {
        shortened(self.address.as_str())
    }
}

/// `text` whole when it has at most [`SHOWN_CHARS`] characters, else its
/// first [`SHOWN_CHARS`] followed by `...`.
fn shortened(text: &str) -> String {
    match text.char_indices().nth(SHOWN_CHARS) {
        Some((end, _)) => format!("{}{CUT_MARK}", &text[..end]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests;
