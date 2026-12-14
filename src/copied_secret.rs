// SPDX-License-Identifier: MIT OR Apache-2.0
//! A secret the user copied to the clipboard, and when it comes off again
//! (D70): a new vault's recovery key stays there for half a minute, long
//! enough to paste it into a password manager, so it does not wait on the
//! clipboard for whichever program reads it next.

use crate::secret_text::SecretText;
use std::time::{Duration, Instant};

/// How long a copied secret stays on the clipboard.
pub(crate) const HOLD: Duration = Duration::from_secs(30);

/// The secret Pothi put on the clipboard, if any, and how far taking it
/// off has come.
#[derive(Debug, Default)]
pub(crate) struct CopiedSecret(State);

#[derive(Debug, Default)]
enum State {
    /// Nothing of Pothi's waits on the clipboard.
    #[default]
    Clear,
    /// The secret is on the clipboard until the moment.
    Held { secret: SecretText, until: Instant },
    /// The time is up, and the clipboard is being read to see whether it
    /// still holds the secret.
    Checking(SecretText),
}

impl CopiedSecret {
    /// Notes that `secret` went onto the clipboard at `now`; it is due off
    /// [`HOLD`] later. A secret copied again starts its time over.
    pub(crate) fn copied(&mut self, secret: SecretText, now: Instant) {
        self.0 = State::Held {
            secret,
            until: now + HOLD,
        };
    }

    /// Whether a secret waits for its time to run out, so the shell keeps
    /// a timer going only then.
    pub(crate) fn is_held(&self) -> bool {
        matches!(self.0, State::Held { .. })
    }

    /// Whether the held secret's time is up at `now`. It answers `true`
    /// once: the caller reads the clipboard and hands what it finds to
    /// [`CopiedSecret::checked`].
    pub(crate) fn is_due(&mut self, now: Instant) -> bool {
        match std::mem::take(&mut self.0) {
            State::Held { secret, until } if now >= until => {
                self.0 = State::Checking(secret);
                true
            }
            state => {
                self.0 = state;
                false
            }
        }
    }

    /// Whether to empty the clipboard, given the text read from it once
    /// the time was up (`None` when no text could be read). It is left
    /// alone only when it shows other text, which the user copied since.
    /// A clipboard that can't be read may still hold the secret (on
    /// Wayland a window without the keyboard is shown nothing of it), so
    /// it is emptied. A read no due secret asked for empties nothing.
    pub(crate) fn checked(&mut self, clipboard: Option<&SecretText>) -> bool {
        match std::mem::take(&mut self.0) {
            State::Checking(secret) => {
                clipboard.is_none_or(|found| found.as_str().is_empty() || *found == secret)
            }
            state => {
                self.0 = state;
                false
            }
        }
    }
}

#[cfg(test)]
mod tests;
