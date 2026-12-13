// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `password_form.rs`. Vaults are made in temporary folders
//! with next to no password stretching, so the tests stay fast.

use super::*;
use crate::session::{Effect, Intent, Session};
use pothi_vault::VaultPath;
use tempfile::TempDir;

/// A ticket for opening a vault, as the session hands them out.
fn ticket(session: &mut Session) -> Ticket {
    match session.request(Intent::OpenVault("/vault".into())) {
        Some(Effect::OpenVault { ticket, .. }) => ticket,
        other => panic!("no opening: {other:?}"),
    }
}

fn form(purpose: Purpose) -> PasswordForm {
    PasswordForm::new("/vault".into(), purpose)
}

fn typed(form: &mut PasswordForm, field: Field, text: &str) {
    form.type_in(field, text.to_owned().into());
}

/// Makes an encrypted vault in a new folder under "correct horse", holding
/// one note, and returns its folder and recovery key.
fn made() -> (TempDir, PathBuf, SecretText) {
    let home = TempDir::new().unwrap();
    let folder = home.path().join("vault");
    let password = Password::new("correct horse".to_owned());
    let (vault, key) = Submission::Create(password)
        .open(&folder, Stretching::Minimal)
        .unwrap();
    let plan = VaultPath::new("Plan.md").unwrap();
    vault.create_note(&plan).unwrap();
    vault.overwrite(&plan, "the plan").unwrap();
    (home, folder, key.expect("a new vault's recovery key"))
}

fn text_of(vault: &Vault) -> String {
    vault
        .read(&VaultPath::new("Plan.md").unwrap())
        .unwrap()
        .text
}

#[test]
fn unlocking_asks_for_the_password_alone_and_takes_another_try_when_refused() {
    let mut session = Session::new("");
    let mut form = form(Purpose::Unlock);
    assert_eq!(form.purpose(), Purpose::Unlock);
    assert_eq!(form.folder(), Path::new("/vault"));
    assert_eq!(form.fields(), [Field::Password]);
    assert!(!form.can_submit() && !form.submit(), "nothing is typed");

    typed(&mut form, Field::Password, "guess");
    assert_eq!(form.text(Field::Password), "guess");
    assert!(form.can_submit() && form.submit());
    let first = ticket(&mut session);
    assert!(
        form.take_waiting(Path::new("/elsewhere"), first).is_none(),
        "another folder's opening is not the dialog's"
    );
    assert!(!form.is_working());
    assert!(matches!(
        form.take_waiting(Path::new("/vault"), first),
        Some(Submission::Unlock(_))
    ));
    assert_eq!(form.working(), Some(first));
    assert!(form.is_working() && !form.can_submit() && !form.submit());
    assert!(
        form.take_waiting(Path::new("/vault"), first).is_none(),
        "a submission is handed over once"
    );

    let other = ticket(&mut session);
    form.refused(other);
    assert!(form.is_working() && form.problem().is_none());
    form.refused(first);
    assert!(!form.is_working());
    assert_eq!(form.problem(), Some(Problem::WrongPassword));

    typed(&mut form, Field::Password, "guess again");
    assert_eq!(
        form.problem(),
        None,
        "the problem was about the text before"
    );
    assert!(form.can_submit());
}

#[test]
fn recovering_checks_the_key_and_the_new_password_before_any_work() {
    let key = RecoveryKey::generate().written();
    let mut form = form(Purpose::Recover);
    assert_eq!(
        form.fields(),
        [Field::RecoveryKey, Field::Password, Field::Confirmation]
    );
    typed(&mut form, Field::RecoveryKey, "not a key");
    typed(&mut form, Field::Password, "short");
    assert!(!form.can_submit(), "the repeat is empty");
    typed(&mut form, Field::Confirmation, "other");

    assert!(!form.submit());
    assert_eq!(form.problem(), Some(Problem::NotARecoveryKey));
    typed(&mut form, Field::RecoveryKey, &key);
    assert!(!form.submit());
    assert_eq!(form.problem(), Some(Problem::TooShort));
    typed(&mut form, Field::Password, "eight ch");
    assert!(!form.submit());
    assert_eq!(form.problem(), Some(Problem::Mismatch));
    typed(&mut form, Field::Confirmation, "eight ch");
    assert!(form.submit());
    assert_eq!(form.problem(), None);

    let mut session = Session::new("");
    let ticket = ticket(&mut session);
    assert!(matches!(
        form.take_waiting(Path::new("/vault"), ticket),
        Some(Submission::Recover { .. })
    ));
    form.refused(ticket);
    assert_eq!(form.problem(), Some(Problem::WrongRecoveryKey));
}

#[test]
fn a_new_vault_needs_a_long_enough_password_typed_twice() {
    let mut form = form(Purpose::Create);
    assert_eq!(form.fields(), [Field::Password, Field::Confirmation]);
    typed(&mut form, Field::Password, "seven c");
    typed(&mut form, Field::Confirmation, "seven c");
    assert!(!form.submit());
    assert_eq!(form.problem(), Some(Problem::TooShort));
    // Characters are counted, not bytes.
    typed(&mut form, Field::Password, "पासवर्ड१२");
    typed(&mut form, Field::Confirmation, "पासवर्ड१");
    assert!(!form.submit());
    assert_eq!(form.problem(), Some(Problem::Mismatch));
    typed(&mut form, Field::Confirmation, "पासवर्ड१२");
    assert!(form.submit());

    let mut session = Session::new("");
    let ticket = ticket(&mut session);
    assert!(matches!(
        form.take_waiting(Path::new("/vault"), ticket),
        Some(Submission::Create(_))
    ));
    // Nothing refuses a password that is being set; the dialog only stops
    // waiting.
    form.refused(ticket);
    assert!(!form.is_working() && form.problem().is_none());
}

#[test]
fn the_dialog_shows_what_is_typed_on_request_and_changes_ways_with_empty_fields() {
    let mut form = form(Purpose::Unlock);
    assert!(!form.shows_typed());
    form.toggle_shown();
    assert!(form.shows_typed());
    form.toggle_shown();
    assert!(!form.shows_typed());

    typed(&mut form, Field::Password, "guess");
    assert!(form.submit());
    form.toggle_recovery();
    assert_eq!(form.purpose(), Purpose::Recover);
    assert_eq!(form.folder(), Path::new("/vault"));
    assert_eq!(form.text(Field::Password), "");
    let mut session = Session::new("");
    assert!(
        form.take_waiting(Path::new("/vault"), ticket(&mut session))
            .is_none(),
        "what was submitted the other way is gone"
    );
    form.toggle_recovery();
    assert_eq!(form.purpose(), Purpose::Unlock);

    let mut new = super::PasswordForm::new("/vault".into(), Purpose::Create);
    typed(&mut new, Field::Password, "kept");
    new.toggle_recovery();
    assert_eq!(new.purpose(), Purpose::Create);
    assert_eq!(new.text(Field::Password), "kept");
}

#[test]
fn a_submission_makes_unlocks_and_recovers_a_vault() {
    let (_home, folder, key) = made();
    assert!(key.as_str().starts_with("AGE-SECRET-KEY-PQ-1"));
    let password = |text: &str| Password::new(text.to_owned());

    let (vault, shown) = Submission::Unlock(password("correct horse"))
        .open(&folder, Stretching::Minimal)
        .unwrap();
    assert!(vault.is_encrypted() && shown.is_none());
    assert_eq!(text_of(&vault), "the plan");
    let wrong = Submission::Unlock(password("battery staple"))
        .open(&folder, Stretching::Minimal)
        .err()
        .unwrap();
    assert!(wrong.is_wrong_password());

    let other_key = Submission::Recover {
        key: RecoveryKey::generate(),
        password: password("new words"),
    }
    .open(&folder, Stretching::Minimal)
    .err()
    .unwrap();
    assert!(other_key.is_wrong_recovery_key());
    assert!(
        Submission::Unlock(password("correct horse"))
            .open(&folder, Stretching::Minimal)
            .is_ok(),
        "a refused recovery changes no password"
    );

    let (vault, shown) = Submission::Recover {
        key: RecoveryKey::read(key.as_str()).unwrap(),
        password: password("new words"),
    }
    .open(&folder, Stretching::Minimal)
    .unwrap();
    assert!(shown.is_none());
    assert_eq!(text_of(&vault), "the plan");
    assert!(
        Submission::Unlock(password("correct horse"))
            .open(&folder, Stretching::Minimal)
            .err()
            .unwrap()
            .is_wrong_password()
    );
    assert!(
        Submission::Unlock(password("new words"))
            .open(&folder, Stretching::Minimal)
            .is_ok()
    );

    // A folder that holds something is never made a vault.
    let taken = Submission::Create(password("correct horse"))
        .open(&folder, Stretching::Minimal)
        .err()
        .unwrap();
    assert!(matches!(taken, VaultError::NotEmpty(_)));
}
