# Pothi

> **Context**
> - **What this is:** the standing instructions for every Claude Code session on Pothi, a pure-Rust markdown notes app in the spirit of Obsidian, built on libcosmic for the COSMIC desktop.
> - **Why it exists:** so each session, on any machine, works to the same enterprise-grade bar and knows the project's shape without re-deriving it.
> - **How the rules are organised:** this file holds what every session needs. Detailed standards live in `.claude/rules/` and load only when matching files are touched: `rust-code.md`, `design.md`, `libcosmic.md` (for `.rs`), `security.md` (for `.rs`, manifests, `Cargo.lock`, `deny.toml`), `editor.md` (for `crates/pothi-editor/`), `encryption.md` (for `crates/pothi-encryption/`), `highlight.md` (for `crates/pothi-highlight/`), `index.md` (for `crates/pothi-index/`), `markdown-dialect.md` (for `crates/pothi-markdown/`), `vault.md` (for `crates/pothi-vault/`), `markdown-docs.md` (for `.md`). Decisions and their reasons live in `docs/decisions.md`.
> - **Status:** the live-preview editor spike passed (`docs/editor-spike.md`); vault basics are built (D16, D18): open a folder, a file tree in the navigation bar, open and switch notes, Ctrl+S, undo (D19), and an unsaved-changes guard, hardened after an independent review (D20); the editor (D21) and the quality gates (D22) were reviewed too. Notes as files (D23) is built: create, rename, move and trash from the header and the tree's menu (D26, all confirmed by the user in a real window on 2026-12-13), the vault opens in the background (D27), and a file watcher follows changes made by other programs (D28, not yet tried in a real window). The index and links (D29) is under way: the index resolves links (D32), a click follows a link (D33), a link to a missing note asks for it (D34), and backlinks show in a docked panel (D35), all three confirmed by the user in a real window on 2026-12-13; a quick switcher (D36, Ctrl+O), a status bar with the Context panel's button (D37, D40) and suggestions of notes while `[[` is typed (D38) are confirmed too. A diagnostic log (D41), back and forward between notes (D42; its buttons confirmed by the user on 2026-12-13), a layered keymap behind every shortcut (D43) and the config file `~/.config/pothi/config.toml` (D44) are built; the keys and the config file are not yet tried in a real window. Drops from other apps froze both apps on Hyprland and are off (D45). The file tree is Pothi's own, and dragging a note from it into the open note links it there (D46); both confirmed by the user in a real window on 2026-12-13. Autosave (D47), closing the quick switcher with a click outside it (D48) and reopening the last vault and note (D49) are built, not yet tried in a real window; code blocks shaded and highlighted in 221 languages (D50) are built and confirmed by the user in a real window on 2026-12-13. Lists work as in Obsidian (D51): bullets, drawn checkboxes, Enter, Tab and Shift+Tab; tries in a real window on 2026-12-13 found numbered items keeping their old number when nested or moved out, fixed that day (numbered lists count again after every list edit); the user confirmed lists working in a real window afterwards. Notes keep earlier versions in the vault (D53), listed in the Context panel with what restoring one would change, and restored as one undoable edit; built, not yet tried in a real window. A rename keeps every link on its note (D54): other notes are rewritten on disk, the open note in the editor; built, not yet tried in a real window. Notes show the images they embed (D55): png, jpeg, webp and bmp, decoded off the UI thread within limits and kept in memory only, with a notice in place of any image not shown; built, not yet tried in a real window. A file dragged onto a folder in the tree moves there, links following (D57), confirmed by the user in a real window on 2026-12-13; the dragged file's name following the pointer was added after that try and is not yet tried. A heading folds the section under it from an arrow in the margin or `Ctrl+Shift+[`, and each note keeps its folds while Pothi runs (D58); the Context panel opens with the note's outline, where a click goes to a heading, and each of its sections folds (D59); both built, not yet tried in a real window. Encrypted vaults beside plain ones (D52), asked for by the user on 2026-12-13, are built; the design is settled (D56, `docs/encrypted-vaults.md`: the age format with a post-quantum key, one file per note, a password, a recovery key, locking when idle). Its storage is built: the crate that locks a vault's key and seals names and files (D60), and encrypted vaults in `pothi-vault` on the layout the user chose, which hides names and keeps the folder tree (D62), so the plain vault's code is shared: the vault reaches the disk through a layout (`layout.rs`), plain or sealed, and `Vault::create_encrypted`, `unlock` and `recover` give a vault like any other. The app opens them (D65, built 2026-12-14; unlocking was tried in a real window and works, the rest is untried there): a password dialog, creating a vault with its recovery key shown once, recovery with that key, a Lock button and `Ctrl+Shift+L`, a lock after 15 idle minutes, memory closed to other programs, and a state file and log that name none of its notes. Importing notes, images and folders into a vault (D66) is built, from the header, the tree's menu on a folder and two commands, with a count and a Stop button while it copies, the questions about taken names at the end and a report. Tried in a real window on 2026-12-14: a folder imported into an encrypted vault, and its report; the chooser for several files, the questions about taken names, Stop and a plain vault are not yet tried. Large vaults were timed on 2026-12-13 (`docs/performance.md`); since then a vault read again shares what did not change and indexing uses every core (D63). All quality gates run through `just check`. Every file is Pothi's own work; nothing from the unlicensed COSMIC template remains (D12).
> - **Last updated:** 2026-12-14.

## Project map

| Path | Holds |
|---|---|
| `src/` | The app. Its functional core: `session.rs` (the open note, saving and autosave, the question when a save fails, changes to files, following links, as effects), `file_change.rs` (a change to the vault's files and where paths end up), `file_form.rs` (the file dialog's state and name checks), `explorer.rs` (the file tree's listing, open folders, the selected folder and scans), `destination.rs` (where a followed link or a name typed in the quick switcher leads), `fuzzy_match.rs` (how well typed letters match a note's path), `note_lookup.rs` (which notes typed letters find, best first, shared by the switcher and link suggestions), `link_suggestions.rs` (the link being typed at the caret, the notes offered for it, and the edit a pick makes), `quick_switcher.rs` (the switcher's query, selection and choices), `recent_notes.rs` (notes opened this session), `version_history.rs` (the open note's versions in the Context panel and the one opened to compare, D53), `comparison.rs` (what restoring a version would change, line by line), `version_time.rs` (how a version's moment is named in the computer's time zone), `link_update.rs` (rewriting the links in other notes on disk after a rename, D54), `image_decoding.rs` (an image file's bytes turned into pixels within limits, D55), `note_images.rs` (the open note's images: which to read, the pictures held, what each embed shows), `navigation_history.rs` (the notes back and forward lead to, D42), `note_folds.rs` (the sections folded in each note, kept while Pothi runs, D58), `note_outline.rs` (the headings of the note in the editor, for the Context panel's outline, D59), `context_sections.rs` (which of the Context panel's sections are folded away), `file_drag.rs` (a note or image pressed in the file tree, when the press becomes a drag, the link or embed a drop on the note writes, D46, and the move a drop on a folder asks for, D57), `drag_label.rs` (the dragged file's name shown beside the pointer, D57), `app_command.rs` (the app's commands and their keymap ids, D43), `config_file.rs` (reading `config.toml`, D44), `state_file.rs` (Pothi's state folder, and the vault and note to reopen in `state.toml`, D49), `note_status.rs` (what the status bar tells about the open note), `press_sensor.rs` (a widget that reports every press on its content, so a click outside the quick switcher closes it, D48), `diagnostic_log.rs` (the log's filter, its file, how it starts over and how it starts, D41), `password_form.rs` (the dialog that asks for an encrypted vault's password, recovery key or new password, its checks and what it submits, D65), `secret_text.rs` (typed or shown secret text, wiped when dropped), `idle_lock.rs` (when an encrypted vault left alone locks), `import_flow.rs` (an import as the app follows it: the copying, the questions about taken names, the report, D66), `private_memory.rs` (Pothi's memory closed to other programs, open only for portal calls). `app.rs` is the libcosmic shell (the file tree, Pothi's own rows in the navigation bar's place, with their menu and drag, header buttons, dialogs, the password, recovery key and import dialogs, the Context panel with the outline, backlinks and versions, the status bar, background work and the vault's index, the vault's watch) |
| `crates/pothi-editor/` | The live-preview editor: `Document` model with its undo `History`, markdown styling (code blocks highlighted through `pothi-highlight`, list items in `markdown/list_items.rs`), list editing (`list_edits.rs`, D51), folded sections (`folds.rs`, D58), a line the app asks it to show (`reveal.rs`, D59), `LivePreview` widget with its suggestion list (`suggestions.rs`), its editing commands (`shortcuts.rs`, D43) and the images and embeds it shows under their lines (`embed_view.rs`, D55); headless widget tests in `tests/`, timing benches in `benches/`, a render-to-PNG tool in `examples/` |
| `crates/pothi-encryption/` | Vault encryption (D56, D60), bytes in and bytes out with no file I/O: `VaultKey` (a vault's one age post-quantum key, which seals and opens every file), kept only locked under a `Password` (scrypt, `Stretching`) and a `RecoveryKey`; `SealedFile` (an entry's name and contents, as laid out inside its ciphertext) |
| `crates/pothi-highlight/` | Code highlighting (D50): `Language` (found by a fence's info word, from the 221 definitions two-face bundles), `TokenKind` (what a piece of code is, with no colour), and `CodeHighlights` (a note's code blocks read line by line, kept between edits, within a budget) |
| `crates/pothi-keymap/` | Shortcuts (D43): `Chord` (a key with Ctrl, Alt, Shift or Super, read from a key press or from text like `Ctrl+Shift+S`), `Keymap` built from layers of `Bindings`, presets in `presets/*.toml`, and `keymap()`, which combines a preset with the user's settings and reports what it can't use |
| `crates/pothi-index/` | The index: every note's outline as a snapshot read from the vault on every core, sharing with the snapshot before whatever did not change (D63), with the images notes embed (D55), which file each link points to (`resolve`), the shortest link that names a note (`link_target`, D38), and backlinks with the line each sits on (D32, D35); which links a rename would turn elsewhere and how to point them back (`FileMoves`, D54); a timing probe in `benches/` |
| `crates/pothi-markdown/` | Pothi's markdown dialect: the one parser setup (`parse`, giving `Events`) the editor and the index share, with `pulldown-cmark` re-exported (no other crate may depend on the parser directly, D30), and `outline`: a note's headings, links and tags (D31), with where each link's target is written and how a target is spelled (`written_target.rs`, D54); what an image or embed shows and the width it asks for (`embed.rs`, D55) |
| `crates/pothi-parallel-map/` | One function, `mapped`: a piece of work done for every item of a list on every core, in order, with scoped threads (D63, D64); the index and the vault's encrypted listing use it |
| `crates/pothi-vault/` | The vault: a folder of notes, listed as a `Tree`, read, and written atomically with conflict checks; paths confined by `VaultPath`; how entries are named and stored on disk kept behind one seam (`layout.rs`, with `layout/plain.rs` for plain vaults, D62); watched for changes other programs make (`VaultWatch`); earlier versions of notes kept in `.pothi/versions/` and thinned over time (`vault/versions.rs`, `version_name.rs`, `version_schedule.rs`, D53); encrypted vaults (D62): the sealed layout, the same tree under random names with every name and file sealed (`layout/sealed.rs`), the key files beside it (`encrypted_folder.rs`), and making, unlocking and recovering one (`vault/encrypted.rs`); bringing notes, images and folders in from outside, one per step, with clashes and what was left out reported (`import.rs`, D66) |
| `docs/decisions.md` | Every settled decision (D-numbers) with rejected alternatives, and open questions (O-numbers). Read it before proposing a change of direction |
| `docs/project-analysis.md` | Assessment, gaps against Obsidian, risks, a proposed roadmap and recommendations on the open questions (proposal only, 2026-12-13) |
| `docs/encrypted-vaults.md` | The encrypted-vault design (D52, D56): what it protects against and what it can't, and each choice the user made with the options not taken (settled 2026-12-13), what is built so far and the review of the crates `age` brings |
| `docs/performance.md` | What large vaults cost (5,000 to 50,000 notes, measured 2026-12-13), where the time and memory go, what was done about it (D63) and what is still proposed |
| `docs/editor-spike.md` | The editor spike's question, pass/fail criteria and findings |
| `.claude/rules/` | Path-scoped standards (see Context above) |
| `resources/`, `i18n/` | Desktop entry, AppStream metainfo, icon and the welcome note; Fluent translations |
| `xtask/` | Project automation in Rust (the `cargo xtask` pattern): the coverage gate |
| `justfile` | Every quality gate (`just check`), plus run and install recipes |
| `.githooks/pre-push`, `.github/workflows/check.yml` | Where the gates run (D15): before each push (from a clean tree, D22), and on GitHub for every push to any branch plus a daily advisory scan |
| `deny.toml` | Supply-chain policy: advisories, allowed licenses, banned crates, allowed sources (D12, D13) |

New crates go under `crates/`, one responsibility each, named by the noun they own.

## Commands

| Purpose | Command |
|---|---|
| **Every gate** (the definition of done) | `just check` = `fmt-check`, `lint`, `doc`, `deny`, `coverage` |
| Format | `just fmt` (check only: `just fmt-check`) |
| Static analysis | `just lint` (clippy at the D11 bar, warnings as errors) |
| API docs | `just doc` (rustdoc, warnings as errors, so broken doc links fail) |
| Supply chain | `just deny` (vulnerabilities, licenses, bans, sources) |
| Tests | `just test`; with the coverage gate: `just coverage` |
| Settings | `~/.config/pothi/config.toml` (D44): `[keymap]` takes `preset` and `[keymap.commands]`, such as `"note.save" = ["Ctrl+Shift+S"]`; `[encrypted_vaults]` takes `lock_after_minutes` (D65) |
| State file | `~/.local/state/pothi/state.toml` (D49): the vault and note to reopen; Pothi writes it, deleting it is safe |
| Diagnostic log | `POTHI_LOG=debug just run` (`tracing-subscriber` filter syntax; default `warn`); the file is `~/.local/state/pothi/pothi.log` (D41) |
| Run | `just run`; `just run path/to/folder` opens it as the vault; `just run path/to/note.md` opens the note in its folder |
| Turn on the pre-push hook (once per clone) | `just install-hooks` |
| Timing probes | `cargo bench -p pothi-editor`, `cargo bench -p pothi-index` (`POTHI_BENCH_VAULT=<folder>` also times a real folder, read only), `cargo bench -p pothi-vault` (encrypted vaults, and `--bench import` for imports; print timings, assert nothing) |
| Render the editor to PNGs | `cargo run -p pothi-editor --example snapshots` (to `target/snapshots/`) |

`just` alone lists every recipe. Raw cargo commands always take `--workspace`, so libcosmic compiles once with one feature set. The main machine has no rustup (Arch's `rust` package), so `rust-toolchain.toml` would be ignored there, and `just coverage` points cargo-llvm-cov at the system LLVM, whose version matches rustc's.

**Coverage gate (D14):** `just coverage` holds three rules from `[workspace.metadata.coverage]` in `Cargo.toml`:
- **Workspace floor:** total line coverage may not drop.
- **Core floor:** core code (everything outside `shell-paths`) is held near 98%.
- **New code:** the coverable lines a change adds must be at least 80% covered; changes adding under 20 such lines are exempt.

Coverage counts code, not tests: unit tests live in each module's sibling `tests.rs` (D25), which the gate leaves out, and a test module written inline fails the gate. The two floors are ratchets: the gate raises them as coverage improves, and a raised floor is committed with the change that raised it. Loosening the policy (a lower floor or target, a new shell or untested path) fails unless the same change records why in `docs/decisions.md`. Shell files (UI and I/O glue) hold no logic of their own: logic in one moves to a core module, where it is tested.

## Non-negotiables

1. **Zero warnings.** The bar is `[workspace.lints]` in the root `Cargo.toml` (clippy pedantic, `missing_docs`, `unreachable_pub`, `unsafe_code = "forbid"`; D11). Fix code rather than silencing; a genuine exception is `#[expect(lint, reason = "...")]` at the narrowest scope.
2. **Every public item has a rustdoc comment** that leads with why it exists and states its contract, describing only what it is now (`.claude/rules/rust-code.md`).
3. **Tests come with every logic change**; a bug fix starts with a failing test.
4. **Notes are sacred.** No code path may lose or corrupt a user's note. Only `pothi-vault` writes notes: atomically, conflict-checked, never through a link (`.claude/rules/vault.md`). Tests use temporary folders, never real notes.
5. **Plain hyphens only** (`-`), never em or en dashes, anywhere: code, comments, docs, commit messages, UI text.
6. **SPDX header** `// SPDX-License-Identifier: MIT OR Apache-2.0` on every source file.
7. **No known vulnerabilities and no license Pothi can't ship under** (D12). `just deny` passes. Allowed: permissive licenses and MPL-2.0. Never GPL, LGPL, AGPL, or code without a license. Every new dependency is reviewed and justified (`.claude/rules/security.md`).
8. **Notes and plugins are untrusted input.** Paths stay inside the vault, links open only on a click and only for web and mail, and nothing reaches the network without a user action (`.claude/rules/security.md`).

## Architecture in one breath

Models (no UI types) sit under widgets, which sit under the app; dependencies point downward only. The app owns state, widgets publish messages, and `update` applies them. Pothi's own features use the same extension points as third-party plugins, which run as WebAssembly and contribute UI as data (D7). See `.claude/rules/design.md` for SOLID, DRY, KISS and patterns as applied here.

## Workflow

- **Decisions:** read `docs/decisions.md` before changing direction. Settled decisions are not reopened silently. New ones get the next D-number, with rejected alternatives and reasons, in the same commit. Open questions belong to the user.
- **When unsure, verify or ask.** Check what can be checked (source, docs, a test run). Ask the user what only they can answer: one question at a time, recommended option first, real trade-offs for each.
- **DRY vs KISS conflicts** go to the user with the concrete trade-off; they are never settled silently.
- **Commits:** commit and push to `main` as work goes (D8), in small, logical commits. No `Co-Authored-By` trailer. Messages follow [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/) (user, 2026-12-13), checked by `.githooks/commit-msg`:
  - Subject: `type(scope): summary`, at most 72 characters, imperative, starting in lowercase, no closing period. Example: `feat(editor): hide wikilink brackets away from the caret`.
  - Types: `feat` (user-visible capability), `fix` (bug), `perf`, `refactor` (no behaviour change), `test`, `docs`, `style` (formatting only), `build` (manifests, dependencies, justfile), `ci`, `chore` (repo upkeep), `revert`.
  - Scope (required): the area touched, by its noun: `app`, `editor`, `vault`, `encryption`, `index`, `markdown`, `parallel`, `xtask`, `coverage`, `deps`, `rules`, `i18n`, `resources`, `ci`, `repo`. Pick the one that best names the change; a change that spans many areas is usually several commits.
  - Breaking change: `!` after the scope, plus a `BREAKING CHANGE:` footer saying what breaks.
  - Body: why the change exists and what it affects, wrapped at 72 columns.
  - Voice: the committer's own words (user, 2026-12-13; also in the user's global agreement since that day). State the change and its reason directly; never narrate the person committing in the third person ("The user asked for...", "The user tried..."). A check done by hand reads "Tried in a real window: ...". "The user" in a message means a person using Pothi.

## Definition of done

A change is done when all of these hold, and not before:

- [ ] `just check` passes: format, lint, docs, supply chain, and tests with coverage at or above its floor
- [ ] New logic has tests (core stays near 98%, new lines at least 80% covered); a raised coverage floor is committed
- [ ] Public items carry rustdoc comments per the rules; comments touched by the change still describe the code as it now is
- [ ] Docs, decisions and rules affected by the change are updated in the same commit
- [ ] Anything not verified (for example, behaviour that needs a window) is reported as unverified
- [ ] Committed and pushed

## How these rules evolve

The rules get better every time something goes wrong or something gets decided. In the same commit as the triggering change:

| What happened | Where it goes |
|---|---|
| The user corrects a habit or sets a convention | The matching `.claude/rules/` file, or this file if it applies everywhere |
| A toolkit or library fact cost time | `.claude/rules/libcosmic.md` (or a new rule file for that library) |
| An invariant of one crate becomes clear | That crate's rule file, scoped by `paths:` |
| A product or architecture choice is made | `docs/decisions.md` |
| A quality measure improves | Raise its floor so it cannot slip back (coverage does this itself) |
| A dependency, license or source is accepted or refused | `deny.toml`, with the reason in the commit; a policy change goes in `docs/decisions.md` |
| A security weakness is found | Fix it, tell the user, and add the rule that would have prevented it to `.claude/rules/security.md` |

Keep this file under 200 lines: move detail into `.claude/rules/` or `docs/`. Rules copied from the user's global working agreement say so in their Context block; when either copy changes, update the other. At the end of each milestone, prune rules that no longer apply and refresh the Last updated dates.
