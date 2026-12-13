// SPDX-License-Identifier: MIT OR Apache-2.0

//! Measures what the index costs on large vaults: listing the vault,
//! reading and indexing every note, reading it again after a change (which
//! Pothi does whenever files change, sharing what stayed the same with the
//! index before), and listing one note's backlinks.
//!
//! Run with `cargo bench -p pothi-index`. It prints timings and asserts
//! nothing, because timings vary by machine. Each vault is written to a
//! fresh temporary folder, so the operating system's file cache is warm,
//! as it is for a vault in use.
//!
//! `POTHI_BENCH_VAULT=<folder>` also measures a real folder. It is only
//! listed and read: the probe writes nothing there, so the readings after a
//! changed note and a new note are taken on the generated vaults alone.

use pothi_index::Index;
use pothi_vault::{EntryKind, Vault, VaultPath};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::time::Instant;

/// The sizes of the generated vaults, in notes.
const SIZES: [usize; 3] = [5_000, 20_000, 50_000];

fn main() {
    for notes in SIZES {
        let folder = tempfile::TempDir::new().expect("a temporary folder");
        for number in 0..notes {
            let dir = folder.path().join(format!("area {}", number % 50));
            fs::create_dir_all(&dir).expect("a folder in the temporary vault");
            let mut text = format!("# Note {number}\n\n");
            for line in 0..40 {
                let target = (number * 7 + line * 13) % notes;
                let _ = writeln!(
                    text,
                    "Some **text** on line {line} with a [[Note {target}]] and a #tag{}.",
                    line % 10
                );
            }
            fs::write(dir.join(format!("Note {number}.md")), text)
                .expect("a note in the temporary vault");
        }
        println!("{notes} notes of 40 lines, 40 links each:");
        measure(folder.path(), Some("area 0/Note 0.md"));
        measure_changes(folder.path(), "area 0/Note 0.md");
    }
    if let Some(folder) = std::env::var_os("POTHI_BENCH_VAULT") {
        println!("the folder in POTHI_BENCH_VAULT:");
        measure(Path::new(&folder), None);
    }
}

/// Lists, reads and indexes the vault in `folder`, then lists the
/// backlinks of `note`, or of the vault's first note.
fn measure(folder: &Path, note: Option<&str>) {
    let vault = Vault::open(folder).expect("the vault opens");
    let started = Instant::now();
    let tree = vault.scan().expect("the vault lists");
    let scanned = started.elapsed();
    let notes = tree
        .entries()
        .iter()
        .filter(|entry| entry.kind == EntryKind::Note)
        .count();
    let started = Instant::now();
    let index = Index::read(&vault, &tree, &Index::default());
    let read = started.elapsed();
    let started = Instant::now();
    let again = Index::read(&vault, &tree, &index);
    let read_again = started.elapsed();
    drop(again);
    // The same work in its parts, to show where the time goes.
    let started = Instant::now();
    let texts: Vec<(VaultPath, String)> = tree
        .entries()
        .iter()
        .filter(|entry| entry.kind == EntryKind::Note)
        .map(|entry| {
            let text = vault
                .read(&entry.path)
                .map_or_else(|_| String::new(), |note| note.text);
            (entry.path.clone(), text)
        })
        .collect();
    let from_disk = started.elapsed();
    let bytes: usize = texts.iter().map(|(_, text)| text.len()).sum();
    let started = Instant::now();
    let links: usize = texts
        .iter()
        .map(|(_, text)| pothi_markdown::outline(text).links.len())
        .sum();
    let outlined = started.elapsed();
    let started = Instant::now();
    drop(Index::new(texts));
    let indexed = started.elapsed();
    let first = tree
        .entries()
        .iter()
        .find(|entry| entry.kind == EntryKind::Note)
        .map(|entry| entry.path.clone());
    let note = note
        .map(|path| VaultPath::new(path).expect("a valid path"))
        .or(first);
    println!(
        "  scan ({} entries, {notes} notes)  {scanned:>10.2?}",
        tree.entries().len()
    );
    println!("  read and index  {read:>10.2?}");
    println!(
        "    reading {} MiB from disk     {from_disk:>10.2?}",
        bytes / (1024 * 1024)
    );
    println!("    outlining ({links} links)  {outlined:>10.2?}");
    println!("    indexing from text (outlining again, resolving links)  {indexed:>10.2?}");
    println!("  read and index again, nothing changed  {read_again:>10.2?}");
    if let Some(note) = note {
        let started = Instant::now();
        let backlinks = index.backlinks(&note).len();
        let listed = started.elapsed();
        println!("  backlinks ({backlinks:>3})  {listed:>10.2?}");
    }
}

/// Reads the generated vault in `folder` again after one note's text
/// changed, and again after a note was added, each time handing over the
/// index read before.
fn measure_changes(folder: &Path, note: &str) {
    let vault = Vault::open(folder).expect("the vault opens");
    let index = Index::read(
        &vault,
        &vault.scan().expect("the vault lists"),
        &Index::default(),
    );
    let mut text = fs::read_to_string(folder.join(note)).expect("the note reads");
    text.push_str("\nOne more line with a [[Note 1]].\n");
    fs::write(folder.join(note), text).expect("the note writes");
    let started = Instant::now();
    let tree = vault.scan().expect("the vault lists");
    let changed = Index::read(&vault, &tree, &index);
    println!(
        "  list, read and index again, one note changed  {:>10.2?}",
        started.elapsed()
    );
    fs::write(folder.join("A new note.md"), "[[Note 2]]").expect("a new note writes");
    let started = Instant::now();
    let tree = vault.scan().expect("the vault lists");
    drop(Index::read(&vault, &tree, &changed));
    println!(
        "  list, read and index again, one note added    {:>10.2?}",
        started.elapsed()
    );
}
