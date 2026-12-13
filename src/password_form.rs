// SPDX-License-Identifier: MIT OR Apache-2.0

//! The dialog that asks for an encrypted vault's password (D56): to unlock
//! a vault, to get back into one with its recovery key, or to make a new
//! one. The dialog's state and its checks live here; `app.rs` draws it.

use crate::secret_text::SecretText;
use crate::session::Ticket;
use pothi_vault::{Password, RecoveryKey, Stretching, Vault, VaultError};
use std::path::{Path, PathBuf};

/// The fewest characters a new password may have. A short password falls
/// to guessing however slowly each guess is made.
pub(crate) const MIN_PASSWORD_CHARS: usize = 8;

/// What the dialog is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Purpose {
    /// Unlock a vault with its password.
    Unlock,
    /// Unlock a vault with its recovery key and give it a new password.
    Recover,
    /// Make a new encrypted vault under a new password.
    Create,
}

/// A field of the dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Field {
    /// The vault's password, or the new one.
    Password,
    /// The new password, typed again.
    Confirmation,
    /// The vault's recovery key.
    RecoveryKey,
}

/// Why the dialog can't go ahead with what was typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Problem {
    /// The password is not the vault's.
    WrongPassword,
    /// The recovery key is not the vault's.
    WrongRecoveryKey,
    /// What was typed is no recovery key at all.
    NotARecoveryKey,
    /// The new password has under [`MIN_PASSWORD_CHARS`] characters.
    TooShort,
    /// The new password and its repeat differ.
    Mismatch,
}

/// What the user typed, checked, for the work that opens the vault.
pub(crate) enum Submission {
    /// Unlock the vault with its password.
    Unlock(Password),
    /// Unlock the vault with its recovery key, then lock its key under a
    /// new password.
    Recover {
        /// The vault's recovery key.
        key: RecoveryKey,
        /// The password the vault opens with from now on.
        password: Password,
    },
    /// Make the vault, locked under this password.
    Create(Password),
}

impl Submission {
    /// Opens `folder` as the submission says, returning the vault and, for
    /// a vault just made, the recovery key to show once. `stretching` is
    /// how hard a new password is made to guess; an existing password
    /// keeps the stretching it was set with. Runs off the UI thread: a
    /// password costs about a second by design.
    ///
    /// # Errors
    ///
    /// Why the vault did not open: a wrong password or recovery key
    /// ([`VaultError::is_wrong_password`],
    /// [`VaultError::is_wrong_recovery_key`]), a folder that is no vault or
    /// is not empty, or a failure on disk.
    pub(crate) fn open(
        self,
        folder: &Path,
        stretching: Stretching,
    ) -> Result<(Vault, Option<SecretText>), VaultError> {
        match self {
            Self::Unlock(password) => Ok((Vault::unlock(folder, &password)?, None)),
            Self::Recover { key, password } => {
                let vault = Vault::recover(folder, &key)?;
                vault.set_password(&password, stretching)?;
                Ok((vault, None))
            }
            Self::Create(password) => {
                let (vault, recovery) = Vault::create_encrypted(folder, &password, stretching)?;
                Ok((vault, Some(recovery.written().into())))
            }
        }
    }
}

/// The dialog's state: what it is for, what was typed, and the work it is
/// waiting on.
pub(crate) struct PasswordForm {
    folder: PathBuf,
    purpose: Purpose,
    password: SecretText,
    confirmation: SecretText,
    recovery_key: SecretText,
    /// Whether the fields show what is typed.
    shows_typed: bool,
    problem: Option<Problem>,
    /// What was submitted, until the session clears the way for it.
    waiting: Option<Submission>,
    /// The opening the dialog waits on, while the vault is being opened.
    working: Option<Ticket>,
}

impl PasswordForm {
    /// A dialog for the vault at `folder`, with nothing typed.
    pub(crate) fn new(folder: PathBuf, purpose: Purpose) -> Self {
        Self {
            folder,
            purpose,
            password: SecretText::default(),
            confirmation: SecretText::default(),
            recovery_key: SecretText::default(),
            shows_typed: false,
            problem: None,
            waiting: None,
            working: None,
        }
    }

    /// The vault's folder.
    pub(crate) fn folder(&self) -> &Path {
        &self.folder
    }

    /// What the dialog is for.
    pub(crate) fn purpose(&self) -> Purpose {
        self.purpose
    }

    /// What is typed in `field`.
    pub(crate) fn text(&self, field: Field) -> &str {
        match field {
            Field::Password => self.password.as_str(),
            Field::Confirmation => self.confirmation.as_str(),
            Field::RecoveryKey => self.recovery_key.as_str(),
        }
    }

    /// The fields the dialog shows, in order.
    pub(crate) fn fields(&self) -> &'static [Field] {
        match self.purpose {
            Purpose::Unlock => &[Field::Password],
            Purpose::Recover => &[Field::RecoveryKey, Field::Password, Field::Confirmation],
            Purpose::Create => &[Field::Password, Field::Confirmation],
        }
    }

    /// Whether the fields show what is typed.
    pub(crate) fn shows_typed(&self) -> bool {
        self.shows_typed
    }

    /// What to tell the user about what was typed, if anything.
    pub(crate) fn problem(&self) -> Option<Problem> {
        self.problem
    }

    /// Whether the vault is being opened with what was typed.
    pub(crate) fn is_working(&self) -> bool {
        self.working.is_some()
    }

    /// Takes in what the user typed in `field`. A problem shown about the
    /// text before goes: it no longer speaks for what is typed.
    pub(crate) fn type_in(&mut self, field: Field, text: SecretText) {
        match field {
            Field::Password => self.password = text,
            Field::Confirmation => self.confirmation = text,
            Field::RecoveryKey => self.recovery_key = text,
        }
        self.problem = None;
    }

    /// Shows what is typed, or hides it again.
    pub(crate) fn toggle_shown(&mut self) {
        self.shows_typed = !self.shows_typed;
    }

    /// Goes from the password to the recovery key, or back, starting with
    /// empty fields. A dialog for a new vault stays as it is: a vault not
    /// yet made has no recovery key.
    pub(crate) fn toggle_recovery(&mut self) {
        let purpose = match self.purpose {
            Purpose::Unlock => Purpose::Recover,
            Purpose::Recover => Purpose::Unlock,
            Purpose::Create => return,
        };
        *self = Self::new(std::mem::take(&mut self.folder), purpose);
    }

    /// Whether every field shown has something in it and no work is under
    /// way, so the dialog's button can be pressed.
    pub(crate) fn can_submit(&self) -> bool {
        !self.is_working()
            && self
                .fields()
                .iter()
                .all(|field| !self.text(*field).is_empty())
    }

    /// Checks what was typed and, when it can be tried, keeps it for
    /// [`take_waiting`](Self::take_waiting) and returns `true`. Otherwise
    /// [`problem`](Self::problem) says what to fix, or a field is empty.
    pub(crate) fn submit(&mut self) -> bool {
        if !self.can_submit() {
            return false;
        }
        match self.checked() {
            Ok(submission) => {
                self.problem = None;
                self.waiting = Some(submission);
                true
            }
            Err(problem) => {
                self.problem = Some(problem);
                false
            }
        }
    }

    /// What the typed text asks for, or what is wrong with it.
    fn checked(&self) -> Result<Submission, Problem> {
        let password = || Password::new(self.password.as_str().to_owned());
        if self.purpose == Purpose::Unlock {
            return Ok(Submission::Unlock(password()));
        }
        let key = match self.purpose {
            Purpose::Recover => Some(
                RecoveryKey::read(self.recovery_key.as_str())
                    .map_err(|_| Problem::NotARecoveryKey)?,
            ),
            _ => None,
        };
        if self.password.as_str().chars().count() < MIN_PASSWORD_CHARS {
            return Err(Problem::TooShort);
        }
        if self.password != self.confirmation {
            return Err(Problem::Mismatch);
        }
        Ok(match key {
            Some(key) => Submission::Recover {
                key,
                password: password(),
            },
            None => Submission::Create(password()),
        })
    }

    /// Hands over what was submitted for the work that opens `folder`
    /// under `ticket`, and waits on that work. `None` when the dialog is
    /// for another folder or nothing was submitted.
    pub(crate) fn take_waiting(&mut self, folder: &Path, ticket: Ticket) -> Option<Submission> {
        if folder != self.folder {
            return None;
        }
        let submission = self.waiting.take()?;
        self.working = Some(ticket);
        Some(submission)
    }

    /// The opening the dialog waits on, for the app to call off when the
    /// dialog closes.
    pub(crate) fn working(&self) -> Option<Ticket> {
        self.working
    }

    /// Takes in that the opening under `ticket` was refused: the password
    /// or recovery key is not the vault's. The dialog says so and takes
    /// another try. A refusal of any other opening changes nothing.
    pub(crate) fn refused(&mut self, ticket: Ticket) {
        if self.working != Some(ticket) {
            return;
        }
        self.working = None;
        self.problem = match self.purpose {
            Purpose::Unlock => Some(Problem::WrongPassword),
            Purpose::Recover => Some(Problem::WrongRecoveryKey),
            Purpose::Create => None,
        };
    }
}

#[cfg(test)]
mod tests;
