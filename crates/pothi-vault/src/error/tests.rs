// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `error.rs`.

use super::*;

#[test]
fn a_failure_is_told_without_what_it_happened_to() {
    let name = || "projects/Secret.md".to_owned();
    let denied = || io::Error::from(io::ErrorKind::PermissionDenied);
    let errors = [
        VaultError::NotAFolder(name()),
        VaultError::OutsideVault(name()),
        VaultError::Symlink(name()),
        VaultError::NotAFile(name()),
        VaultError::ReadOnly(name()),
        VaultError::Changed(name()),
        VaultError::Deleted(name()),
        VaultError::Exists(name()),
        VaultError::IntoItself(name()),
        VaultError::NotText(name()),
        VaultError::TooLarge(name()),
        VaultError::NotEmpty(name()),
        VaultError::Encrypted(name()),
        VaultError::NotEncrypted(name()),
        VaultError::Trash {
            path: name(),
            reason: "the trash is full".to_owned(),
        },
        VaultError::Encryption {
            name: name(),
            source: EncryptionError::Damaged,
        },
        VaultError::io(name(), denied()),
    ];
    for error in errors {
        let told = error.without_subject();
        assert!(!told.contains("Secret"), "{told}");
        assert!(
            !told.is_empty() && !told.starts_with([' ', ':']),
            "{told:?}"
        );
        assert!(error.to_string().ends_with(&told), "{error}");
    }
    assert_eq!(
        VaultError::ReadOnly(name()).without_subject(),
        "is read-only"
    );
    assert_eq!(
        VaultError::io(name(), denied()).without_subject(),
        denied().to_string()
    );
    let watch = VaultError::Watch("too many watches".to_owned());
    assert_eq!(watch.without_subject(), watch.to_string());
}
