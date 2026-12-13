// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `vault_key.rs`. As its child module they reach its
//! private items.

use super::*;

fn password(text: &str) -> Password {
    Password::new(text.to_owned())
}

/// A key locked under "correct horse" with next to no stretching.
fn locked_key() -> (VaultKey, Vec<u8>) {
    let key = VaultKey::generate();
    let locked = key
        .locked(&password("correct horse"), Stretching::Minimal)
        .unwrap();
    (key, locked)
}

/// A recipient no file key can be wrapped for.
struct Refusing;

impl Recipient for Refusing {
    fn wrap_file_key(
        &self,
        _: &age_core::format::FileKey,
    ) -> Result<
        (
            Vec<age_core::format::Stanza>,
            std::collections::HashSet<String>,
        ),
        age::EncryptError,
    > {
        Err(age::EncryptError::MissingRecipients)
    }
}

/// Whether both keys are the same key.
fn same(one: &VaultKey, other: &VaultKey) -> bool {
    one.identity_file() == other.identity_file()
}

#[test]
fn the_password_unlocks_the_key_and_no_other_does() {
    let (key, locked) = locked_key();
    assert!(locked.starts_with(b"age-encryption.org/v1\n-> scrypt "));
    let unlocked = VaultKey::unlock(&locked, &password("correct horse")).unwrap();
    assert!(same(&key, &unlocked));
    for wrong in ["", "correct horse ", "Correct horse", "battery staple"] {
        assert_eq!(
            VaultKey::unlock(&locked, &password(wrong)).err(),
            Some(EncryptionError::WrongPassword),
            "{wrong:?}"
        );
    }
}

#[test]
fn a_locked_key_holds_nothing_readable_and_differs_every_time() {
    let (key, locked) = locked_key();
    let secret = key.identity_file();
    let secret = std::str::from_utf8(&secret).unwrap().trim();
    assert!(secret.starts_with("AGE-SECRET-KEY-PQ-1"));
    assert!(!String::from_utf8_lossy(&locked).contains(&secret[19..40]));
    let again = key
        .locked(&password("correct horse"), Stretching::Minimal)
        .unwrap();
    assert_ne!(locked, again, "a fresh salt and file key each time");
    assert_eq!(format!("{key:?}"), "VaultKey(..)");
}

#[test]
fn every_vault_gets_its_own_key() {
    assert!(!same(&VaultKey::generate(), &VaultKey::generate()));
}

#[test]
fn a_key_locked_at_full_cost_unlocks() {
    let key = VaultKey::generate();
    let locked = key.locked(&password("pw"), Stretching::Full).unwrap();
    let header = String::from_utf8_lossy(&locked[..80]).into_owned();
    assert!(
        header.lines().nth(1).unwrap().ends_with(" 20"),
        "the cost is written into the key file: {header}"
    );
    assert!(same(
        &key,
        &VaultKey::unlock(&locked, &password("pw")).unwrap()
    ));
}

#[test]
fn a_key_file_asking_for_too_much_work_is_refused_unworked() {
    // The header of a key locked at 2^22, one step past the most Pothi
    // works through; the cost is checked before any work is done.
    let (_, locked) = locked_key();
    let text = String::from_utf8_lossy(&locked);
    let costly = text.replacen(" 10\n", " 22\n", 1);
    assert_ne!(costly, text);
    let started = std::time::Instant::now();
    assert_eq!(
        VaultKey::unlock(costly.as_bytes(), &password("correct horse")).err(),
        Some(EncryptionError::TooCostly)
    );
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
}

#[test]
fn bytes_that_are_no_locked_key_are_damaged() {
    let (key, locked) = locked_key();
    let sealed = key.seal("a.md", b"note").unwrap();
    let mut flipped = locked.clone();
    let last = flipped.len() - 1;
    flipped[last] ^= 1;
    for bytes in [
        &b""[..],
        b"# a plain note",
        &locked[..locked.len() / 2],
        &locked[..locked.len() - 1],
        &flipped,
        // A file of the vault is not its key.
        &sealed,
    ] {
        assert_eq!(
            VaultKey::unlock(bytes, &password("correct horse")).err(),
            Some(EncryptionError::Damaged),
            "{} bytes",
            bytes.len()
        );
    }
}

#[test]
fn a_locked_file_that_holds_no_key_is_damaged() {
    let recipient = {
        let mut recipient = scrypt::Recipient::new(password("pw").secret());
        recipient.set_work_factor(Stretching::Minimal.log_n());
        recipient
    };
    for held in [&b"not a key\n"[..], &[0xff, 0xfe][..]] {
        let locked = encrypt(&recipient, held).unwrap();
        assert_eq!(
            VaultKey::unlock(&locked, &password("pw")).err(),
            Some(EncryptionError::Damaged)
        );
    }
}

#[test]
fn the_recovery_key_unlocks_the_key_and_no_other_does() {
    let key = VaultKey::generate();
    let recovery = RecoveryKey::generate();
    let locked = key.locked_for_recovery(&recovery).unwrap();
    assert!(locked.starts_with(b"age-encryption.org/v1\n-> mlkem768x25519 "));
    // As typed back in from paper.
    let typed = RecoveryKey::read(&recovery.written().to_lowercase()).unwrap();
    assert!(same(&key, &VaultKey::recover(&locked, &typed).unwrap()));
    assert_eq!(
        VaultKey::recover(&locked, &RecoveryKey::generate()).err(),
        Some(EncryptionError::WrongRecoveryKey)
    );
    assert_eq!(
        VaultKey::recover(b"nothing", &recovery).err(),
        Some(EncryptionError::Damaged)
    );
    assert_eq!(
        VaultKey::recover(&locked[..locked.len() - 4], &recovery).err(),
        Some(EncryptionError::Damaged)
    );
}

#[test]
fn a_file_is_sealed_with_its_name_and_opened_whole() {
    let key = VaultKey::generate();
    let contents = "# Plan\n\nनमस्ते\n".repeat(20_000);
    let sealed = key.seal("projects/Plan.md", contents.as_bytes()).unwrap();
    assert!(sealed.starts_with(b"age-encryption.org/v1\n-> mlkem768x25519 "));
    let text = String::from_utf8_lossy(&sealed);
    // Looked for whole: the header is base64 text, where a word as short
    // as "Plan" turns up by chance.
    assert!(
        !text.contains("Plan.md") && !text.contains("# Plan"),
        "neither the name nor the text shows"
    );
    let opened = key.open(&sealed).unwrap();
    assert_eq!(opened.name, "projects/Plan.md");
    assert_eq!(opened.contents, contents.as_bytes());
    assert_ne!(
        sealed,
        key.seal("projects/Plan.md", contents.as_bytes()).unwrap(),
        "the same file seals differently each time"
    );
    let empty = key.open(&key.seal("", b"").unwrap()).unwrap();
    assert_eq!((empty.name.as_str(), empty.contents.len()), ("", 0));
}

#[test]
fn a_file_of_another_vault_or_a_changed_file_does_not_open() {
    let key = VaultKey::generate();
    let sealed = key.seal("a.md", &vec![7; 200_000]).unwrap();
    assert_eq!(
        VaultKey::generate().open(&sealed).err(),
        Some(EncryptionError::WrongKey)
    );
    // Changed in the middle of the payload, cut off at a chunk's edge and
    // cut off mid-chunk: age checks every 64 KiB chunk and the ending.
    let mut changed = sealed.clone();
    changed[sealed.len() / 2] ^= 1;
    // Changed in the header's own checksum, the line starting `---`.
    let checksum = sealed.windows(5).position(|w| w == b"\n--- ").unwrap() + 5;
    let mut other_header = sealed.clone();
    other_header[checksum] = if sealed[checksum] == b'A' { b'B' } else { b'A' };
    for bytes in [
        &changed[..],
        &other_header,
        &sealed[..sealed.len() - 1],
        &sealed[..sealed.len() - 70_000],
        &sealed[..300],
        b"",
        b"# a plain note left in the vault",
    ] {
        assert_eq!(
            key.open(bytes).err(),
            Some(EncryptionError::Damaged),
            "{} bytes",
            bytes.len()
        );
    }
}

#[test]
fn a_file_grows_by_about_two_kilobytes_however_long_it_is() {
    // The header holds the wrapped file key (1.5 KB for the post-quantum
    // key) and a filler line of random length age adds; each 64 KiB chunk
    // of contents adds 16 bytes.
    let key = VaultKey::generate();
    for contents in [&b"note"[..], &vec![0; 1 << 20]] {
        let sealed = key.seal("a.md", contents).unwrap();
        let growth = sealed.len() - SealedFile::plaintext("a.md", contents).len();
        assert!((1_500..2_600).contains(&growth), "{growth} bytes");
    }
}

#[test]
fn encrypting_that_fails_says_so_and_gives_no_bytes() {
    assert_eq!(
        encrypt(&Refusing, b"note").err(),
        Some(EncryptionError::Sealing)
    );
}

#[test]
fn an_age_file_that_is_no_file_of_a_vault_is_damaged() {
    let key = VaultKey::generate();
    let other = encrypt(&key.identity.to_public(), b"just some text").unwrap();
    assert_eq!(key.open(&other).err(), Some(EncryptionError::Damaged));
}

#[test]
fn a_key_survives_being_locked_both_ways_and_still_opens_its_files() {
    let key = VaultKey::generate();
    let recovery = RecoveryKey::generate();
    let sealed = key.seal("a.md", b"note").unwrap();
    let by_password = VaultKey::unlock(
        &key.locked(&password("pw"), Stretching::Minimal).unwrap(),
        &password("pw"),
    )
    .unwrap();
    let by_recovery =
        VaultKey::recover(&key.locked_for_recovery(&recovery).unwrap(), &recovery).unwrap();
    assert_eq!(by_password.open(&sealed).unwrap().contents, b"note");
    assert_eq!(by_recovery.open(&sealed).unwrap().contents, b"note");
}

/// Counts the bytes read through it.
struct Counted<'a>(&'a [u8], usize);
impl Read for Counted<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let read = self.0.read(buffer)?;
        self.1 += read;
        Ok(read)
    }
}

/// A reader that fails.
struct Broken;
impl Read for Broken {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        Err(std::io::ErrorKind::PermissionDenied.into())
    }
}

#[test]
fn a_name_is_told_from_the_start_of_a_file_alone() {
    let key = VaultKey::generate();
    let image = vec![7_u8; 300_000];
    let sealed = key.seal("photos/Sunset.png", &image).unwrap();

    let mut counted = Counted(&sealed, 0);
    assert_eq!(key.name_of(&mut counted).unwrap(), "photos/Sunset.png");
    assert!(
        counted.1 < 80_000,
        "{} of {} bytes read",
        counted.1,
        sealed.len()
    );

    // The rest of the file is not looked at: cut off or changed further
    // on, it still tells its name, and does not open.
    let cut = &sealed[..sealed.len() - 10_000];
    assert_eq!(key.name_of(cut).unwrap(), "photos/Sunset.png");
    assert_eq!(key.open(cut), Err(EncryptionError::Damaged));
    let mut changed = sealed.clone();
    let last = changed.len() - 1;
    changed[last] ^= 1;
    assert_eq!(
        key.name_of(changed.as_slice()).unwrap(),
        "photos/Sunset.png"
    );
    assert_eq!(key.open(&changed), Err(EncryptionError::Damaged));

    // A short file, and one with no contents, tell theirs too.
    for (name, contents) in [
        ("Plan.md", &b"plan"[..]),
        ("projects", &b""[..]),
        ("", &b""[..]),
    ] {
        let sealed = key.seal(name, contents).unwrap();
        assert_eq!(key.name_of(sealed.as_slice()).unwrap(), name);
    }
}

#[test]
fn a_name_is_not_told_from_wrong_or_changed_bytes() {
    let key = VaultKey::generate();
    let sealed = key.seal("Plan.md", &vec![7_u8; 100_000]).unwrap();

    let other = VaultKey::generate();
    assert_eq!(
        other.name_of(sealed.as_slice()),
        Err(EncryptionError::WrongKey)
    );
    assert_eq!(
        key.name_of(&b"# a plain note"[..]),
        Err(EncryptionError::Damaged)
    );
    assert_eq!(key.name_of(&b""[..]), Err(EncryptionError::Damaged));

    // A byte changed in the part the name lies in.
    let header_end = sealed
        .windows(4)
        .position(|bytes| bytes == b"\n---")
        .unwrap();
    let mut changed = sealed.clone();
    changed[header_end + 200] ^= 1;
    assert_eq!(
        key.name_of(changed.as_slice()),
        Err(EncryptionError::Damaged)
    );
    // A file cut off inside that part.
    let cut = &sealed[..header_end + 200];
    assert_eq!(key.name_of(cut), Err(EncryptionError::Damaged));

    // A name longer than the part read is not told.
    let long = "n".repeat(70_000);
    let sealed = key.seal(&long, b"").unwrap();
    assert_eq!(
        key.name_of(sealed.as_slice()),
        Err(EncryptionError::Damaged)
    );
    assert_eq!(key.open(&sealed).unwrap().name, long);

    assert_eq!(key.name_of(Broken), Err(EncryptionError::Damaged));
}
