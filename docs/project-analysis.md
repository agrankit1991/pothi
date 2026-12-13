# Pothi project analysis

> **Context**
> - **What this is:** an assessment of Pothi as of 2026-12-13: what works, how sound the architecture is, what is missing compared with Obsidian, the main risks, and a proposed path forward. It is analysis and proposal; nothing here is decided until the user says so in `docs/decisions.md`.
> - **Why it exists:** the user asked for project analysis during the overnight session of 2026-12-12 to 2026-12-13, to inform O3 (what comes after vault basics) and the other open questions.
> - **Environment:** the numbers below come from this repository at the commit that added D22 on the main machine (Arch Linux, Rust 1.100.1, libcosmic `b713738b`), measured 2026-12-13.
> - **How we got here:** written after the editor spike (D9), vault basics (D16, D18) and undo (D19) were built and pushed. An independent review of the vault and session the same night found eleven issues; the data-loss and security ones are fixed and the rest are recorded as known limits (D20). A second review, of the editor, found nine more, all fixed (D21). A third, of the quality gates, found ten ways a change could pass a gate it should fail; all are fixed, and the corrected coverage measure lowered the reported figures (D22). The Obsidian comparison is from Claude's knowledge of Obsidian up to mid-2026 and was **not re-checked** against Obsidian's current release.
> - **Status:** proposal. Recommendations are marked as such; the open questions they touch (O1, O2, O4, O5, O8, O9, O11) still belong to the user. O3 and O10 were answered on 2026-12-13: notes as files next (D23) and install the COSMIC icon theme (D24).
> - **Last updated:** 2026-12-13.

## Where Pothi stands

**Works today** (tested headless; the real window has run but has not been looked at since vault basics):
- Live-preview markdown editing: headings, bold, italic, strikethrough, code, links, wikilinks; markup hidden away from the caret; Hindi and other complex scripts shape and move by grapheme cluster; input methods; mouse selection; clipboard.
- A vault: open a folder (button or command line), a file tree in the navigation bar, open and switch notes, save with Ctrl+S, an unsaved-changes guard on every way out, conflict prompts when a note changed or vanished on disk.
- Undo and redo, grouped by word and by deletion run.

**Size and checks:**

| Part | Lines of Rust | Holds |
|---|---|---|
| `crates/pothi-editor` | 3,253 (plus 887 of widget tests) | Document model, undo history, markdown styling, display mapping, the widget |
| `crates/pothi-vault` | 1,103 | Paths, tree, atomic and conflict-checked note storage |
| `src/` (the app) | 2,041 | Session (functional core), libcosmic shell, i18n |
| `xtask` | 1,890 | The coverage gate |

- 201 tests. Line coverage of the code under test (unit-test modules left out, D22): 93.9% overall and 99.6% in core code. Zero lint warnings at the pedantic bar.
- Among 673 locked packages: no disallowed license and no vulnerability advisory. Nine transitive advisories that no compatible update fixes (two unsound, seven unmaintained, all through libcosmic) are ignored with their reasons in `deny.toml` (D22).
- Every gate runs before each push and on GitHub (D15).

## Architecture assessment

**Strengths:**
- **Clear layering.** Models (`Document`, `Vault`, `Session`) have no UI types; the shell only wires. That is why UI behaviour such as the unsaved-changes guard is tested without a window.
- **Data safety is designed in, not bolted on.** One crate writes notes; writes are atomic and conflict-checked; paths are confined by type (`VaultPath`); every race found while building the session, or by the independent review (D20), has a test.
- **Quality ratchets.** Coverage floors only rise, the lint bar only rises, and supply-chain checks run daily, so quality can't quietly slip.

**Weaknesses, in order of how soon they bite:**
1. **The whole note is restyled on every keystroke.** About 5 ms for a 5,000-line (312 KB) note in a release build, against a 16.7 ms frame; about 3.5 ms of that is pulldown-cmark's parse of the whole note (measured 2026-12-13 after D21), so trimming Pothi's own work cannot fix it and only re-parsing less can. Debug builds and longer notes will stutter. The fix is restyling only the changed block (markdown blocks are separated by blank lines, so a change rarely affects more than its block).
2. **The vault has no index.** Every feature that makes Obsidian useful (links, backlinks, search, the quick switcher, renaming with link updates, tags, the graph) needs a map of notes to their titles, links and tags, kept current. Today there is only the file tree, scanned once.
3. **No file watching.** Edits made outside Pothi (a sync tool, another editor, `git pull`) show up only when a note is reopened; the tree never refreshes. Saving still refuses to overwrite such changes (D18), so this is stale display, not lost text.
4. **One document at a time.** `Session` holds one open note. Tabs or split panes would need several sessions and a way to route saves and prompts to the right one. That is cheaper to design now than to retrofit.
5. **Scanning blocks the window** (D18 known limit). Harmless for normal vaults, but opening the home folder by mistake freezes Pothi while it walks every directory.

## Gaps compared with Obsidian

Grouped by what each feature depends on. "Index" means the note index from weakness 2.

| Area | Obsidian has | Pothi | Depends on |
|---|---|---|---|
| Notes | Create, rename, move, delete (to trash) | Open and save only | Vault operations |
| Links | Follow `[[wikilinks]]`, autocomplete, rename updates links, unresolved links | Styled only, not followable | Index |
| Discovery | Quick switcher, full-text search, backlinks and outgoing links panes, tags pane | None | Index |
| Editing | Tables, task checkboxes, callouts, embeds (`![[...]]`), images, code highlighting, math, footnotes | Inline styles, headings, code spans | Editor and markdown work |
| Layout | Tabs, splits, pinned panes, outline pane | One editor | Several sessions |
| Workflow | Command palette, daily notes, templates, hotkey settings | Ctrl+S and editor keys | Commands registry |
| Look | Themes, CSS snippets, reading view | Follows COSMIC's theme | COSMIC theming |
| Extending | Community plugins (JavaScript, full access) | Planned: WebAssembly, sandboxed (D7) | Commands registry, index, O1, O2 |
| Sync and mobile | Obsidian Sync, mobile apps | None; any file sync works on the folder | Out of scope so far |

## Risks

| Risk | Likelihood | Impact | Mitigation in place or proposed |
|---|---|---|---|
| libcosmic is a git dependency without releases; a bump can break APIs or pull in a GPL crate | High over months | Medium | The revision is pinned in `Cargo.lock`; `deny.toml` bans the known GPL crates; `libcosmic.md` lists facts to re-check after a bump. **Proposed:** bump on purpose, in its own commit, with `just check` and a look at the real window |
| The editor's hardest parts (input methods, the real clipboard, right-to-left text) are verified headless only | Medium | High for Hindi typing | **Proposed:** a short manual checklist run in a real window after each editor change (`docs/editor-spike.md` lists what the simulator can't reach) |
| Typing lag on long notes (weakness 1) | Medium | Medium | Incremental restyling before notes get long |
| Notes edited by two programs at once (sync tools) | Medium | High if it went wrong | Saves refuse to overwrite outside changes (D18). **Proposed:** a file watcher that reloads clean notes and flags dirty ones |
| The markdown parser meets hostile input (deep nesting, huge lines) | Low | Medium (a hang or crash) | `security.md` forbids unbounded recursion; `markdown` and `display` are tested on pathological notes and 300 seeded random ones, and styling stays linear under deep nesting (D21). **Proposed:** a coverage-guided fuzzer later (`cargo-fuzz` needs a nightly toolchain; not checked on this machine) |
| A crash mid-save leaves a hidden `.pothi-tmp` file in the vault (D20 known limit) | Low | Low (the note itself is intact; the leftover may hold newer text) | **Proposed:** on opening a vault, list leftovers so the user can recover or delete them |
| Icons blank outside COSMIC | Certain on a desktop without the COSMIC icon theme | Low (tooltips still work) | D24: install the theme on this machine; a package of Pothi would depend on it, or a fallback would come then |
| Plugin API locks in early mistakes | Medium | High once others write plugins | Build first-party features on the same extension points first (D7) and version the WIT world |

## Proposed roadmap (for O3)

A proposal ordered so each step builds the foundation the next needs. The user decides.

1. **Notes as files, properly.** Create, rename, delete (to the system trash) and move notes from the tree; a file watcher that refreshes the tree and reloads clean notes; non-blocking scanning. *Why first:* daily use needs it, and the watcher's events are the input the index needs.
2. **The index and links.** A `pothi-index` crate: titles, headings, wikilinks and tags per note, updated incrementally from saves and watcher events. Then follow a wikilink on click, a quick switcher (Ctrl+O), a backlinks panel, and rename that updates links. *Why next:* this is what makes it a knowledge base rather than an editor.
3. **A command registry.** Every action (save, new note, switch, follow link) registered as a named command with a default key, and a command palette over them. *Why here:* it is the first real extension point, so plugins later register into the same place (D7, open/closed).
4. **The plugin host** (after O1 and O2). Its first capabilities are reading notes through the index and registering commands, both already used by Pothi's own features by then.
5. **Search, tabs and splits, settings, then the richer editing features** (tables, tasks, embeds, code highlighting) in whatever order the user's own note-taking needs.

Alongside every step: incremental restyling before notes get long, and a fuzz test for the markdown parser.

## Recommendations on the open questions

These are recommendations only; each question stays open until the user answers it.

| Question | Recommendation | Why |
|---|---|---|
| O1: wasmtime with WIT, or extism | wasmtime with the component model and WIT | Typed, versioned interfaces suit "Pothi's features use the same extension points" (D7); extism's untyped byte calls push validation into every plugin call |
| O2: "plugin" or "extension" | "plugin" | It is what Obsidian users already say, and Pothi is in Obsidian's spirit |
| O3: what next (answered: D23, notes as files; then D29, the index and links) | The roadmap above, starting with notes as files | Each step lays the foundation the next needs |
| O4: editor approach | Settled in practice by the spike (a custom widget on cosmic-text); worth closing formally | The spike passed C1 to C7 (`docs/editor-spike.md`) |
| O5: other platforms | Linux only until the core features exist | libcosmic support elsewhere is unverified, and every platform multiplies manual checks |
| O8: autosave | Autosave after a short pause (about 1 s), keeping the conflict check | Obsidian users expect it, and the conflict check already protects outside edits |
| O9: reopen the last vault | Yes | One small config file, and starting on the welcome note every time is friction |
| O10: icons outside COSMIC (answered: D24, install) | Install `cosmic-icon-theme` now | No code, the right icons for the COSMIC move, and a fallback can come later if Pothi is ever packaged for other desktops |
| O11: unused-dependency check | Install `cargo-machete` and add it to `just check` and CI | Cargo's lint misses the two crates built on libcosmic, which hold most dependencies; a false positive costs one ignore line, while an unused crate is attack surface |

## Working notes

- Refresh the numbers in "Where Pothi stands" with `just check` (coverage), `grep -rh '#\[test\]' src crates xtask | wc -l` (tests) and `cat <dir>/*.rs | wc -l` (lines).
- When a recommendation here is accepted, record it as a decision in `docs/decisions.md` and mark it here as decided, or delete this document once the roadmap lives there.
