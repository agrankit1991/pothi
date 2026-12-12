# Pothi decision log

> **Context**
> - **What this is:** the decisions behind Pothi, a pure-Rust markdown notes app in the spirit of Obsidian, built on libcosmic for the COSMIC desktop. Each entry records the reason and the rejected alternatives; open questions are listed at the end.
> - **Why it exists:** so a later session doesn't reopen settled choices or quietly settle open ones. The user is the authority: if a new request contradicts an entry, confirm with the user, then update this file.
> - **Environment** (checked 2026-12-12): Arch Linux, kernel 7.3, Hyprland on Wayland (the user plans to move to the COSMIC desktop). Rust 1.100.1 from Arch's `rust` package, **no rustup**. NVIDIA Vulkan driver. `just`, `cargo-generate`, `cargo-llvm-cov` and `cargo-deny` are not installed (all four are in Arch's `extra` repo); `cmake` is not installed and turned out not to be needed. `llvm` 23.1.5 is installed, matching rustc's LLVM.
> - **How we got here** (2026-12-12 session):
>   - The user asked for "a rust app similar to obsidian" in a new directory.
>   - `~/code/markdown` already holds **Relay**, an earlier Tauri + Svelte design (no code) whose storage moved to an encrypted SQLite database. The user chose a separate app (D1).
>   - Claude recommended Tauri + CodeMirror 6 because live-preview editing is far cheaper with a web editor. The user chose pure Rust (D2) after hearing that.
>   - Claude first recommended upstream iced (the user runs Hyprland), then switched to libcosmic once the user said they will move to COSMIC (D3).
>   - The project was generated from `pop-os/cosmic-app-template` (commit `27c431a`, 2026-12-07) **by hand**, not with `cargo generate`: the template only substitutes five values, and hand generation avoided installing a tool. Two template defects were fixed (see Working notes).
>   - Mid-setup the user asked for plugin and extension support (D7), then to commit and push as work goes (D8).
>   - The user chose the editor spike as the first milestone (D9), then asked for project rule files that keep quality at an enterprise level and improve over time (D10, D11), for quality checks (static analysis, formatting, coverage that ratchets up), and for doc comments that explain why and describe only what the code is (recorded in `.claude/rules/rust-code.md`).
> - **Status:** a Cargo workspace with the app (`src/`) and `crates/pothi-editor` (the live-preview spike: model, markdown styling and widget, 28 unit tests). The app is still the template's demo and does not use the editor yet. The lint bar (D11) passes with zero warnings. Project rules live in `CLAUDE.md` and `.claude/rules/`. Coverage and dependency checks are not set up yet. Pushed to the private repo `agrankit1991/pothi` (`main`). Open questions below.
> - **Working notes:**
>   - Build: `cargo build`; run: `cargo run`. The full command list and the definition of done are in `CLAUDE.md`. The `justfile` recipes need `just` (not installed).
>   - libcosmic is a git dependency (not on crates.io), pinned by `Cargo.lock` at commit `b713738b`. It vendors System76's iced fork (`pop-os/iced`) as a submodule, so crates built for upstream iced 0.14 probably won't fit its types (unverified).
>   - Template defects fixed at generation: `src/app.rs` hardcoded `APP_ID = "dev.mmurphy.Test"` (the generator never replaces it), and the window title used an em dash. Deprecated `cosmic::app::context_drawer` was switched to `cosmic::widget::ContextDrawer`.
>   - The user's shell aliases make `rm`, `cp` and `mv` interactive; use `command cp` / `command mv` in scripts.
>   - Commits carry no Co-Authored-By trailer (the user's global instruction). `gh` is logged in as `agrankit1991` over SSH.
> - **Last updated:** 2026-12-12.

## Confirmed (by the user, 2026-12-12)

| ID | Decision | Rejected alternatives | Why |
|---|---|---|---|
| D1 | **Pothi is a separate app** from Relay (`~/code/markdown`). Notes are a plain folder of `.md` files, like an Obsidian vault. | Start coding Relay; build Relay's personal layer (L1) as a file-based app. | Relay's scope grew into projects, AI and enterprise, and its storage (encrypted SQLite, Relay D32) is the opposite of Obsidian's plain files. Relay's verified research (`~/code/markdown/docs/research/`) can still be borrowed. |
| D2 | **Pure Rust, including the UI.** | Tauri 2 + CodeMirror 6 (Claude's recommendation); Dioxus with an embedded web editor; egui. | User's choice. **Known cost, accepted:** no Rust GUI toolkit has an Obsidian-grade editor, so live preview (markup hidden except on the cursor line), rich selection and IME polish are a custom widget we write. This is the project's largest piece of work and main risk. |
| D3 | **libcosmic 1.0** (System76's toolkit on its iced fork). | Upstream iced 0.14 (crates.io, MIT, cross-platform). | The user is moving to COSMIC. Plain iced follows system light/dark (iced 0.14 "system theme reactions") and maybe the accent colour (via `native-theme-iced`, unverified on COSMIC), but not COSMIC's shapes, header bar, icons or theme; `cosmic-theme` is not on crates.io. libcosmic also gives a ready app shell (header bar, nav bar, context drawer, settings, portal dialogs). **Costs:** git-only dependency on a fork; COSMIC-default look on Hyprland until the switch; Windows/macOS support unverified. |
| D4 | **Name: Pothi** (पोथी, a handwritten manuscript book). Crate and binary `pothi`. | Pumice, Tessera, Commonplace, Bhojpatra, Weft, Smriti; Granth (tied to the Guru Granth Sahib). | Short, typeable, meaningful. No `pothi` crate on crates.io (checked 2026-12-12). App stores, Flathub and GitHub were **not** checked. |
| D5 | **License: MIT OR Apache-2.0**, with `LICENSE-MIT` and `LICENSE-APACHE` and an SPDX header in each source file. | MPL-2.0 (template default, Claude's recommendation); GPL-3.0-only; proprietary for now. | User's choice; the Rust ecosystem norm, most permissive. |
| D6 | **App ID `io.github.agrankit1991.Pothi`**, description "Write and link markdown notes", repository URL `https://github.com/agrankit1991/pothi`. | No repository URL until a repo exists. | Standard RDNN form for a GitHub-hosted app. |
| D7 | **Plugins and extensions run as WebAssembly** (wasmtime, possibly via extism; see O1). Pothi's own features are built on the **same extension points** as third-party plugins, like Obsidian's core plugins. | Lua scripting (mlua); built-in Rust modules only; native `.so` libraries. | Sandboxed (a plugin gets only what the host grants), one file works on every OS, plugins writable in several languages. **Constraint:** libcosmic widgets can't cross the WebAssembly boundary, so plugins contribute UI as data (commands, sidebar lists, settings forms, rendered blocks) that Pothi turns into widgets. **Cost:** the largest upfront work of the four, plus a bigger binary and longer builds. |
| D8 | **The GitHub repo is private for now** (created 2026-12-12). Work is committed and pushed to `main` as it goes. | Public from the first commit. | A public repo would expose the commit email and this log's notes on the user's setup and Relay; private can go public later (`gh repo edit --visibility public`), not the reverse. While private, the About page link and metainfo URL resolve only for the owner. |
| D9 | **First milestone: the editor spike.** Prototype live preview (rendered markdown, source on the caret's line) on cosmic-text inside libcosmic before building anything on it. Plan and pass/fail criteria: `docs/editor-spike.md`. | Walking skeleton first (vault, file tree, plain editor); plugin host first. | Live preview is the project's largest risk (D2). Testing it first means a failure changes the stack before other work depends on it. **Cost:** no usable notes app until the spike ends; spike code may be rewritten. |
| D10 | **The code standards are copied into the repo** (`CLAUDE.md`, `.claude/rules/`), not only kept in the user's global `~/.claude/CLAUDE.md`. Each copied rule names its origin. | Reference the global file only. | The repo stands on its own: Claude Code on the web, another machine or a collaborator gets the same bar. **Cost, accepted:** duplicated knowledge; a change to either copy is mirrored by hand. |

## Settled by Claude within the user's brief (2026-12-12; the user may revise)

| ID | Decision | Rejected alternatives | Why |
|---|---|---|---|
| D11 | **Lint bar in `[workspace.lints]`:** clippy `pedantic` plus `unwrap_used`, `dbg_macro`, `todo`, `unimplemented`, `allow_attributes`, `allow_attributes_without_reason`; rustc `missing_docs`, `unreachable_pub`, `unsafe_code = "forbid"`. Exceptions are `#[expect(lint, reason = "...")]` at the narrowest scope. Rustdoc runs with `-D warnings`. The bar only rises: loosening it needs a new entry here. | Clippy defaults only (too weak for the brief); the whole `nursery` or `restriction` groups (noisy, unstable, and some restriction lints contradict each other). | Implements the user's request for static analysis at an enterprise level. `pedantic` catches real defects and missing `# Errors`/`# Panics` docs; `expect` over `allow` makes stale exemptions fail the build; `unreachable_pub` keeps public surfaces small. Cargo's own `unused_dependencies` lint (on by default in Cargo 1.100) covers unused crates, so `cargo-machete` is not needed. |

## Open questions (need the user)

| ID | Question | Trade-off |
|---|---|---|
| O1 | **WebAssembly runtime:** wasmtime with the component model (WIT interfaces), or extism? | Component model: typed, standard, versioned API contract (one WIT file is the authority); more machinery, and non-Rust plugin languages need heavier tooling. extism: simpler, bytes or JSON in and out, ready kits for many languages; untyped boundary and an extism-specific ABI. Versions on crates.io 2026-12-12: wasmtime 52.0.0-rc.1, extism 1.42.0. |
| O2 | **Name of the concept:** "plugin" or "extension"? | It becomes crate names, the UI label and the folder plugins live in. Obsidian says "plugins"; Zed and VS Code say "extensions". |
| O3 | **After the editor spike (D9):** which features come next (open a vault, file tree, links, search)? | Decides the first extension points and the crate split. |
| O4 | **Editor approach** for live preview: a custom widget on `cosmic-text` (0.19 on crates.io), or start from libcosmic's `text_editor` and extend it? | The spike (D9) is testing the custom widget; its findings go in `docs/editor-spike.md`. |
| O5 | **Platforms beyond Linux** (Windows, macOS)? | libcosmic support there is unverified; matters only if wanted. |
