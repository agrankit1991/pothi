// SPDX-License-Identifier: MIT OR Apache-2.0

//! Measures what the index costs on a large vault: reading and indexing
//! every note, which Pothi does again whenever files change, and listing one
//! note's backlinks, which resolves every link in the vault.
//!
//! Run with `cargo bench -p pothi-index`. It prints timings and asserts
//! nothing, because timings vary by machine. The vault is written to a fresh
//! temporary folder, so the operating system's file cache is warm, as it is
//! for a vault in use.

use pothi_index::Index;
use pothi_vault::{Vault, VaultPath};
use std::fmt::Write as _;
use std::fs;
use std::time::Instant;

const NOTES: usize = 5_000;

fn main() {
    let folder = tempfile::TempDir::new().expect("a temporary folder");
    for number in 0..NOTES {
        let dir = folder.path().join(format!("area {}", number % 50));
        fs::create_dir_all(&dir).expect("a folder in the temporary vault");
        let mut text = format!("# Note {number}\n\n");
        for line in 0..40 {
            let target = (number * 7 + line * 13) % NOTES;
            let _ = writeln!(
                text,
                "Some **text** on line {line} with a [[Note {target}]] and a #tag{}.",
                line % 10
            );
        }
        fs::write(dir.join(format!("Note {number}.md")), text)
            .expect("a note in the temporary vault");
    }
    let vault = Vault::open(folder.path()).expect("the temporary vault opens");

    let started = Instant::now();
    let tree = vault.scan().expect("the temporary vault lists");
    let scanned = started.elapsed();
    let started = Instant::now();
    let index = Index::read(&vault, &tree);
    let read = started.elapsed();
    let note = VaultPath::new("area 0/Note 0.md").expect("a valid path");
    let started = Instant::now();
    let backlinks = index.backlinks(&note).len();
    let listed = started.elapsed();

    println!("{NOTES} notes of 40 lines, 40 links each:");
    println!("  scan            {scanned:>10.2?}");
    println!("  read and index  {read:>10.2?}");
    println!("  backlinks ({backlinks:>3})  {listed:>10.2?}");
}
