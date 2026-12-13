// SPDX-License-Identifier: MIT OR Apache-2.0

//! Measures what an encrypted vault costs beside a plain one of the same
//! notes: making it, writing every note, unlocking, the first listing
//! (which opens every file to learn its name), a listing after that, and
//! reading and saving a note.
//!
//! Run with `cargo bench -p pothi-vault`. It prints timings and asserts
//! nothing, because timings vary by machine. Each vault is written to a
//! fresh temporary folder, so the operating system's file cache is warm.

use pothi_vault::{Password, Stretching, Vault, VaultPath};
use std::fmt::Write as _;
use std::time::{Duration, Instant};

/// The sizes of the generated vaults, in notes.
const SIZES: [usize; 2] = [5_000, 20_000];

/// How many folders the notes are spread over.
const FOLDERS: usize = 50;

fn main() {
    let password = Password::new("correct horse battery staple".to_owned());
    let mut text = String::from("# A note\n\n");
    for line in 0..40 {
        let _ = writeln!(text, "Some **text** on line {line} with a [[Note {line}]].");
    }
    large_files(&password);
    for notes in SIZES {
        let home = tempfile::TempDir::new().expect("a temporary folder");

        let plain_folder = home.path().join("plain");
        std::fs::create_dir(&plain_folder).expect("a folder");
        let plain = Vault::open(&plain_folder).expect("a plain vault");
        let plain_written = filled(&plain, notes, &text);
        let plain_timings = measured(&plain, || Vault::open(&plain_folder).expect("it opens"));

        let folder = home.path().join("encrypted");
        let started = Instant::now();
        let (vault, _) = Vault::create_encrypted(&folder, &password, Stretching::Full)
            .expect("a new encrypted vault");
        let created = started.elapsed();
        let written = filled(&vault, notes, &text);
        drop(vault);
        let started = Instant::now();
        let vault = Vault::unlock(&folder, &password).expect("the vault unlocks");
        let unlocked = started.elapsed();
        let timings = measured(&vault, || {
            Vault::unlock(&folder, &password).expect("the vault unlocks")
        });

        println!(
            "{notes} notes of {} bytes in {FOLDERS} folders:",
            text.len()
        );
        println!("                                    encrypted       plain");
        println!("  create (password stretched)      {created:>10.2?}");
        println!("  unlock (password stretched)      {unlocked:>10.2?}");
        println!("  write every note (synced)        {written:>10.2?}  {plain_written:>10.2?}");
        let rows = [
            "first listing after opening",
            "listing again",
            "read one note",
            "save one note",
        ];
        for (row, (sealed, plain)) in rows.iter().zip(timings.iter().zip(&plain_timings)) {
            println!("  {row:<32} {sealed:>10.2?}  {plain:>10.2?}");
        }
    }
}

/// Times the first listing of an encrypted vault of a few large files,
/// which must cost no more than as many small ones.
fn large_files(password: &Password) {
    const FILES: usize = 100;
    const BYTES: usize = 2 * 1024 * 1024;
    let home = tempfile::TempDir::new().expect("a temporary folder");
    let folder = home.path().join("large");
    let (vault, _) =
        Vault::create_encrypted(&folder, password, Stretching::Minimal).expect("a new vault");
    let text = "x".repeat(BYTES);
    for number in 0..FILES {
        let path = VaultPath::new(&format!("Large {number}.md")).expect("a path");
        vault.create_note(&path).expect("a new note");
        vault.overwrite(&path, &text).expect("a saved note");
    }
    drop(vault);
    let vault = Vault::unlock(&folder, password).expect("the vault unlocks");
    let started = Instant::now();
    let tree = vault.scan().expect("the vault lists");
    let listed = started.elapsed();
    println!(
        "{} files of {} MiB, encrypted: first listing {listed:.2?}",
        tree.entries().len(),
        BYTES / (1024 * 1024)
    );
}

/// Fills `vault` with `notes` notes holding `text`, and tells how long it
/// took.
fn filled(vault: &Vault, notes: usize, text: &str) -> Duration {
    let started = Instant::now();
    for folder in 0..FOLDERS {
        let folder = VaultPath::new(&format!("area {folder}")).expect("a path");
        vault.create_folder(&folder).expect("a folder");
    }
    for number in 0..notes {
        let path =
            VaultPath::new(&format!("area {}/Note {number}.md", number % FOLDERS)).expect("a path");
        vault.create_note(&path).expect("a new note");
        vault.overwrite(&path, text).expect("a saved note");
    }
    started.elapsed()
}

/// How long a first listing, a second listing, a read and a save take, on
/// the vault `open` gives, which has listed nothing yet.
fn measured(written: &Vault, open: impl Fn() -> Vault) -> [Duration; 4] {
    // The vault that wrote the notes knows their names; a new one does not.
    drop(written.clone());
    let vault = open();
    let started = Instant::now();
    let tree = vault.scan().expect("the vault lists");
    let first = started.elapsed();
    let started = Instant::now();
    let again = vault.scan().expect("the vault lists");
    let second = started.elapsed();
    assert_eq!(tree.entries().len(), again.entries().len());

    let note = VaultPath::new("area 0/Note 0.md").expect("a path");
    let started = Instant::now();
    let read = vault.read(&note).expect("the note reads");
    let reading = started.elapsed();
    let started = Instant::now();
    vault
        .write(&note, &read.text, read.fingerprint)
        .expect("the note saves");
    let saving = started.elapsed();
    [first, second, reading, saving]
}
