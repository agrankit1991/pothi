// SPDX-License-Identifier: MIT OR Apache-2.0

//! The password that locks a vault's key, and how hard locking makes it to
//! guess.

use age::secrecy::SecretString;

/// A vault's password as the user typed it, held so that it is wiped from
/// memory when dropped and never printed.
pub struct Password(SecretString);

impl Password {
    /// Takes the typed text as the password, exactly: spaces and case
    /// count.
    #[must_use]
    pub fn new(typed: String) -> Self {
        Self(SecretString::from(typed))
    }

    /// The secret, for the one use it has: deriving a key.
    pub(crate) fn secret(&self) -> SecretString {
        self.0.clone()
    }
}

impl std::fmt::Debug for Password {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Password(..)")
    }
}

/// How much work turning a password into a key takes, which is what each
/// guess at the password costs whoever holds a copy of the vault. The
/// work is scrypt's, and the cost is written into the locked key, so a key
/// unlocks wherever it is taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stretching {
    /// Scrypt at 2^20: 1 GiB of memory and about a second per guess (1.3 s
    /// on the laptop it was chosen on, 2026-12-13). What every vault
    /// holding real notes uses.
    Full,
    /// Scrypt at 2^10, about a millisecond, so tests that lock and unlock
    /// keys stay fast. A key locked this way falls to guessing at once;
    /// never for real notes.
    Minimal,
}

impl Stretching {
    /// The scrypt cost as a power of two.
    pub(crate) fn log_n(self) -> u8 {
        match self {
            Self::Full => 20,
            Self::Minimal => 10,
        }
    }
}

/// The highest scrypt cost Pothi works through to unlock a key, as a power
/// of two: 2^21 takes 2 GiB of memory, twice [`Stretching::Full`]. A key
/// file asking for more is refused, so a crafted one can't stall Pothi or
/// exhaust its memory.
pub(crate) const MOST_LOG_N: u8 = 21;

#[cfg(test)]
mod tests;
