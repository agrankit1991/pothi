# Encrypted vaults

> **Context**
> - **What this is:** the design of Pothi's encrypted vaults (D52): a proposal with the choices still open (O13) laid out for the user, who answers them one at a time.
> - **Why it exists:** the user wants notes that other programs on the same account can't read (AI agents with file access, malware) while trusting the machine against physical access (2026-12-13). Plain vaults stay as they are (D1).
> - **Environment:** Arch Linux, Hyprland now and COSMIC later. `kernel.yama.ptrace_scope` is 1 and swap is zram only, in memory (both checked 2026-12-13); the disk is not encrypted. Crate versions below were looked up on crates.io on 2026-12-13.
> - **How we got here:** D52 settled a vault that only Pothi reads after its password, with plaintext only in Pothi's memory. Rejected there: full-disk encryption alone, encrypted notes inside plain vaults, a folder mounted through FUSE, and post-quantum public-key encryption at the time. Looking at formats on 2026-12-13 found that the `age` crate 0.13.0 has native post-quantum keys (`age1pq`: ML-KEM-768 with X25519, through HPKE; checked in its source), which makes a standard format with post-quantum keys possible now. That is option A below.
> - **Status:** the design is settled and its first part is built (D60, 2026-12-13): the crate `pothi-encryption`, which locks a vault's key and seals its files, and `SealedFolder` in `pothi-vault` (D61), the folder an encrypted vault keeps on disk; neither is used by the app yet. Not built: an encrypted vault's notes, folders and versions on top of that folder, creating and unlocking one in the app, the idle lock, and marking the process not dumpable. Settled: D52, and D56, the user's answers to O13's five questions on 2026-12-13: the format (age with a post-quantum key), the layout (one file per note), unlocking (password only), a recovery key (shown once at creation) and locking (on close, and after 15 minutes idle). The layout changed on 2026-12-13 (D62, the user's choice): names are hidden and the folder tree is kept, so the plain vault's code is shared and encryption stays a read and write transform. `SealedFolder` still has the first, flat layout and is being rebuilt. The password is typed once per opening: it unlocks the vault's one key, which Pothi holds in memory until the vault locks.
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

- **`VaultKey`**: the vault's one key, an age post-quantum identity. `seal(path, contents)` gives an age file; `open` gives back the path and contents after checking the whole file.
- **`Password`** locks the key with scrypt at 2^20: 1 GiB of memory and 1.3 s per guess on this machine (measured). Unlocking refuses a key file that asks for more than 2^21.
- **`RecoveryKey`**: 77 characters starting `AGE-SECRET-KEY-PQ-1`, with a checksum that catches a mistyped character; it reads back in any spacing or case. A second copy of the vault's key is locked to it.
- **A sealed file's plaintext** is readable text, for someone recovering a note with `rage`: a line `pothi-file 1 <n>` (`n` is the path's length in bytes), the path, a line break, then the contents.
- **Size:** sealing adds 1.7 to 2.0 KB per file (age adds a filler line of random length to each header) and 16 bytes per 64 KiB of contents.

### What it costs (measured 2026-12-13)

`cargo bench -p pothi-vault`, on this machine, on an in-memory disk (so the time to sync a real disk is not included):

| Step | 5,000 notes | 20,000 notes |
|---|---|---|
| Unlock (password stretching) | 1.65 s | 1.66 s |
| List the sealed files | 2 ms | 8 ms |
| Open every sealed file, to learn each note's path | 0.70 s | 2.78 s |
| Seal and write every note | 0.65 s | 2.64 s |
| Read and save one note | 0.3 ms | 0.3 ms |

Opening every file runs on one core today and costs 0.14 ms a file, nearly all of it the post-quantum key step. It can be spread over the cores.

### The 53 crates `age` brings

Checked 2026-12-13 with `cargo deny check` (advisories, bans, licenses and sources all pass) and `cargo metadata`.

- **Publishers:** 39 from RustCrypto, 4 from dalek-cryptography, 2 from the age author (`age`, `age-core`), and 8 single crates.
- **Licenses:** Apache-2.0 or MIT for 50; BSD-3-Clause for `curve25519-dalek`, `x25519-dalek` and `subtle`. Their notices join O12.
- **Build scripts:** one, in `curve25519-dalek`.
- **Audits, as each crate's README states:** `chacha20poly1305`, the cipher over every note, was audited by NCC Group with no significant findings. `ml-kem` and `x-wing`, the post-quantum half of the key, "have never been independently audited". `hpke` has had no paid audit; Cloudflare reviewed version 0.8 internally and found no issues. The `age` crate's README states no audit.
- **What the unaudited part means:** the vault's key is a hybrid, so a file's secrecy against today's computers also rests on X25519. A flaw in `ml-kem` would weaken the protection against future quantum computers, which is the part that can't be tested today. The password lock (scrypt and ChaCha20-Poly1305) uses neither crate.

### Not verified

- Reading a vault's files with the `rage` command: it is not installed on this machine. The files are written through the `age` crate's public API, the same library `rage` is built on.
- Whether the Go `age` command reads post-quantum keys.

## Not built yet

1. **Storage on the tree layout (D62):** the key files and the write safety are built (D61), in a flat layout that is being replaced. To build: random names for folders with their sealed name files, the lookup from real paths to random ones made at unlock, and the plain vault's operations (list, read, save, create, rename, trash, versions, watch) running through that lookup with encrypt and decrypt at read and write.
2. **The app:** creating an encrypted vault (password, the recovery key shown once), unlocking, a Lock button.
3. **Locking:** on close and after 15 minutes idle; unsaved edits saved first, then keys and notes dropped from memory.
4. **Memory:** marking the process not dumpable while a vault is open.
5. **Privacy of Pothi's own files:** the state file and the log never naming an encrypted vault's notes.
