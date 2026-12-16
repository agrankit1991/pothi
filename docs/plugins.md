# Pothi plugins: the host, proposed

> **Context**
> - **What this is:** the design of Pothi's plugin host: what a plugin is given, how it is kept in its box, the order to build it in, and the five questions only the user could answer, with the answers. Two of its four steps are built: the crate `pothi-plugins` (D100) and the app running plugins the user turned on (D101). The third is under way: the todo list as a plugin inside Pothi (D103), with the built-in list still to be removed. The fourth is built: the settings screen lists plugins and turns them on and off (D104).
> - **Why it exists:** the user asked on 2026-12-16 to "also work on plugins", starting with a todo list. The decisions already made are in `docs/decisions.md` (D7: plugins are WebAssembly and contribute UI as data; D92: they are called plugins, they run on wasmtime with the component model, and the todo list is the first plugin-style feature; D97: the todo list, built into Pothi from the four things a plugin will be given). What was left was design that grants code access to notes, which was not Claude's to settle alone; the user settled it on 2026-12-16 (D99).
> - **Environment** (checked 2026-12-16): Arch Linux, Rust 1.100.1 from Arch's `rust` package, no rustup. The user installed Arch's `rust-wasm` 1:1.100.1-1 (the `wasm32-*` targets, `wasm32-unknown-unknown` and `wasm32-wasip2` among them) and `wasm-tools` 1.263.0 that day. No `cargo-component` or `wasmtime` command is installed, and none is needed.
> - **How we got here:** Claude checked the runtime before adding it, as promised when the user chose it. The check was made in a scratch project outside the repository (`wasmtime = "=51.0.1"`, default features off, features `runtime`, `cranelift`, `component-model`, `std`), resolved with `cargo generate-lockfile` and run through Pothi's own `deny.toml`. Once the user had answered the five questions and installed the targets, a probe plugin was built two ways to learn what a plugin imports (below): the plain `wasm32-wasip2` build was the first idea and failed the purpose, since it imports 14 WASI interfaces the host does not offer.
> - **Status:** the design is settled by the user's answers of 2026-12-16 (D99, at the end of this file); the rest is Claude's within them, open to review. Steps 1 and 2 of four are built and tested (D100, D101): `crates/pothi-plugins` with the contract, the sandbox and its limits, and the app, which runs the plugins a `[plugins.<name>]` section of `config.toml` turns on, lists their commands in the palette and draws their panels in the Context panel. Not built: the settings page (step 4), so turning a plugin on means editing the config file; the todo list as a plugin (step 3). Tested headless and seen in a rendered picture; nothing was tried in a real window.
> - **Working notes:** to repeat the check, make an empty cargo project with the dependency line above, copy `deny.toml` into it and run `cargo deny check`. `just plugin-fixtures` rebuilds the plugins the host's tests load; the crate's rules are `.claude/rules/plugins.md`.
> - **Last updated:** 2026-12-16.

## What is already decided

| Decision | Where |
|---|---|
| Plugins run as WebAssembly and contribute UI as data; Pothi's own features use the same extension points | D7 |
| The concept is called "plugins" | D92 |
| The runtime is wasmtime with the component model, one WIT interface as the contract | D92 |
| The first plugin-style feature is a todo list | D92, built as D97 |
| Notes and plugins are untrusted input; a plugin reaches files or the network only through capabilities the user granted | `.claude/rules/security.md` |

## What the check of wasmtime found (2026-12-16)

- **Version:** the newest stable release is 51.0.1; 52.0.0 is a release candidate. It needs Rust 1.98; this machine has 1.100.1.
- **License:** `Apache-2.0 WITH LLVM-exception`, which `deny.toml` already allows.
- **Weight, with the minimal features above:** 117 packages, 54 of them new to Pothi (665 today). The new ones are wasmtime's own crates, the Cranelift compiler, and the WebAssembly and WIT readers (`wasmparser`, `wit-parser`, `wit-component` and the like).
- **Pothi's policy passes unchanged:** `cargo deny check` in the scratch project reported `advisories ok, bans ok, licenses ok, sources ok`. Its licenses: MIT or Apache-2.0 for most, `Apache-2.0 WITH LLVM-exception` for 29, and one each of Zlib, BSD-3-Clause and Unicode-3.0 terms, all on the allowed list.
- **In the real workspace (2026-12-16, D100):** `Cargo.lock` gained 56 packages and no package in it moved; `cargo deny check` passes. A first check of the workspace with wasmtime in it took 51 s on this machine.
- **Pothi's release binary grew by 18.3 MiB** when the app linked the crate (2026-12-16, D101): from 56,514,280 to 75,700,576 bytes. That release build took 3 min 36 s at the lowest priority on this machine; no figure from before was taken under the same conditions, so the growth in build time is not measured.
- **Arch's `rust-wasm` holds the `wasm32-wasip2` target** (checked 2026-12-16 in the package's file list on archlinux.org), beside `wasm32-unknown-unknown`, `wasm32-wasip1`, `wasm32-wasip1-threads` and `wasm32v1-none`. It depends on `wasm-component-ld`, the linker that target uses. 94 MiB to download, 553 MiB installed.
- **A plugin is built for `wasm32-unknown-unknown` and made a component with `wasm-tools component new`** (tried 2026-12-16 with a probe plugin, `wit-bindgen` 0.64.1 on its side). Built so, with Rust's standard library, it imports the contract's interfaces and nothing else, and only those it calls: the probe without a call to the write interface did not import it (22,767 bytes; 24,056 with it). Built for `wasm32-wasip2` the same plugin imports 14 WASI interfaces (clock, streams, standard input and output, environment, exit, terminal), which the host does not link, so the sandbox refuses it by name.

## What a plugin is given

The todo list (D97) was built from four things, and the proposal is that these four are the whole first interface:

| What | In Pothi today | For a plugin |
|---|---|---|
| Read notes | `Index::open_tasks`, and the index's other lookups | Calls that give what the index holds (tasks, tags, links, headings) and one that gives a note's text |
| A command | `AppCommand`, listed in the palette (D93) | The plugin names its commands; Pothi lists them in the palette and calls back when one is run |
| A panel | A section of the Context panel, drawn from rows | The plugin gives rows as data: items (text, a caption, a checkbox, an id), headings and lines of text (D102); Pothi draws them and calls back with the id of the item pressed |
| A checked write | `Vault::rewrite_once_kept` after checking the line still holds what was shown | One call: replace this text on this line of this note, if the line still reads as expected; Pothi keeps a version first |

The contract is `crates/pothi-plugins/wit/plugin.wit`, the one authority for both sides. In short:

| Side | Name | What it is |
|---|---|---|
| A plugin imports | `notes` | `open-tasks` and `note-text`; the permission "reads your notes" |
| A plugin imports | `note-edits` | `replace-on-line`; the permission "changes your notes" |
| A plugin exports | `commands`, `run` | its commands for the palette, and running one; `run` may answer with a place to go to |
| A plugin exports | `panel` | a title and rows, or none; a row is an item (an id, text, a caption, a checkbox), a heading (text, a caption) or a line of text (D102) |
| A plugin exports | `pressed`, `toggled` | a row was pressed (answered with a place to go to, if any), a row's checkbox was pressed |

Three things differ from the first sketch, each for a reason found while building:

- **The write is its own interface,** so that each permission is one interface and what a plugin asks for can be read from its imports.
- **A press is answered with a place** (a note and a line) instead of the plugin calling Pothi to go somewhere: where to go stays data, and a place is taken only when it names a note by a path the vault accepts.
- **The write is a request Pothi carries out,** not a file write of the plugin's. Pothi's own tick (D97) changes the open note in the editor, where unsaved text may be, and writes the file only for a note that is not open. A plugin's edit goes the same two ways, so the host hands the app a `LineEdit` (one line, the expected text held exactly once, no line break in either text) and the app makes the change.

## How a plugin is kept in its box

- **The sandbox is the default.** A component can do nothing but call what it imports, and the contract offers two interfaces: `notes` and `note-edits`. No files, no clock, no network, no environment: WASI is not linked, and a component that imports anything else is refused when it is loaded.
- **A permission is an interface.** What a plugin asks for is read from what its code imports, before any of it runs, so it cannot be misstated in a file beside it; and when the plugin starts, only the interfaces of the permissions granted are linked.
- **Every call a plugin makes goes through the vault's own rules.** A note is named by a vault path, checked as every path is; a write is the checked write above. A plugin never sees a disk path, and an encrypted vault's plaintext reaches it only through these calls.
- **Everything a plugin returns is untrusted.** Rows, names and ids are bounded in count and length and drawn as text; an id is an opaque string Pothi hands back, never a path or a command.
- **A plugin cannot stall Pothi.** It runs off the UI thread, each call with a budget of work (wasmtime's fuel: a billion instructions) and the plugin with a limit on its memory (64 MiB); one that goes over is stopped and marked as failing. Fuel was taken over the clock-driven limit first proposed (epoch interruption) because it needs no thread to tick and stops a call at the same point on every machine, so its tests cannot flicker. Measured 2026-12-16 in a release build: a plugin caught in a loop is stopped after 0.47 s, loading one takes 49 ms (735 ms in a debug build), starting it 69 microseconds, a call for its panel 22.
- **Nothing runs until the user turned it on,** having seen what it asks for (question 2).

## The order to build it in

1. **Built 2026-12-16 (D100).** A crate `pothi-plugins` with the interface file, the host that loads one component and links what was granted, and the limits. Tests load components kept in the repository as built files (`crates/pothi-plugins/tests/fixtures/`, built from `fixture-plugin` beside them).
2. **Built 2026-12-16 (D101).** Plugin commands in the palette and a plugin's section in the Context panel, drawn from its rows; a plugin is turned on by a section of the config file until step 4.
3. **Under way 2026-12-16 (D103).** The todo list rebuilt as a component against that interface (`plugins/todo`, shipped inside Pothi and off until turned on, the user's answer of that day), with the built-in one removed once the two behave the same. Built: the plugin, bundled. Not yet: the built-in one's removal.
4. **Built 2026-12-16 (D104).** A settings page that lists plugins, shows what each asks for, and turns each on or off.

## Turning a plugin on

The todo list ships inside Pothi: open the settings screen (`Ctrl+,`), find it under Plugins and press its switch. A plugin of your own takes these steps:

1. Build the plugin for `wasm32-unknown-unknown` and make it a component: `wasm-tools component new plugin.wasm -o tasks.wasm`.
2. Put the file in `~/.local/share/pothi/plugins/` under a name of lowercase letters, digits and hyphens: `tasks.wasm`.
3. Open the settings screen and press the plugin's switch, having read what its row says it asks for. The switch writes the plugin's section into `~/.config/pothi/config.toml`, which can also be written by hand:

   ```toml
   [plugins.tasks]
   allow = ["read-notes", "change-notes"]
   ```

4. The plugin runs for the open vault at once when switched on in the settings screen; a section written by hand takes effect at the next vault opened. A plugin that asks for more than `allow` grants is not started, and Pothi says which permission is missing.

The test plugin of the host's tests can be tried this way: `crates/pothi-plugins/tests/fixtures/changes-notes.wasm` lists the vault's open tasks and ticks them (its panel's title is a counter in brackets, since it is a test plugin).

## The questions, as the user answered them (2026-12-16, D99)

1. **Where do plugins live?** Answered by the user on 2026-12-16: per user, outside any vault.
   - **Per user, outside any vault (chosen):** `~/.local/share/pothi/plugins/`. A vault that comes from someone else can then never bring code with it. Trade-off: a vault synced to another machine does not bring its plugins along.
   - Not taken: inside the vault, as Obsidian does (`.obsidian/plugins`): plugins travel with the vault. Trade-off: opening a downloaded vault would offer to run its code, which needs a strong "do you trust this vault" step, and an encrypted vault would hold plugin code beside its notes.

2. **How does a plugin get its permissions?** Answered by the user on 2026-12-16: listed, and granted once.
   - **Each plugin lists what it uses, and the user turns it on once after seeing the list (chosen):** "reads your notes", "changes your notes". Off by default. Trade-off: one more step before a plugin works.
   - Not taken: ask again at every change to a note: safest and tiresome.
   - Not taken: no permissions in the first version, since the box already keeps a plugin to notes: simplest, and a plugin that changes notes would then need no consent at all.

3. **May I ask you to install the WebAssembly targets?** Answered by the user on 2026-12-16: yes, `rust-wasm` and `wasm-tools` both, with `sudo pacman -S rust-wasm wasm-tools` (Claude cannot run `sudo`). Without a target no plugin can be compiled on this machine, and step 3 cannot be done. Not taken: `rust-wasm` alone (a second request would follow if the direct build imports what the host does not link), and nothing for now (the host proven only against components written by hand).

4. **May a plugin change notes in the first version?** Answered by the user on 2026-12-16: yes, through the one checked call above and only with the permission of question 2, so the todo plugin can tick tasks. Not taken: a read-only first version, with ticking left to the built-in list.

5. **Is "rows as data" enough for a plugin's panel in the first version?** Answered by the user on 2026-12-16: yes, rows only. Text, a caption, a checkbox and a press cover a todo list and a calendar's list of days. Not taken: a grid of cells as a second kind of panel from the start (a month view; its shape would be a guess before any plugin exists to prove it). A month grid waits for that second kind.
