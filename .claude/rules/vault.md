---
paths:
  - "crates/pothi-vault/**"
---

# pothi-vault invariants

> **Context**
> - **What this is:** the guarantees the vault crate gives about the user's notes on disk. Loads when a file in `crates/pothi-vault/` is read or edited.
> - **Why:** the vault is the only code that writes notes (non-negotiable 4 in `CLAUDE.md`: notes are sacred). Each rule below is what keeps a note from being lost, half-written, or written outside the vault.
> - **Last updated:** 2026-12-13.

## Paths

- Every path into the vault is a `VaultPath`: components separated by `/`, none empty, `.` or `..`, none holding NUL. It is checked once, in `VaultPath::new` and `join`; no other code builds vault paths from strings.
- Reads canonicalize the note and check it lies under the canonical root; writes canonicalize the note's folder (the vault folder itself for a top-level note) on every write and check the same, so a folder replaced by a link to elsewhere is caught. A symbolic link that leads outside is refused, never followed.
- Only regular files are read or replaced (`NotAFile` otherwise): reading a pipe would block forever.

## Listing

- `scan` never follows symbolic links, and leaves out hidden entries (`.git`, `.obsidian`, Pothi's own temporary files), names that are not UTF-8, and files other than `.md`. A subfolder that can't be read is left out; only the root failing is an error. Folders wait as paths and are read one at a time, never held open together, so a vault with thousands of folders stays under the open-file limit.
- `Tree` order: each folder followed by its contents; within a folder, folders before notes, each by name ignoring case.

## Writing

- **Atomic:** a temporary file (`.<random>.pothi-tmp`) in the note's own folder, written, synced, then renamed over the note; the folder is synced after. The temporary file is removed on any failure in the process; a crash mid-save can leave one behind, and it is never deleted automatically because it may hold the only copy of the newer text.
- **Check last:** the slow part (writing and syncing the temporary file) comes first; the checks on the note on disk run just before the rename.
- **Conflict-checked:** `write` takes the `Fingerprint` of the note as read and fails with `Changed` or `Deleted` when the note on disk differs, writing nothing. Only `overwrite`, which the user chooses explicitly, writes regardless.
- **No writing through links:** a note that is a symbolic link is refused (`Symlink`).
- **Read-only notes stay read-only:** a note with no write permission is refused (`ReadOnly`), even though the rename would only need the folder's permission.
- **Permissions:** a replaced note keeps its mode bits; a created one is `0600`. The rename makes a new file, so other hard links keep the old text, and owner, extended attributes and ACLs are a new file's (documented on `Vault::overwrite`).
- Error messages carry vault-relative paths, never note text.

## Creating, renaming and trashing

- **Never replace.** A note is created with create-new (`O_EXCL`, so not even a dangling link is written through) and a folder with `create_dir`. `rename` uses `renameat2` with `RENAME_NOREPLACE`; a file system that refuses the flag (`EINVAL`) gets a check of the target just before an ordinary rename. Something already at the target is `Exists`.
- **A folder never moves into itself** (`IntoItself`); the check compares resolved paths.
- **Deleting is moving to the desktop's trash** (the `trash` crate, freedesktop.org Trash specification), so it can be undone. A trash failure is `Trash`; nothing ever falls back to deleting for good.
- The entry itself is renamed or trashed, never what a link points to, and every folder involved is resolved and checked when used, as for writes.

## Watching

- `watch` never follows symbolic links (`with_follow_symlinks(false)`), so a link cannot extend the watch past the vault.
- Only changes that can alter the listing or a note's text count. Reads (`Access`) and metadata changes are left out, because Pothi's own reads and scans arrive as accesses and would set off endless checks; hidden paths and paths outside the root are left out too. A watch error or overflow (`need_rescan`) counts, since changes may have been missed.
- The watch only signals; it never reads or writes a note. What to do with a signal (rescan, read the open note again) is the app's.
- Dropping `VaultWatch` ends notify's loop, which drops the channel and ends the batching thread; no thread outlives the watch.

## Tests

- Tests use real files in `tempfile::TempDir` folders, never the user's notes. Unix-only behaviour (symlinks, modes) is tested with `std::os::unix`.
- **Tests never touch the user's trash.** The trash test runs itself again as a child process whose `XDG_DATA_HOME` (where the trash crate puts the home trash) is a temporary folder on the vault's file system, and checks that the child really ran one test.
