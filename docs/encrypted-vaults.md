# Encrypted vaults

> **Context**
> - **What this is:** the design of Pothi's encrypted vaults (D52): a proposal with the choices still open (O13) laid out for the user, who answers them one at a time.
> - **Why it exists:** the user wants notes that other programs on the same account can't read (AI agents with file access, malware) while trusting the machine against physical access (2026-12-13). Plain vaults stay as they are (D1).
> - **Environment:** Arch Linux, Hyprland now and COSMIC later. `kernel.yama.ptrace_scope` is 1 and swap is zram only, in memory (both checked 2026-12-13); the disk is not encrypted. Crate versions below were looked up on crates.io on 2026-12-13.
> - **How we got here:** D52 settled a vault that only Pothi reads after its password, with plaintext only in Pothi's memory. Rejected there: full-disk encryption alone, encrypted notes inside plain vaults, a folder mounted through FUSE, and post-quantum public-key encryption at the time. Looking at formats on 2026-12-13 found that the `age` crate 0.13.0 has native post-quantum keys (`age1pq`: ML-KEM-768 with X25519, through HPKE; checked in its source), which makes a standard format with post-quantum keys possible now. That is option A below.
> - **Status:** the design is settled and its storage is built (2026-12-13): the crate `pothi-encryption` (D60), which locks a vault's key and seals its names and files, and encrypted vaults in `pothi-vault` on the tree layout (D62): `Vault::create_encrypted`, `unlock` and `recover` give a vault that works through the plain vault's own code. The app uses them (D65, built 2026-12-14; unlocking with the password and locking were tried by the user in a real window that day and work, the wrong-password notice, the idle lock and recovery with the key by Claude, in a nested Hyprland driven with synthetic input; creating a vault was tried by the user as far as the recovery key, which showed): a password dialog, creating a vault with its recovery key shown once, recovery, a Lock button, the idle lock, closed memory, and a state file and log that name none of its notes. Not built: bringing an existing note or image into an encrypted vault. Settled: D52, and D56, the user's answers to O13's five questions on 2026-12-13: the format (age with a post-quantum key), the layout (one file per note), unlocking (password only), a recovery key (shown once at creation) and locking (on close, and after 15 minutes idle). The layout changed on 2026-12-13 (D62, the user's choice): names are hidden and the folder tree is kept, so the plain vault's code is shared and encryption stays a read and write transform. The first, flat layout (D61, `SealedFolder`) was built, then removed for it. The password is typed once per opening: it unlocks the vault's one key, which Pothi holds in memory until the vault locks.
> - **Last updated:** 2026-12-15.

## What it protects against

- **Programs on the same account that read files:** AI agents with file access, malware scanning the home folder, backup or sync tools uploading what they find. They see only ciphertext, whether the vault is locked or open in Pothi, because Pothi never writes plaintext to disk and never mounts the vault as a folder.
- **A copy of the vault folder:** a backup, a cloud copy, a disk image. Without the password it is ciphertext.

## What it can't protect against

- **Malware already running as the user while a vault is open.** It can capture the screen, read the clipboard, log the keys typed (the password among them), or replace Pothi's program so the next start leaks the password. An encrypted vault should be opened with an installed Pothi (`/usr/bin`, owned by root), which programs on the account can't replace.
- **Programs running as root.**
- **A forgotten password**, unless a recovery key exists (O13, question 4).

## Settled (D52)

- Plain and encrypted vaults side by side; an encrypted vault opens only in Pothi, after its password.
- Plaintext lives only in Pothi's memory: never written to disk, never mounted. The index, search, links and versions (D53) of an encrypted vault are built in memory after unlocking; versions on disk are encrypted like notes.
- The state file (D49) and the diagnostic log (D41) never name an encrypted vault's notes.

## Proposed, whatever the answers

- **Memory (built, D65):** from the first password dialog until it exits, Pothi marks itself not dumpable (`prctl(PR_SET_DUMPABLE, 0)`, through `rustix` 1.1.6, already in the build, with no `unsafe`). Other programs on the account then can't read its memory through `/proc` or `ptrace` even where `ptrace_scope` is 0, and a crash writes no core dump holding notes. Debuggers can't attach as the user either. The desktop portal refuses such a caller (checked 2026-12-14, xdg-desktop-portal 1.22.1), so the mark is lifted for exactly as long as a folder chooser of Pothi's shows. Keys, the typed password and the shown recovery key are wiped from memory when dropped (`zeroize`); freed note text and libcosmic's own copy of a typed field are not. Pothi can't lock its memory against swap without `unsafe` code; on this machine swap is zram, in memory.
- **Names are hidden, the tree is kept (D62):** every file and folder has a random name on disk, in the same tree as the notes. A file's real name is sealed in its ciphertext with its contents; a folder's is in a small sealed file inside it. Unlocking walks the tree and opens each file to learn its name, so there is no separate manifest to lose. Renaming a note re-encrypts that one file; renaming or moving a folder is one step, as in a plain vault. (Visible: the tree's shape, how many files each folder holds, sizes and edit times. An earlier layout, one flat folder with each file's whole path inside, hid the shape too but needed its own code for most vault operations; the user replaced it.)
- **Writes stay atomic and conflict-checked** (`.claude/rules/vault.md`): a note's ciphertext is written to a temporary file and renamed into place, as plain notes are.
- **A wrong password says only that it is wrong**, after the full key derivation, so guessing costs the same every time.

## The user's answers (O13, settled as D56)

The user answered all five on 2026-12-13, each asked on its own; together they are D56. The options not chosen stay listed with their costs.

1. **Format: a standard one or Pothi's own?** Answered by the user on 2026-12-13: **A, age with a post-quantum key.**
   - **A. age, with a post-quantum key** (chosen): the vault holds one age identity (`pq::Identity`, ML-KEM-768 with X25519), itself encrypted with the password (age's scrypt passphrase recipient); every note, image and version is an age file encrypted to that identity. Any note can be recovered without Pothi: `rage -d -i vault-key.age note.age`, after the password (rage is age's Rust command; whether the Go `age` command reads `age1pq` keys is unverified). The age format has a public specification and the `age` crate is MIT or Apache-2.0. Post-quantum protection is in place from the start, and sharing or sync later needs no format change. Cost: 53 new crates (first estimated at 15 to 20; see "Built so far"), and 1.7 to 2.0 KB of header per file (measured 2026-12-13; an earlier estimate of 1.2 KB was unverified).
   - **B. Pothi's own format:** Argon2id (RFC 9106) turns the password into a key that unwraps a random 256-bit vault key; each file is sealed with XChaCha20-Poly1305 under it, with a fresh random nonce per write. Specified in this document, with a small decrypt tool. Fewer new crates (`chacha20poly1305` 0.11.0, `argon2` 0.6.0, `zeroize` 1.9.2: about 5, RustCrypto, MIT or Apache-2.0). Symmetric 256-bit keys keep about 128-bit security against a quantum computer (Grover's algorithm), so it is quantum-safe for one user on one machine; a post-quantum key exchange would come with sharing or sync. Cost: a format and a recovery tool of Pothi's own, read by nothing else.
2. **Layout: one encrypted file per note, or one container?** Answered by the user on 2026-12-13: **one file per note.** One file per note (chosen) keeps saves to one note, works with sync tools and Pothi's watcher, and loses one note at most to damage; it shows how many notes there are and their sizes. One container hides those, but every save rewrites the whole vault, and a damaged or conflicting copy risks every note.
3. **Password only, or a key file too?** Answered by the user on 2026-12-13: **password only.** Password only (chosen): a key file stored on the same disk is readable by the very programs this protects against, so it adds protection only for copies of the vault made without it. A key file on removable media would help against those copies, at the cost of carrying it.
4. **A recovery key shown once?** Answered by the user on 2026-12-13: **yes, shown once.** At creation Pothi shows a random recovery key once, to be written down and kept away from the computer; it opens the vault if the password is forgotten. Without one, a forgotten password loses every note. Cost: whoever finds the written key can open the vault.
5. **Lock after how long idle?** Answered by the user on 2026-12-13: **on close, and after 15 minutes idle.** Pothi locks when it closes, and after 15 minutes without input in Pothi (changeable in `config.toml`), dropping the key and every decrypted note from memory; a Lock button locks at once, and unsaved edits are saved before any lock. Alternatives: only on close (the vault stays readable on screen when the user walks away), or also when the screen locks (needs the desktop's session interface; unverified on Hyprland).

## Built so far (D60)

The crate `crates/pothi-encryption` (rules: `.claude/rules/encryption.md`), built 2026-12-13. It turns bytes into bytes and reads or writes no file; no vault is encrypted until the steps under "Not built yet" exist.

- **`VaultKey`**: the vault's one key, an age post-quantum identity. `seal(name, contents)` gives an age file; `open` gives back the name and contents after checking the whole file.
- **`Password`** locks the key with scrypt at 2^20: 1 GiB of memory and 1.3 s per guess on this machine (measured). Unlocking refuses a key file that asks for more than 2^21.
- **`RecoveryKey`**: 77 characters starting `AGE-SECRET-KEY-PQ-1`, with a checksum that catches a mistyped character; it reads back in any spacing or case. A second copy of the vault's key is locked to it.
- **A sealed file's plaintext** is readable text, for someone recovering a note with `rage`: a line `pothi-file 1 <n>` (`n` is the name's length in bytes), the entry's name, a line break, then the contents.
- **Size:** sealing adds 1.7 to 2.0 KB per file (age adds a filler line of random length to each header) and 16 bytes per 64 KiB of contents.

### The vault on disk (D62)

Built 2026-12-13 in `crates/pothi-vault` (rules: `.claude/rules/vault.md`):

```text
<folder>/vault-key.age            the key, locked under the password
<folder>/vault-key.recovery.age   the key, locked under the recovery key
<folder>/files/                   the notes' own tree, under random names
    k3f...q7a                     a note or image: its name and contents, sealed
    x9b...m2c/                    a folder
        folder-name.age           the folder's name, sealed
        p4d...w8e                 a note inside it
```

- Every entry's name on disk is 24 random letters and digits. A program that lists the folder learns the tree's shape, sizes and edit times, and no name or content.
- Pothi learns the names by opening the files after unlocking, and keeps them in memory only. A file is opened again only when it changed on disk.
- Saving, creating, renaming, moving, trashing and versions are the plain vault's code. A save replaces a note's file in one rename and keeps its random name; a rename moves the entry, then seals its new name.
- Versions live in the same tree under `.pothi/versions/`, sealed like notes, so their folder's name is random on disk too.
- Recovering without Pothi: `rage -d -i <identity file>` on any file under `files/` prints `pothi-file 1 <n>`, the entry's name and its contents. The identity is in `vault-key.age` (`rage -d` with the password) or `vault-key.recovery.age` (with the recovery key). Not tried with the `rage` program itself; the format is age's, written by the `age` crate.

### What it costs (measured 2026-12-13)

`cargo bench -p pothi-vault`, on this machine, on an in-memory disk (so the time to sync a real disk is not included), notes of 1,790 bytes in 50 folders:

| Step | Encrypted, 5,000 notes | Encrypted, 20,000 notes | Plain, 20,000 notes |
|---|---|---|---|
| Create or unlock (password stretching) | 1.70 s | 1.70 s | - |
| First listing after opening | 0.20 s | 0.59 s | 22 ms |
| Listing again | 16 ms | 67 ms | 21 ms |
| Read one note | 0.17 ms | 0.18 ms | 0.03 ms |
| Save one note | 0.58 ms | 0.62 ms | 0.06 ms |
| Create and write every note | 5.4 s | 37.7 s | 0.77 s |

- **The first listing** opens every file to learn its name, at 0.14 ms a file on one core, nearly all of it the post-quantum key step; the names are told on every core (D64, 12 threads here), which brought 20,000 notes from 2.63 s to 0.59 s. Only the start of each file is read and decrypted for its name (2026-12-14), so size does not matter: 100 files of 2 MiB list in 20 ms, the cost of 100 short notes. (What that took when files were decrypted whole was not measured.)
- **Creating notes in bulk** grows faster than the count (1.1 ms a note at 5,000, 1.9 ms at 20,000): each new name is checked against its folder on disk, which lists the folder again. One note at a time this is under a millisecond in a folder of 400; it matters only for importing many notes at once, which Pothi has no feature for yet.
- **Everyday work** (reading, saving, listing again) stays under a millisecond per note.

### The 53 crates `age` brings

Checked 2026-12-13 with `cargo deny check` (advisories, bans, licenses and sources all pass) and `cargo metadata`.

- **Publishers:** 39 from RustCrypto, 4 from dalek-cryptography, 2 from the age author (`age`, `age-core`), and 8 single crates.
- **Licenses:** Apache-2.0 or MIT for 50; BSD-3-Clause for `curve25519-dalek`, `x25519-dalek` and `subtle`. Their notices join O12.
- **Build scripts:** one, in `curve25519-dalek`.
- **Audits, as each crate's README states:** `chacha20poly1305`, the cipher over every note, was audited by NCC Group with no significant findings. `ml-kem` and `x-wing`, the post-quantum half of the key, "have never been independently audited". `hpke` has had no paid audit; Cloudflare reviewed version 0.8 internally and found no issues. The `age` crate's README states no audit.
- **What the unaudited part means:** the vault's key is a hybrid, so a file's secrecy against today's computers also rests on X25519. A flaw in `ml-kem` would weaken the protection against future quantum computers, which is the part that can't be tested today. The password lock (scrypt and ChaCha20-Poly1305) uses neither crate.

### In the app (D65, built 2026-12-14)

- **Open:** choosing an encrypted folder (or starting Pothi on one) asks for its password. A wrong password is said in the dialog. The third button switches to the recovery key with a new password.
- **Create:** the header's padlock-and-key button asks for a new or empty folder, then a password twice (at least 8 characters). A folder that holds anything is refused as soon as it is picked (`Vault::ensure_free_for_encrypted`), with the way out: a new folder for the vault, then "Import a folder" for notes kept elsewhere. A try in a real window on 2026-12-15 found the refusal coming only after the password had been typed twice, as a bare "is not empty"; with the check moved, the refusal at the pick and a vault made in a new folder were tried there the same day and work. The recovery key shows once; only "I have written it down" closes it. Its Copy button (D70, the user's choice on 2026-12-14, knowing that other programs can read the clipboard and that a clipboard history keeps what it has seen) puts the key on the clipboard, which Pothi empties 30 seconds later unless it shows other text by then.
- **Lock:** the header's lock button (shown only for an encrypted vault), `Ctrl+Shift+L` (`vault.lock`), 15 minutes without a key, click, scroll or touch in Pothi (`[encrypted_vaults] lock_after_minutes` in `config.toml`, 1 to 1440), or closing Pothi. Unsaved edits are saved first.
- **After unlocking no note is open:** the state file remembers the vault's folder and never a note.
- **The log names nothing:** records about an encrypted vault's entries carry no name, and an error shown to the user is logged without its text.

### Not verified

- **Most of the app, in a real window:** the wrong-password notice, the lock button and `Ctrl+Shift+L`, the idle lock, recovery, creating a vault, and the folder chooser after the memory was closed. Headless tests cover the flow end to end with real encrypted vaults in temporary folders. Tried in a real window on 2026-12-14 and working: the password dialog unlocks an encrypted vault.
- Reading a vault's files with the `rage` command: it is not installed on this machine. The files are written through the `age` crate's public API, the same library `rage` is built on.
- Whether the Go `age` command reads post-quantum keys.

## Not built yet

1. **Storage on the tree layout (D62):** built, see above. A whole folder of readable notes is encrypted into a new vault beside it, its copies read back and compared, and the old folder then offered the trash (D74, built 2026-12-15, tested headless, not tried in a real window). The way back is an export (D75, built the same day): a plain copy of the vault, a folder or one file, written outside the vault after a question that says other programs can read it. Existing notes, images and folders come in through an import (D66): built on 2026-12-14 in the vault crate and the app. A folder import, its report and the question about taken names were tried in a real window on 2026-12-14; "Leave it out" and "Keep both" for all the rest and Stop worked there, as did several files picked in the desktop's chooser. Its report says that the originals stay where they were, not encrypted and readable by other programs.
2. **The app, locking, memory, and the privacy of Pothi's own files:** built, D65, see above.
3. **Changing a vault's password** while it is open (today a new password is set only through the recovery key).
4. **Wiping freed memory** (note text, the toolkit's copy of typed text): needs an allocator that zeroes on free, not chosen.
