// SPDX-License-Identifier: MIT OR Apache-2.0

//! Measures what an encrypted vault costs on disk at scale: making one,
//! sealing every note, unlocking, and opening every sealed file, which is
//! how an unlocked vault learns which note is under which random name.
//!
//! Run with `cargo bench -p pothi-vault`. It prints timings and asserts
//! nothing, because timings vary by machine. Each vault is written to a
//! fresh temporary folder, so the operating system's file cache is warm.

use pothi_encryption::{Password, Stretching};
use pothi_vault::SealedFolder;
use std::fmt::Write as _;
use std::time::Instant;

/// The sizes of the generated vaults, in notes.
const SIZES: [usize; 2] = [5_000, 20_000];

fn main() {
    let password = Password::new("correct horse battery staple".to_owned());
    for notes in SIZES {
        let home = tempfile::TempDir::new().expect("a temporary folder");
        let root = home.path().join("vault");

        let started = Instant::now();
        let (folder, _) =
            SealedFolder::create(&root, &password, Stretching::Full).expect("a new vault");
        let created = started.elapsed();

        let mut text = String::from("# A note\n\n");
        for line in 0..40 {
            let _ = writeln!(text, "Some **text** on line {line} with a [[Note {line}]].");
        }
        let started = Instant::now();
        for number in 0..notes {
            let path = format!("area {}/Note {number}.md", number % 50);
            folder.add(&path, text.as_bytes()).expect("a sealed note");
        }
        let added = started.elapsed();
        drop(folder);

        let started = Instant::now();
        let folder = SealedFolder::unlock(&root, &password).expect("the vault unlocks");
        let unlocked = started.elapsed();

        let started = Instant::now();
        let names = folder.names().expect("the sealed files list");
        let listed = started.elapsed();

        let started = Instant::now();
        let mut bytes = 0;
        for name in &names {
            bytes += folder
                .read(name)
                .expect("a sealed note opens")
                .0
                .contents
                .len();
        }
        let opened = started.elapsed();

        let started = Instant::now();
        let (_, fingerprint) = folder.read(&names[0]).expect("a sealed note opens");
        folder
            .replace(
                &names[0],
                "area 0/Note 0.md",
                text.as_bytes(),
                Some(fingerprint),
            )
            .expect("a sealed note saves");
        let saved = started.elapsed();

        println!("{notes} sealed notes of {} bytes:", text.len());
        println!("  create the vault (password stretched)   {created:>10.2?}");
        println!("  seal and write every note (synced)      {added:>10.2?}");
        println!("  unlock (password stretched)             {unlocked:>10.2?}");
        println!("  list the sealed files                   {listed:>10.2?}");
        println!(
            "  open every file ({} MiB)                 {opened:>10.2?}",
            bytes / (1024 * 1024)
        );
        println!("  read and save one note                  {saved:>10.2?}");
    }
}
