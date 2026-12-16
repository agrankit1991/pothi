---
paths:
  - "crates/pothi-plugins/**"
  - "plugins/**"
---

# pothi-plugins: the plugin sandbox

> **Context**
> - **What this is:** the rules for `crates/pothi-plugins`, which runs code from others as WebAssembly components and keeps each one to what the user granted it. Loads when a file in that crate is read or edited.
> - **Why:** a plugin is untrusted code beside the user's notes. The user settled where plugins live, how they are permitted and what the first contract holds (D99); this crate is where those answers are enforced (D100), so its invariants are security rules.
> - **Environment:** wasmtime 51.0.1, default features off (`runtime`, `cranelift`, `component-model`, `std`). Plugins and the test fixtures need Rust's `wasm32-unknown-unknown` target and `wasm-tools` to build (Arch: `rust-wasm`, `wasm-tools`); building and testing Pothi needs neither.
> - **Status:** the crate is built and tested (D100), and the app runs plugins through it (D101: `src/running_plugins.rs`, `src/plugin_notes.rs`). The todo list is a plugin inside Pothi (D103: `plugins/todo`, `src/bundled_plugins.rs`). The settings screen lists plugins and turns them on and off (D104: `src/plugin_list.rs`), and the built-in todo list is removed (D105). All four steps of `docs/plugins.md` are built; none is tried in a real window.
> - **Last updated:** 2026-12-16.

## The contract

- **`wit/plugin.wit` is the one authority** for what a plugin and Pothi say to each other. `src/bindings.rs` generates Pothi's side from it; a plugin generates its side from the same file. Its doc comments are the plugin author's documentation: keep them true.
- **The generated types never leave the crate.** What the app sees are the plain types of `panel.rs`, `notes.rs` and `line_edit.rs`, made from the generated ones in `bounds.rs` and `host_state.rs`.
- **A change to the contract** changes its version in the package line, the interface names in `permission.rs` and `Plugin::TYPES`, and the fixtures (`just plugin-fixtures`), all in one commit, with a decision-log entry. A plugin built against another version is refused at load, by design.

## What keeps a plugin in its box

- **No WASI, ever linked.** A component reaches only the interfaces of the contract. `Sandbox::load` refuses one that imports anything else and names what it asked for.
- **A permission is an interface.** `Permission` maps one to one onto the interfaces a plugin imports. What a plugin asks for is read from its component's imports, never from a file beside it, and never by running it: `Sandbox::load` compiles and reads, and none of the plugin's code runs before `Plugin::start`.
- **Only what was granted is linked** (`Plugin::linker`). `Plugin::start` refuses a plugin that asks for more before anything runs. Both checks stay, each holding if the other were wrong.
- **A new capability is a new interface with its own permission,** never a function added to an interface the user already granted.
- **Every call has a budget.** `RunningPlugin::call` gives each call the sandbox's fuel anew; the store bounds the plugin's memory. Fuel is counted, not timed: no thread ticks, and a call is cut off at the same point on every machine. A plugin that failed stays failed (wasmtime refuses to enter it again); the one who holds it drops it.
- **Everything a plugin answers passes `bounds.rs`** before it is returned: counts, lengths, shown text made one line, an id handed back untouched or its item left out, a place only as a note's path the vault accepts (`bounds::note_named`, the one place a plugin's note name becomes a `VaultPath`).
- **A write is a request.** `note-edits` reaches `Notes::replace_on_line` with a `LineEdit`, which can only ever be one note's one line. The crate changes no note and reads and writes no file; the app, behind `Notes`, makes the change as it makes its own (in the editor for the open note, through the vault's checked write otherwise).
- **Messages that reach a plugin name nothing it did not name:** no disk path, no other note.

## The test plugins

- `fixture-plugin/` is a crate of its own workspace, built for WebAssembly, never with Pothi; `cargo fmt --all` and clippy do not reach it, so format it by hand (`rustfmt --edition 2024`).
- `just plugin-fixtures` builds it three ways into `tests/fixtures/`: with its `edits` feature (asks to read and change), without (asks to read), and for `wasm32-wasip2` (imports WASI, to be refused). The built files are committed: **after a change to `fixture-plugin` or to the contract, run the recipe and commit what it writes in the same commit.**
- The fixtures hold compiled code of Rust's standard library and `wit-bindgen` 0.64.1 (Apache-2.0 WITH LLVM-exception, Apache-2.0 or MIT). They are test files, not part of Pothi's binary.

## Plugins inside Pothi (`plugins/`, D103)

- A plugin that ships inside Pothi is a crate `plugins/<name>` of its own workspace, written against the contract and nothing else: it gets no more than a plugin from anyone would. Its built component, `plugins/built/<name>.wasm`, is committed and compiled into Pothi through `src/bundled_plugins.rs`.
- **After a change to such a plugin or to the contract, run `just bundled-plugins` and commit what it writes in the same commit.** The recipe lints the plugin first, warnings as errors, at the bar its `Cargo.toml` sets: `just lint` and `cargo fmt --all` do not reach it, so format it by hand (`rustfmt --edition 2024`).
- Its generated bindings sit in a module of their own, so a lint exception for generated code names that module and nothing else.
- It is off until the user turns it on, like every plugin (the user, 2026-12-16), and a name it takes is never read from the plugins folder.
- A new dependency of such a plugin is reviewed like any other: its code ships in Pothi's binary. Check it with `cargo deny --manifest-path plugins/<name>/Cargo.toml check` from the repository's root.
- `tests/sandbox.rs` compiles each fixture once for all its tests (`LazyLock`): loading takes about 0.7 s in a debug build, since Cranelift itself is then unoptimised.

## Facts that cost time

- **A plugin is built for `wasm32-unknown-unknown`, then `wasm-tools component new`.** Built for `wasm32-wasip2`, Rust's standard library makes it import 14 WASI interfaces (tried 2026-12-16). Built the first way it imports only the contract's interfaces, and only those it calls, which is what lets permissions be read from imports.
- **The generated `call_*` functions are passed as closures** (`|exports, store| exports.call_panel(store)`), not as paths: as a path the store's lifetime is fixed too early and the code does not compile.
- **wasmtime's generated code passes Pothi's lint bar unchanged,** `unsafe_code = "forbid"` included; `bindings.rs` needs no `#[expect]`.
- Measured 2026-12-16, release build: load 49 ms, start 69 microseconds, a panel call 22 microseconds, a loop stopped by the default fuel after 0.47 s.
