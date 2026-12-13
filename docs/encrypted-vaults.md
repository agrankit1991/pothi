# Encrypted vaults

> **Context**
> - **What this is:** the design of Pothi's encrypted vaults (D52): a proposal with the choices still open (O13) laid out for the user, who answers them one at a time.
> - **Why it exists:** the user wants notes that other programs on the same account can't read (AI agents with file access, malware) while trusting the machine against physical access (2026-12-13). Plain vaults stay as they are (D1).
> - **Environment:** Arch Linux, Hyprland now and COSMIC later. `kernel.yama.ptrace_scope` is 1 and swap is zram only, in memory (both checked 2026-12-13); the disk is not encrypted. Crate versions below were looked up on crates.io on 2026-12-13.
> - **How we got here:** D52 settled a vault that only Pothi reads after its password, with plaintext only in Pothi's memory. Rejected there: full-disk encryption alone, encrypted notes inside plain vaults, a folder mounted through FUSE, and post-quantum public-key encryption at the time. Looking at formats on 2026-12-13 found that the `age` crate 0.13.0 has native post-quantum keys (`age1pq`: ML-KEM-768 with X25519, through HPKE; checked in its source), which makes a standard format with post-quantum keys possible now. That is option A below.
> - **Status:** proposal; nothing is built. Settled: D52, and D56, the user's answers to O13's five questions on 2026-12-13: the format (age with a post-quantum key), the layout (one file per note), unlocking (password only), a recovery key (shown once at creation) and locking (on close, and after 15 minutes idle). Nothing is open; the next step is reviewing the `age` crate's dependencies, then building. The password is typed once per opening: it unlocks the vault's one key, which Pothi holds in memory until the vault locks.
> - **Last updated:** 2026-12-13.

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

- **Memory:** while an encrypted vault is open, Pothi marks itself not dumpable (`prctl(PR_SET_DUMPABLE, 0)`, through `rustix` 1.1.6, already in the build, with no `unsafe`). Other programs on the account then can't read its memory through `/proc` or `ptrace` even where `ptrace_scope` is 0, and a crash writes no core dump holding notes. Debuggers can't attach as the user either. Keys and the password are wiped from memory when dropped (`zeroize`). Pothi can't lock its memory against swap without `unsafe` code; on this machine swap is zram, in memory.
- **File names and folders are hidden:** each encrypted file gets a random name, and its vault path is stored inside its ciphertext. Unlocking reads every file's path, so there is no separate manifest to lose; a rename re-encrypts one file under its same random name. (Visible: how many files there are and their sizes.)
- **Writes stay atomic and conflict-checked** (`.claude/rules/vault.md`): a note's ciphertext is written to a temporary file and renamed into place, as plain notes are.
- **A wrong password says only that it is wrong**, after the full key derivation, so guessing costs the same every time.

## The user's answers (O13, settled as D56)

The user answered all five on 2026-12-13, each asked on its own; together they are D56. The options not chosen stay listed with their costs.

1. **Format: a standard one or Pothi's own?** Answered by the user on 2026-12-13: **A, age with a post-quantum key.**
   - **A. age, with a post-quantum key** (chosen): the vault holds one age identity (`pq::Identity`, ML-KEM-768 with X25519), itself encrypted with the password (age's scrypt passphrase recipient); every note, image and version is an age file encrypted to that identity. Any note can be recovered without Pothi: `rage -d -i vault-key.age note.age`, after the password (rage is age's Rust command; whether the Go `age` command reads `age1pq` keys is unverified). The age format has a public specification and the `age` crate is MIT or Apache-2.0. Post-quantum protection is in place from the start, and sharing or sync later needs no format change. Cost: about 15 to 20 new crates (hpke, ml-kem, x25519-dalek, scrypt, chacha20poly1305, bech32, nom and others; the exact list comes from `cargo tree` once added, each reviewed per `.claude/rules/security.md`), and about 1.2 KB of header per file (unverified).
   - **B. Pothi's own format:** Argon2id (RFC 9106) turns the password into a key that unwraps a random 256-bit vault key; each file is sealed with XChaCha20-Poly1305 under it, with a fresh random nonce per write. Specified in this document, with a small decrypt tool. Fewer new crates (`chacha20poly1305` 0.11.0, `argon2` 0.6.0, `zeroize` 1.9.2: about 5, RustCrypto, MIT or Apache-2.0). Symmetric 256-bit keys keep about 128-bit security against a quantum computer (Grover's algorithm), so it is quantum-safe for one user on one machine; a post-quantum key exchange would come with sharing or sync. Cost: a format and a recovery tool of Pothi's own, read by nothing else.
2. **Layout: one encrypted file per note, or one container?** Answered by the user on 2026-12-13: **one file per note.** One file per note (chosen) keeps saves to one note, works with sync tools and Pothi's watcher, and loses one note at most to damage; it shows how many notes there are and their sizes. One container hides those, but every save rewrites the whole vault, and a damaged or conflicting copy risks every note.
3. **Password only, or a key file too?** Answered by the user on 2026-12-13: **password only.** Password only (chosen): a key file stored on the same disk is readable by the very programs this protects against, so it adds protection only for copies of the vault made without it. A key file on removable media would help against those copies, at the cost of carrying it.
4. **A recovery key shown once?** Answered by the user on 2026-12-13: **yes, shown once.** At creation Pothi shows a random recovery key once, to be written down and kept away from the computer; it opens the vault if the password is forgotten. Without one, a forgotten password loses every note. Cost: whoever finds the written key can open the vault.
5. **Lock after how long idle?** Answered by the user on 2026-12-13: **on close, and after 15 minutes idle.** Pothi locks when it closes, and after 15 minutes without input in Pothi (changeable in `config.toml`), dropping the key and every decrypted note from memory; a Lock button locks at once, and unsaved edits are saved before any lock. Alternatives: only on close (the vault stays readable on screen when the user walks away), or also when the screen locks (needs the desktop's session interface; unverified on Hyprland).
