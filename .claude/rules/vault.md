---
paths:
  - "crates/pothi-vault/**"
---

# pothi-vault invariants

> **Context**
> - **What this is:** the guarantees the vault crate gives about the user's notes on disk. Loads when a file in `crates/pothi-vault/` is read or edited.
> - **Why:** the vault is the only code that writes notes (non-negotiable 4 in `CLAUDE.md`: notes are sacred). Each rule below is what keeps a note from being lost, half-written, or written outside the vault.
> - **Last updated:** 2026-12-13 (the layout seam, D62).

## Layout (D62)

- **The vault's rules are written once, over disk paths; a `Layout` is the only thing that differs between kinds of vault** (`layout.rs`, a Strategy): under which name an entry sits in its folder (`place`, `entries`, `rename`, `name_folder`, `remove_empty_folder`) and which bytes its file holds (`stored`, `contents`). `Plain` keeps both as they are.
- No vault code joins a name onto a folder or reads a note's bytes itself: a name becomes a disk path through `layout.place` (`Vault::on_disk` for a whole `VaultPath`), a listing comes from `layout.entries`, and bytes pass through `layout.stored` on the way to disk and `layout.contents` on the way back.
- `place` gives where an entry is or, when the name is free, where a new one goes, so reads find nothing at a free name and creates that refuse to replace (`create_new`, `persist_noclobber`, `create_dir`) fail at a taken one. The checks on disk paths (canonical, inside the vault, never through a link) stay the vault's and apply to every layout.
- A fingerprint is of what a file holds (`contents`), never of the bytes a layout stores, so it means the same in every kind of vault.

## Paths

- Every path into the vault is a `VaultPath`: components separated by `/`, none empty, `.` or `..`, none holding NUL. It is checked once, in `VaultPath::new` and `join`; no other code builds vault paths from strings.
- Reads canonicalize the note and check it lies under the canonical root; writes canonicalize the note's folder (the vault folder itself for a top-level note) on every write and check the same, so a folder replaced by a link to elsewhere is caught. A symbolic link that leads outside is refused, never followed.
- Only regular files are read or replaced (`NotAFile` otherwise): reading a pipe would block forever.
- **Images are read as notes are, within a size** (D55): `read_image` keeps to the vault and to regular files, and reads at most `MAX_STORED_BYTES` (the 64 MiB of `MAX_IMAGE_BYTES` and 1 MiB for what a sealing layout adds) plus one byte, so a file that grows after the check still costs a bounded read (`TooLarge`, also for an image over `MAX_IMAGE_BYTES`).

## Listing

- `scan` never follows symbolic links, and leaves out hidden entries (`.git`, `.obsidian`, Pothi's own temporary files), names that are not UTF-8, and files other than notes (`.md`) and the images Pothi shows (`IMAGE_EXTENSIONS`: png, jpg, jpeg, webp, bmp; D55). A subfolder that can't be read is left out; only the root failing is an error. Folders wait as paths and are read one at a time, never held open together, so a vault with thousands of folders stays under the open-file limit.
- `Tree` order: each folder followed by its contents; within a folder, folders before files (notes and images), each by name ignoring case.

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

## Versions (D53)

- **Where:** `.pothi/versions/<note path>/<UTC moment>.md`, one folder per note named by the note's own path, one file per version named like `2026-12-13T21-04-05.123Z.md` (`version_name.rs`; hyphens for colons, which some file systems and sync tools refuse). `scan` and the watch leave the folder out because it is hidden.
- **When (`version_schedule.rs`):** `write` keeps the text it replaces when the note's newest version lies at least 5 minutes from now either way (a version a few milliseconds ahead is recent: a name clash moves it a millisecond on; one far ahead means the clock went back); `overwrite` always keeps it, since it may be another program's text Pothi never showed; `keep_version` keeps any text at once (the app uses it before taking in another program's change). Nothing is kept for an empty note, a new note, or a text equal to the newest version.
- **Thinning, after each version kept:** every version under 14 days stays; under 90 days the newest of each UTC day; past that the newest of each Monday-to-Sunday week. Files whose names aren't version names are never deleted.
- **Never at a note's expense:** a version that can't be kept or moved is logged (`pothi::vault`) and the save or rename goes on.
- **Same safety as notes:** every folder from the vault down is checked to be a real folder, never a link (`Symlink`, `NotAFolder`), and the vault folder must still resolve where it was opened; folders are made `0700`, versions written atomically as `0600` and never replace another (a clash takes the next free millisecond). Reading a version refuses links, non-files and non-UTF-8.
- **Renames move history:** `rename` moves the versions of the note, or of every note in a folder, to the new path; when the new path already has versions, the two histories join, and entries that would replace another stay where they were. The merge walks folders with a list, never recursion. Trashed and deleted notes keep their versions.

## Encrypted vault folders (D61)

The layout below is the first, flat one. D62 (user, 2026-12-13) replaces it with the notes' own folder tree under random names; until `SealedFolder` is rebuilt, these rules describe the code as it is.

- **Layout:** `vault-key.age` (its presence marks an encrypted vault), `vault-key.recovery.age`, and `files/<24 letters and digits>.age`, one sealed file each. `SealedFolder` is the only code that reads or writes them; all encryption is `pothi-encryption`'s (`.claude/rules/encryption.md`).
- **Made only in a new or empty folder** (`NotEmpty` otherwise), folders `0700`, files `0600`, the key file last: a crash before it leaves a folder Pothi takes for no vault.
- **Same write safety as notes:** a temporary file in the same folder, synced, renamed into place; `add` never replaces (`persist_noclobber`), `replace` checks the file on disk last, by the ciphertext's fingerprint (`Changed`, `Deleted`).
- **Checked at the moment of use:** the vault folder must still resolve where it was opened, `files` must be a real folder, and a sealed file a regular file; links are refused, never followed. Reads are bounded (`MAX_SEALED_BYTES`, 64 KiB for a key file).
- **Random names only.** Errors and log records name a sealed file by its random name, never by the path sealed inside: the log must not name an encrypted vault's notes (D52). `names` lists only files named like sealed files and leaves everything else alone.
- **Dropping a `SealedFolder` forgets the key**, which is how a vault locks. Nothing caches a key, a password or plaintext on disk.
- Tests lock keys with `Stretching::Minimal`; only the timing probe (`cargo bench -p pothi-vault`) uses the full cost.

## Watching

- `watch` never follows symbolic links (`with_follow_symlinks(false)`), so a link cannot extend the watch past the vault.
- Only changes that can alter the listing or a note's text count. Reads (`Access`) and metadata changes are left out, because Pothi's own reads and scans arrive as accesses and would set off endless checks; hidden paths and paths outside the root are left out too. A watch error or overflow (`need_rescan`) counts, since changes may have been missed.
- The watch only signals; it never reads or writes a note. What to do with a signal (rescan, read the open note again) is the app's.
- Dropping `VaultWatch` ends notify's loop, which drops the channel and ends the batching thread; no thread outlives the watch.

## Tests

- Tests use real files in `tempfile::TempDir` folders, never the user's notes. Unix-only behaviour (symlinks, modes) is tested with `std::os::unix`.
- **Tests never touch the user's trash.** The trash test runs itself again as a child process whose `XDG_DATA_HOME` (where the trash crate puts the home trash) is a temporary folder on the vault's file system, and checks that the child really ran one test.
