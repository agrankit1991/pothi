// SPDX-License-Identifier: MIT OR Apache-2.0

//! Text nobody else may see: a password as it is typed and a recovery key
//! as it is shown (D56). Messages carry both between the dialogs and the
//! app, so the type keeps them out of anything that prints a message.

use zeroize::Zeroizing;

/// A password or recovery key on its way through the app. Its memory is
/// wiped when it is dropped, and `Debug` prints no character of it.
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct SecretText(Zeroizing<String>);

impl SecretText {
    /// The text itself, for the field that shows it and the check that
    /// reads it.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<String> for SecretText {
    fn from(text: String) -> Self {
        Self(Zeroizing::new(text))
    }
}

impl From<Zeroizing<String>> for SecretText {
    fn from(text: Zeroizing<String>) -> Self {
        Self(text)
    }
}

impl std::fmt::Debug for SecretText {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("SecretText(..)")
    }
}

#[cfg(test)]
mod tests;
