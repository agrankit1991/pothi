---
paths:
  - "crates/pothi-vault/**"
---

# pothi-vault invariants

> **Context**
> - **What this is:** the guarantees the vault crate gives about the user's notes on disk. Loads when a file in `crates/pothi-vault/` is read or edited.
> - **Why:** the vault is the only code that writes notes (non-negotiable 4 in `CLAUDE.md`: notes are sacred). Each rule below is what keeps a note from being lost, half-written, or written outside the vault.
> - **Last updated:** 2026-12-16 (a rewrite that waits on its version, D86; a listing's modified times and orders for showing, D107).

## Layout (D62)

- **The vault's rules are written once, over disk paths; a `Layout` is the only thing that differs between kinds of vault** (`layout.rs`, a Strategy): under which name an entry sits in its folder (`place`, `entries`, `rename`, `name_folder`, `remove_empty_folder`) and which bytes its file holds (`stored`, `contents`). `Plain` keeps both as they are; `Sealed` keeps both sealed with the vault's key (`key`, which a plain vault lacks).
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
- `Tree` order: each folder followed by its contents; within a folder, folders before files (notes and images), each by name ignoring case. **A listing is always in that order** (`Tree::from_entries`): finding a note by name, the index, search and export rely on it. Another order is for showing only (`Tree::in_order` with a `TreeOrder`, D107), and the caller keeps the listing beside it.
- **A listed file carries when it last changed** (`Entry::modified`, D107): read through the layout (`Listed::modified`), one more look at each file in a plain vault and none extra in an encrypted one; a folder has none. It is for ordering what is shown, never for deciding whether a note changed (the fingerprint does that).

## Writing

- **Atomic:** a temporary file (`.<random>.pothi-tmp`) in the note's own folder, written, synced, then renamed over the note; the folder is synced after. The temporary file is removed on any failure in the process; a crash mid-save can leave one behind, and it is never deleted automatically because it may hold the only copy of the newer text.
- **Check last:** the slow part (writing and syncing the temporary file) comes first; the checks on the note on disk run just before the rename.
- **Conflict-checked:** `write` takes the `Fingerprint` of the note as read and fails with `Changed` or `Deleted` when the note on disk differs, writing nothing. Only `overwrite`, which the user chooses explicitly, writes regardless.
- **No writing through links:** a note that is a symbolic link is refused (`Symlink`).
- **Read-only notes stay read-only:** a note with no write permission is refused (`ReadOnly`), even though the rename would only need the folder's permission.
- **Permissions:** a replaced note keeps its mode bits; a created one is `0600`. The rename makes a new file, so other hard links keep the old text, and owner, extended attributes and ACLs are a new file's (documented on `Vault::overwrite`).
- Error messages carry vault-relative paths, never note text.

## Creating, renaming and trashing

- **Never replace.** A file is created whole (`create_file`, which `create_note` uses): a synced temporary file takes the name through `persist_noclobber`, which refuses a taken name, so not even a dangling link is written through and a crash leaves the whole file or none. A folder is created with `create_dir`. `rename` uses `renameat2` with `RENAME_NOREPLACE`; a file system that refuses the flag (`EINVAL`) gets a check of the target just before an ordinary rename, and so does Windows, which has no such rename without `unsafe` (D112). Calls only one system has (that rename, modes, an open that follows no link, a file's inode) live in `operating_system.rs` and its file per system, nowhere else in the crate. Something already at the target is `Exists`.
- **A folder never moves into itself** (`IntoItself`); the check compares resolved paths.
- **Deleting is moving to the desktop's trash** (the `trash` crate, freedesktop.org Trash specification), so it can be undone. A trash failure is `Trash`; nothing ever falls back to deleting for good.
- The entry itself is renamed or trashed, never what a link points to, and every folder involved is resolved and checked when used, as for writes.

## Versions (D53)

- **Where:** `.pothi/versions/<note path>/<UTC moment>.md`, one folder per note named by the note's own path, one file per version named like `2026-12-13T21-04-05.123Z.md` (`version_name.rs`; hyphens for colons, which some file systems and sync tools refuse). `scan` and the watch leave the folder out because it is hidden.
- **When (`version_schedule.rs`):** `write` keeps the text it replaces when the note's newest version lies at least 5 minutes from now either way (a version a few milliseconds ahead is recent: a name clash moves it a millisecond on; one far ahead means the clock went back); `overwrite` always keeps it, since it may be another program's text Pothi never showed; `keep_version` keeps any text at once (the app uses it before taking in another program's change). Nothing is kept for an empty note, a new note, or a text equal to the newest version.
- **Thinning, after each version kept:** every version under 14 days stays; under 90 days the newest of each UTC day; past that the newest of each Monday-to-Sunday week. Files whose names aren't version names are never deleted.
- **Never at a note's expense:** a version that can't be kept or moved is logged (`pothi::vault`) and the save or rename goes on.
- **Except where the version is the safety:** `rewrite_once_kept` (D86) writes nothing unless the text it replaces was kept first, and returns the error of keeping it. It is for a change to many notes at once that nobody looked at (replacing across the vault); such work runs one note after another: whether two threads keeping versions at once can make one of them fail is not verified, and one at a time leaves the question aside.
- **Same safety as notes:** every folder from the vault down is checked to be a real folder, never a link (`Symlink`, `NotAFolder`), and the vault folder must still resolve where it was opened; folders are made `0700`, versions written atomically as `0600` and never replace another (a clash takes the next free millisecond). Reading a version refuses links, non-files and non-UTF-8.
- **Renames move history:** `rename` moves the versions of the note, or of every note in a folder, to the new path; when the new path already has versions, the two histories join, and entries that would replace another stay where they were. The merge walks folders with a list, never recursion. Trashed and deleted notes keep their versions.

## Encrypted vaults (D62)

- **On disk:** `<folder>/vault-key.age` (its presence marks an encrypted vault), `<folder>/vault-key.recovery.age`, and `<folder>/files/`, the vault's entries. `encrypted_folder.rs` is the only code that reads or writes the key files; `Vault::folder()` is what the user opened and `Vault::root()` the `files` folder. All encryption is `pothi-encryption`'s (`.claude/rules/encryption.md`).
- **The same tree under random names** (`layout/sealed.rs`): every file and folder under `files/` is named with 24 random letters and digits (lowercase base32, 120 bits, no extension). A file's own name is sealed in its ciphertext with its contents; a folder's is in `folder-name.age` inside it, a sealed file with no contents. Other programs see the tree's shape, sizes and times; no name and no contents.
- **Made only in a new or empty folder** (`NotEmpty` otherwise; `Vault::ensure_free_for_encrypted` asks the same question without making anything, so the app refuses a folder in use when it is picked), the vault folder and `files` `0700`, key files `0600`, the key file last: a crash before it leaves a folder Pothi takes for no vault. Folders made inside later get the system's default mode, as in a plain vault; the vault folder keeps other users out.
- **`Vault::open` refuses an encrypted folder** (`Encrypted`); `Vault::unlock` and `Vault::recover` open it, and the vault they give keeps every rule above, because it is the same code on another layout. `files` must be a real folder when unlocked, never a link.
- **Names are told from the start of each file, and kept in memory only.** Listing reads and decrypts a file's first piece alone (`VaultKey::name_of`), so a large image costs what a short note does; contents are opened only when read. Names not yet told are told on every core (`pothi_parallel_map::mapped`); names already told spawn no thread. `Sealed` keeps each folder's names once told and tells one again only when its file changed on disk (inode, length or modification time). A name not among them is looked for among the entries that came to the folder since (one read of the folder's list, opening only what is new) before it counts as free; names already told are trusted until the folder is next listed in full, as every scan does. So of two programs changing one name at once the scan decides, and a new name in a folder of thousands stays cheap. Nothing of this is written anywhere.
- **Only what this vault sealed is listed:** anything not named like an entry, links, folders without a readable name file, and files the vault's key can't open are left out. Of two entries with one name the first by random name is listed and the other logged by its random name; an entry told a second time, as when a listing and a lookup of one folder run together, is the same entry and no clash (D67).
- **A rename keeps the random name:** the entry moves first when the folder changes, then its sealed name is written again when the name changes (a file is sealed anew and replaced in one rename; a folder gets a new name file). A failure between the two leaves it moved under its old name; nothing is lost. A name the target folder already has is refused before anything moves.
- **The log never names an encrypted vault's notes** (D52): `Vault::warn` records what went wrong without its subject (`VaultError::without_subject`), and the layout logs entries by their random names. Errors returned to the app still carry vault paths, for showing to the user; the app logs an entry's name only through `Vault::log_name` and an error only through `Vault::log_text`, which give nothing of an encrypted vault's (D65).
- **Dropping the vault and every clone of it forgets the key**, which is how a vault locks. Nothing caches a key, a password or plaintext on disk.
- Tests lock keys with `Stretching::Minimal`; only the timing probe (`cargo bench -p pothi-vault`) uses the full cost.

## Importing (D66)

- **An `Import` copies and never replaces.** Sources are read, never changed or deleted. A file whose name is taken is a `Clash`, reported and left out; `Import::beside` brings kept ones in under the first free numbered name. A folder already in the vault is merged into.
- **Only what a vault lists comes in:** notes, images and folders. Hidden entries, links found inside a folder, other kinds of file, files over `MAX_IMAGE_BYTES`, unusable names and anything inside the vault's folder or holding it are left out with a `LeftOutReason`; the report lists the first 100 and counts all.
- **A link is followed only when the user chose it** (resolved once, and it comes in under the link's name). Every file is opened as itself (`O_NOFOLLOW`, `O_NONBLOCK`) and read within the size bound.
- **One entry per `step`,** so the driver can show progress and stop between two steps; the import holds no thread and no timer.
- **No log record.** A source's name is its name in the vault, which an encrypted vault keeps secret; reasons go to the report, for the user alone.
- **What an import takes is decided in one place** (`import::is_hidden`, `import::kind_of`, `import::contents_of`); the copy check walks a folder by the same functions, so the two never disagree about which files count.

## Checking copies and the old folder's trash (D74)

- **`Import::contents` brings a folder's contents to the vault's top level** under the same paths, for a vault made from that folder.
- **A `CopyCheck` reads every note and image under the folder again** and compares it with the vault's file of its path (`Vault::file_holds`), one per `step`. A file missing from the vault, different there, or unreadable in either place differs; so does a folder that can't be read. What an import leaves out is passed over. The report lists the first 100 that differ and counts all.
- **Only a `CheckedFolder` moves a folder outside a vault to the trash,** and only a report with no differing file gives one. It moves the folder itself, never through a link put in its place. No other code removes anything outside a vault.
- Its trash test runs in a child process with `XDG_DATA_HOME` in a temporary folder, as the vault's own does.

## Exporting (D75)

- **An `Export` writes a plain copy outside the vault and never replaces.** It writes one new entry of the folder it is given: the entry's own name, or `<vault folder>-exported` for the whole vault, numbered when taken (a link of that name counts as taken). Every file is made new (`create_new`), private to its owner (`0600`, folders `0700`).
- **The vault is read and never changed,** through `Vault::read_file`, within its size bound. A folder inside the vault's own folder is refused (`VaultError::IntoItself`): plain files never mix into a vault.
- **Nothing is written before the first `step`,** so whoever drives it can ask the user first; one entry per step. What can't be written is reported (the first 100 listed, all counted) and the rest goes on; when the top folder can't be made, nothing else is tried.
- **No log record,** as for imports. Versions are not exported.

## Watching

- `watch` never follows symbolic links (`with_follow_symlinks(false)`), so a link cannot extend the watch past the vault.
- Only changes that can alter the listing or a note's text count. Reads (`Access`) and metadata changes are left out, because Pothi's own reads and scans arrive as accesses and would set off endless checks; hidden paths and paths outside the root are left out too. A watch error or overflow (`need_rescan`) counts, since changes may have been missed.
- The watch only signals; it never reads or writes a note. What to do with a signal (rescan, read the open note again) is the app's.
- Dropping `VaultWatch` ends notify's loop, which drops the channel and ends the batching thread; no thread outlives the watch.

## Tests

- Tests use real files in `tempfile::TempDir` folders, never the user's notes. Unix-only behaviour (symlinks, modes) is tested with `std::os::unix`.
- **Tests never touch the user's trash.** The trash test runs itself again as a child process whose `XDG_DATA_HOME` (where the trash crate puts the home trash) is a temporary folder on the vault's file system, and checks that the child really ran one test.
