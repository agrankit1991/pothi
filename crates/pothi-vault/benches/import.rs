// SPDX-License-Identifier: MIT OR Apache-2.0

//! Measures what bringing a folder of notes into a vault costs (D66), for
//! a plain vault and an encrypted one: a generated folder spread over many
//! folders, the same notes in one flat folder (where an encrypted vault
//! looks its folder up again for every new name), and, when
//! `POTHI_BENCH_VAULT` names a folder, that folder, which is only read.
//!
//! Run with `cargo bench -p pothi-vault --bench import`. It prints timings
//! and asserts nothing, because timings vary by machine. Vaults are made
//! in fresh temporary folders, removed when the probe ends.

use pothi_vault::{Import, ImportReport, Password, Stretching, Vault};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How many notes the generated folders hold.
const NOTES: usize = 5_000;

/// How many folders the spread-out notes are in.
const FOLDERS: usize = 50;

fn main() {
    let home = tempfile::TempDir::new().expect("a temporary folder");
    let mut text = String::from("# A note\n\n");
    for line in 0..40 {
        let _ = writeln!(text, "Some **text** on line {line} with a [[Note {line}]].");
    }
    let spread = home.path().join("spread");
    let flat = home.path().join("flat");
    for number in 0..NOTES {
        let folder = spread.join(format!("area {}", number % FOLDERS));
        fs::create_dir_all(&folder).expect("a folder");
        fs::write(folder.join(format!("Note {number}.md")), &text).expect("a note");
    }
    fs::create_dir_all(&flat).expect("a folder");
    for number in 0..NOTES {
        fs::write(flat.join(format!("Note {number}.md")), &text).expect("a note");
    }
    let mut sources = vec![
        (format!("{NOTES} notes in {FOLDERS} folders"), spread),
        (format!("{NOTES} notes in one folder"), flat),
    ];
    if let Some(folder) = std::env::var_os("POTHI_BENCH_VAULT") {
        sources.push((
            "the folder POTHI_BENCH_VAULT names".to_owned(),
            folder.into(),
        ));
    }

    println!(
        "                                        encrypted       plain   brought in  left out"
    );
    for (number, (name, source)) in sources.iter().enumerate() {
        let plain_folder = home.path().join(format!("plain {number}"));
        fs::create_dir(&plain_folder).expect("a folder");
        let plain = Vault::open(&plain_folder).expect("a plain vault");
        let (vault, _) = Vault::create_encrypted(
            &home.path().join(format!("encrypted {number}")),
            &Password::new("correct horse battery staple".to_owned()),
            Stretching::Minimal,
        )
        .expect("a new encrypted vault");
        let (sealed_took, report) = imported(vault, source);
        let (plain_took, _) = imported(plain, source);
        println!(
            "  {name:<36} {sealed_took:>10.2?}  {plain_took:>10.2?}  {:>10}  {:>8}",
            report.brought_in(),
            report.left_out_count
        );
    }
}

/// Imports `source` into `vault`, and tells how long it took and what it
/// did.
fn imported(vault: Vault, source: &Path) -> (Duration, ImportReport) {
    let started = Instant::now();
    let mut import = Import::of(vault, vec![PathBuf::from(source)], None);
    while import.step() {}
    (started.elapsed(), import.into_report())
}
