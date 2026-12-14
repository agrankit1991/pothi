---
paths:
  - "crates/pothi-encryption/**"
---

# pothi-encryption invariants

> **Context**
> - **What this is:** the rules that keep Pothi's vault encryption sound. Loads when a file in `crates/pothi-encryption/` is read or edited.
> - **Why:** an encrypted vault (D52, D56) protects notes from other programs on the user's account. One careless line here (a secret in a log, a homemade primitive, a cheaper password check) undoes that for every note at once, and nothing fails visibly when it happens.
> - **Environment:** `age` 0.13.0 with default features off, checked in its source on 2026-12-13. The design and what it can't protect against: `docs/encrypted-vaults.md`.
> - **Status:** the key and file layer is built (D60) and used by `pothi-vault`, whose encrypted vaults seal every name and file with it (D62); the app unlocks, locks and closes its memory (D65; unlocking was tried in a real window on 2026-12-14 and works, the rest is untried there).
> - **Last updated:** 2026-12-14.

## What the crate is

- **Bytes in, bytes out.** The crate reads and writes no file, knows no path on disk and has no UI type. Where encrypted files live and how they are written is the vault's business (`.claude/rules/vault.md`).
- **One `VaultKey` per vault**: an age post-quantum identity (ML-KEM-768 with X25519). It seals and opens every file of the vault. On disk it exists only locked: under the `Password` (age's scrypt recipient) and under the `RecoveryKey` (an age post-quantum recipient).
- **Everything written is a standard age file** (<https://age-encryption.org/v1>), so a vault is recoverable without Pothi. A change that writes anything `rage` can't read breaks D56 and needs the user's decision.

## Rules

- **No cryptography of Pothi's own.** Key generation, key wrapping, password stretching, encryption and authentication all go through the `age` crate's public API. Never a hand-rolled cipher mode, nonce, MAC, comparison or key derivation, and never a second crypto crate beside `age` without a decision-log entry.
- **Secrets never leave memory and are never printed.** `Password`, `RecoveryKey`, `VaultKey` and `SealedFile` have hand-written `Debug` that shows no secret, name or content. The three that hold a secret implement neither `Display`, `Clone`, `PartialEq` nor any serialisation: a secret has one owner and leaves only through the method made for it (`RecoveryKey::written`, `VaultKey::locked`). Errors (`EncryptionError`) name no path and no secret, so they are safe to log.
- **Secrets are wiped when dropped.** Decrypted bytes and key text are held in `Zeroizing` or age's `SecretString`; an intermediate copy in a plain `String` or `Vec` is a bug. (The opened `SealedFile` handed to the caller is the note itself and is the caller's to hold.)
- **A wrong password is told apart only after the full stretching**, and the error says nothing but that it is wrong. No shortcut check (a stored hash, a hint, a faster pre-test) may exist.
- **The stretching cost is fixed and written into the key file** (`Stretching::Full`, scrypt at 2^20), never timed on the machine: a slow machine must not write a weak key file. `Stretching::Minimal` is for tests only; no code path that handles real notes may pass it.
- **Unlocking is bounded.** A key file asking for more than `MOST_LOG_N` is refused before any work, so a crafted file can't stall Pothi or exhaust memory.
- **Every byte is authenticated.** `VaultKey::open` reads the whole file before it returns anything; bytes changed or cut off anywhere give `Damaged`, never a partial note. A change that streams plaintext out before the last chunk is checked breaks this. The one thing told from less is a name: `VaultKey::name_of` decrypts the file's first 64 KiB piece, which age authenticates on its own, and gives the name alone, never contents; a file cut off or changed further on still tells its name and fails `open`. A name longer than that piece is not told.
- **Sealing never reuses anything.** Each `seal` and each `locked` gets a fresh file key and nonce from age, so equal inputs give different bytes. Tests hold this.
- **The plaintext layout is versioned** (`pothi-file 1 <n>`, the entry's name, a line break, the contents; a folder's name is sealed the same way with no contents, D62). A new layout takes a new number and `SealedFile::read` keeps reading the old one.
- **Locking and unlocking run off the UI thread**: full stretching takes about a second and 1 GiB of memory.

## Tests

- Tests lock keys with `Stretching::Minimal`, except the one that holds the full cost to its value.
- Every way of handing in wrong bytes (another vault's file, a cut file, a changed byte, a plain note, a key file where a sealed file belongs) has a test naming the error it gives.
- No test writes a key, a password or a note to disk.
