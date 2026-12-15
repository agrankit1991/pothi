---
paths:
  - "**/*.rs"
  - "**/Cargo.toml"
  - "Cargo.lock"
  - "deny.toml"
---

# Security and licensing

> **Context**
> - **What this is:** the security and licensing rules for Pothi's code and dependencies. Loads when Rust code, a manifest, `Cargo.lock` or `deny.toml` is read or edited.
> - **Why:** the user asked, on 2026-12-12, for no vulnerabilities and no licenses the project cannot legally ship under MIT OR Apache-2.0 (D12). Pothi opens notes that may come from anyone and will run third-party plugins, so notes and plugins are untrusted input.
> - **Enforced by:** `cargo deny check` (advisories, licenses, bans, sources; policy in `deny.toml`), `unsafe_code = "forbid"` and the lint bar (D11). Both run in `just check`.
> - **Last updated:** 2026-12-16 (what a search finds, D79; which addresses a click hands to the desktop, D81, after a question, D82; replacing across the vault, D86; documents kept for tabs, D91).

## Dependencies

- `cargo deny check` passes: no RustSec advisory (vulnerable, unsound, unmaintained or yanked crate) anywhere in the tree, only licenses allowed by D12, only crates.io and the reviewed git repositories in `deny.toml`.
- **An advisory is ignored only when no compatible update fixes it** and the crate arrives through a dependency Pothi can't change. The ignore in `deny.toml` names the advisory ID and the reason, and goes in the decision log (D22). Whenever libcosmic moves in `Cargo.lock`, re-run `cargo deny check advisories` with the ignores removed and drop every one that no longer applies.
- **A license clarification names the exact version checked** (`crate@version`), so a new version fails until its license is checked again.
- **Licenses (D12):** permissive licenses and MPL-2.0 are allowed. GPL, LGPL and AGPL are not: Rust links statically, so they would put every distributed build under their terms. Code with no license is not used at all. A new license goes into `deny.toml` only after checking it fits, with the reason in the commit.
- **Before adding a crate:** check that std or an existing dependency doesn't already cover the need; check its license, maintenance (recent releases, more than one maintainer where possible), use of `unsafe`, build script, and how many crates it pulls in (`cargo tree -i <crate>`). Turn off default features that aren't needed. The commit message says why the crate is worth it.
- `Cargo.lock` is committed. Dependency updates are their own commits, with the lock diff reviewed and `cargo deny check` run.
- An advisory is ignored only with a decision-log entry saying why it does not apply and when it is re-checked.
- The advisory database changes daily, so `cargo deny check advisories` is re-run before each release even when no code changed.

## Untrusted input

- **Notes are untrusted.** Markdown may come from shared vaults or downloads. Parsing and rendering never panic, never hang, and never recurse in proportion to input nesting without a bound.
- **Versions are compared within a bound** (D53). The comparison matches shared lines at both ends, then compares the rest in full only up to 4,000,000 line pairs (8 MB) and shows the rest as replaced whole; the panel holds at most 400 rows. Versions are read and compared off the UI thread.
- **Code in notes is untrusted too** (D50). Highlighting reads at most 64 KiB of code per note and no line over 4 KiB, and fancy-regex's backtracking limit turns a runaway pattern into no match, so a crafted code block costs a bounded pause and never a hang or a panic.
- **Images in notes are untrusted too** (D55). They are decoded by their content, only as png, jpeg, webp or bmp (pure-Rust decoders), within 16384 pixels a side and 256 MiB decoded, checked before the pixels are allocated, and the file read is capped at 64 MiB. Decoding runs off the UI thread. SVG stays off until Pothi gives usvg its own options: iced renders SVG with usvg's defaults, which read any file an SVG names, at any path (a named pipe would hang it). GIF waits for its decoder's review, AVIF's decoder is C.
- **Imported files are untrusted too** (D66). A source is opened as itself (`O_NOFOLLOW`, never waiting on a pipe), read within 64 MiB, and comes in only as a note or an image; links found inside a folder, hidden entries and anything inside the vault's own folder are left out. An import never replaces a file in the vault and never changes or deletes a source; the one way an original leaves its place is the user's own choice after a folder was encrypted into a new vault and every copy was read back the same (D74, `CheckedFolder`), and then it goes to the desktop's trash whole, with the report saying its notes stay readable there until the trash is emptied. It writes no log record (a source's name is its name in the vault), and its report tells the user that the originals remain, readable by other programs.
- **Patterns typed into a search are bounded** (D77, D79). Text looked for, as typed or as a regular expression, and the names that filter a vault search are matched by the `regex` crate (its tags are compared as plain text, D84), whose work grows with the text read whatever the pattern, and which refuses a pattern too large to build (`InvalidPattern`, and a name filter over 1 MiB passes no note). A vault search keeps at most 1,000 lines of about 200 bytes each, reads off the UI thread, and stops when a newer search starts.
- **Paths stay inside the vault.** Every path that comes from note content (wikilinks, embeds, attachments) is resolved, canonicalised and checked to lie under the vault root; `..` and symlinks that lead outside are refused.
- **Check at the moment of use, on every path.** Containment is checked each time a file is opened, the vault folder itself included, never from a path resolved earlier; only regular files are read or written, since a pipe or device can block or misbehave. (A top-level note once skipped the check; D20.)
- **Links open only on a user's click,** and only for `http`, `https` and `mailto`. Local file targets are shown inside Pothi or revealed in the file manager, never executed. `pothi_markdown::WebAddress` is the one place that says which addresses leave Pothi (D81): it refuses every other scheme, an address without a host, blanks and control characters, and anything over 8 KiB, and only a `WebAddress` reaches the desktop's `OpenURI` portal, after the user agreed to a question that shows the site it leads to (D82, `src/link_question.rs`): the site is `WebAddress::site`, the host a browser goes to, never the label and never a name before `@`. A new kind of address is added there, with its reason in `docs/decisions.md`. The address is note text: it goes into no log record.
- **Plugin data is untrusted.** The host validates everything a plugin returns. Plugins run in the WebAssembly sandbox (D7) with explicit, least-privilege capability grants; a plugin reaches files or the network only through capabilities the user granted.

## Privacy and data safety

- No network access without an explicit user action, and no telemetry. Remote images in notes are not fetched (a notice shows in their place, D55), because fetching reveals what is being read.
- **Decoded images stay in memory** (D55): pictures are held for the open note only, at most 512 MiB, and dropped when another note opens; nothing decoded is written to disk.
- Note contents never go into logs or error messages.
- **No copies of note contents on disk** beyond the notes themselves: no thumbnail, index or search caches written out. Encrypted vaults (D52) will hold plaintext only in Pothi's memory, and a cache written today would leak them later. A feature that needs a cache on disk asks first. The one exception is the user's: note versions in the vault's `.pothi/versions/` (D53), encrypted in an encrypted vault like its notes. An export (D75) is the user's own copy, not a cache: it is written only after a dialog named the place and, for an encrypted vault, said that the files are readable by other programs; its files are private to their owner (`0600`, folders `0700`) and never go into a vault's own folder.
- **A tab's document stays in memory** (D91). The documents kept for tabs that are not showing are note text: `NoteTabs` holds them, at most 16, never written anywhere, and they go when the session starts over, which a vault closing or locking does. A kept document is shown only after its note was read from disk again, so it never overwrites what another program wrote.
- **What a search finds stays in memory** (D77, D79). The lines the vault's search found and the note it previews are note text: they are held by `VaultSearch` alone, never written to disk or to the log, and dropped when the vault locks or closes (`Pothi::forget_vault` calls `VaultSearch::forget`). No index of words is kept on disk: each search reads the notes again. Messages that carry found lines or a note's text are never logged.
- **Vault encryption goes through `pothi-encryption` alone** (D60), which uses the `age` crate and no cryptography of Pothi's own; its rules are `.claude/rules/encryption.md`. No other crate encrypts or decrypts; `pothi-vault` stores what it returns (the sealed layout, D62). No log record names an encrypted vault's notes: the vault logs random names and failures without their subject, and the app does the same wherever `Vault::is_encrypted` holds.
- **The state file (D49)** names the vault and note last open, so it is private too: its folder 0700 and the file 0600 on unix, replaced whole by a rename. Of an encrypted vault it holds the folder alone, never a note (`LastPlace::of`, D65).
- **An encrypted vault's secrets in the app (D65):** a typed password and a shown recovery key live in `SecretText` (wiped when dropped, printed as `SecretText(..)`), never in a plain `String` field or a message that prints one. Only the Copy button of the recovery key's dialog puts a secret on the clipboard, and Pothi empties the clipboard 30 seconds later unless it shows other text (D70, `src/copied_secret.rs`); nothing else copies one there, and a clipboard read is carried as `SecretText` too. From the first password dialog the process is closed to other programs (`src/private_memory.rs`); every call to the desktop portal holds `private_memory::open_for_portal()` for its length, or the portal refuses it. Log records about a vault's entries go through `Vault::log_name` and `Vault::log_text`; the session logs an error shown for an encrypted vault without its text.
- **The diagnostic log (D41)** is private: its folder is created 0700 and the file 0600 on unix, since records name notes' paths. Pothi's own records never hold note contents; at `trace` level, records from other crates may include data they handle (not verified crate by crate), which is why the default keeps warnings and errors only.
- **Pothi takes no drops from other apps** (D45): on Hyprland a drop never finishes and stalls every app the drag touched. When drops return, they accept Copy only (D40): a drag source that honours Move deletes its file once dropped, so a Move drop would remove the note the user dragged in.
- Note writes are atomic (write to a temporary file in the same directory, then rename) and never follow a symlink out of the vault.
- **A change to many notes at once asks first and can be taken back** (D86). Replacing across the vault starts only after a question that names how much it changes; each note is written through `Vault::rewrite_once_kept`, so only a note still as it was read is written, and only once its text from before is a version. The text looked for and the text put in are the user's words about notes: neither is logged. New work of this kind (a rename of a tag in every note, say) follows the same three rules.
- No secrets in the repository. Personal and machine-specific files stay git-ignored (`CLAUDE.local.md`, `.claude/settings.local.json`).

## Code

- `unsafe_code = "forbid"` holds for every crate. Lifting it needs a decision-log entry naming the exact need.
- Security-relevant findings (a vulnerable dependency, an unsafe pattern, a license problem) are reported to the user when found, in addition to being fixed.
