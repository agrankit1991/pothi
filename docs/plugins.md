# Pothi plugins: the host, proposed

> **Context**
> - **What this is:** the design of Pothi's plugin host: what a plugin is given, how it is kept in its box, the order to build it in, and the five questions only the user could answer, with the answers. Nothing of the host is built.
> - **Why it exists:** the user asked on 2026-12-16 to "also work on plugins", starting with a todo list. The decisions already made are in `docs/decisions.md` (D7: plugins are WebAssembly and contribute UI as data; D92: they are called plugins, they run on wasmtime with the component model, and the todo list is the first plugin-style feature; D97: the todo list, built into Pothi from the four things a plugin will be given). What was left was design that grants code access to notes, which was not Claude's to settle alone; the user settled it on 2026-12-16 (D99).
> - **Environment** (checked 2026-12-16): Arch Linux, Rust 1.100.1 from Arch's `rust` package, no rustup. Installed Rust targets: `x86_64-unknown-linux-gnu` only. Arch offers `rust-wasm` 1:1.100.1-1 ("WebAssembly targets for Rust"), not installed. No `wasm-tools`, `cargo-component` or `wasmtime` command is installed.
> - **How we got here:** Claude checked the runtime before adding it, as promised when the user chose it. The check was made in a scratch project outside the repository (`wasmtime = "=51.0.1"`, default features off, features `runtime`, `cranelift`, `component-model`, `std`), resolved with `cargo generate-lockfile` and run through Pothi's own `deny.toml`.
> - **Status:** the design is settled by the user's answers of 2026-12-16 (D99, at the end of this file); the rest is Claude's proposal within them. No dependency was added, no crate created, no interface file written into the tree. The interface sketch below was never compiled. `rust-wasm` and `wasm-tools` were not installed when this was written.
> - **Working notes:** to repeat the check, make an empty cargo project with the dependency line above, copy `deny.toml` into it and run `cargo deny check`. Building a plugin needs a WebAssembly target first (question 3).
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
- **Not measured:** how much longer a build takes and how much larger the binary gets. Cranelift is a compiler, so both will grow noticeably. To be measured when it is added.
- **Arch's `rust-wasm` holds the `wasm32-wasip2` target** (checked 2026-12-16 in the package's file list on archlinux.org), beside `wasm32-unknown-unknown`, `wasm32-wasip1`, `wasm32-wasip1-threads` and `wasm32v1-none`. It depends on `wasm-component-ld`, the linker that target uses. 94 MiB to download, 553 MiB installed.
- **Not checked:** what a plugin built for `wasm32-wasip2` with Rust's standard library imports. If it imports WASI interfaces the host does not link, the plugin is built without the standard library for `wasm32-unknown-unknown` and made a component with `wasm-tools` (in Arch's `extra`, Apache-2.0). To be tried once a target is installed.

## What a plugin is given

The todo list (D97) was built from four things, and the proposal is that these four are the whole first interface:

| What | In Pothi today | For a plugin |
|---|---|---|
| Read notes | `Index::open_tasks`, and the index's other lookups | Calls that give what the index holds (tasks, tags, links, headings) and one that gives a note's text |
| A command | `AppCommand`, listed in the palette (D93) | The plugin names its commands; Pothi lists them in the palette and calls back when one is run |
| A panel | A section of the Context panel, drawn from rows | The plugin gives rows as data (text, a caption, a checkbox, an id); Pothi draws them and calls back with the id pressed |
| A checked write | `Vault::rewrite_once_kept` after checking the line still holds what was shown | One call: replace this text on this line of this note, if the line still reads as expected; Pothi keeps a version first |

A sketch of the interface, to show its size. It was never compiled and its names are placeholders:

```wit
package pothi:plugin@0.1.0;

interface notes {
    record task { note: string, line: u32, text: string }
    open-tasks: func() -> list<task>;
    note-text: func(note: string) -> result<string, string>;
    /// Replaces `expected` on `line` of `note` with `replacement`, if the
    /// line still reads so. Pothi keeps the note's text as a version first.
    replace-on-line: func(note: string, line: u32, expected: string,
                          replacement: string) -> result<_, string>;
}

world plugin {
    import notes;
    record command { id: string, name: string }
    record row { id: string, text: string, caption: option<string>,
                 checkbox: option<bool> }
    export commands: func() -> list<command>;
    export run: func(command: string);
    export panel-title: func() -> string;
    export panel-rows: func() -> list<row>;
    export pressed: func(row: string);
    export toggled: func(row: string);
}
```

## How a plugin is kept in its box

- **The sandbox is the default.** A component can do nothing but call what its world imports. The first world imports `notes` alone: no files, no clock, no network, no environment. WASI is not linked.
- **Every call a plugin makes goes through the vault's own rules.** A note is named by a vault path, checked as every path is; a write is the checked write above. A plugin never sees a disk path, and an encrypted vault's plaintext reaches it only through these calls.
- **Everything a plugin returns is untrusted.** Rows, names and ids are bounded in count and length and drawn as text; an id is an opaque string Pothi hands back, never a path or a command.
- **A plugin cannot stall Pothi.** It runs off the UI thread with a time limit (wasmtime's epoch interruption) and a memory limit; one that runs over is stopped and marked as failing.
- **Nothing runs until the user turned it on,** having seen what it asks for (question 2).

## The order to build it in

1. A crate `pothi-plugins` with the interface file, the host that loads one component and links `notes`, and the limits. Tests load a component kept in the repository as a built file.
2. Plugin commands in the palette and a plugin's section in the Context panel, drawn from its rows.
3. The todo list rebuilt as a component against that interface, with the built-in one removed once the two behave the same.
4. A settings page that lists plugins, shows what each asks for, and turns each on or off.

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
