# Pothi

> **Context**
> - **What this is:** the standing instructions for every Claude Code session on Pothi, a pure-Rust markdown notes app in the spirit of Obsidian, built on libcosmic for the COSMIC desktop.
> - **Why it exists:** so each session, on any machine, works to the same enterprise-grade bar and knows the project's shape without re-deriving it.
> - **How the rules are organised:** this file holds what every session needs. Detailed standards live in `.claude/rules/` and load only when matching files are touched: `rust-code.md`, `design.md`, `libcosmic.md` (for `.rs`), `editor.md` (for `crates/pothi-editor/`), `markdown-docs.md` (for `.md`). Decisions and their reasons live in `docs/decisions.md`.
> - **Status:** the live-preview editor spike is in progress (`docs/editor-spike.md`); the quality gates are being set up.
> - **Last updated:** 2026-12-12.

## Project map

| Path | Holds |
|---|---|
| `src/` | The app: a libcosmic `Application` (window, header menu, About page) hosting the editor |
| `crates/pothi-editor/` | The live-preview editor: `Document` model, markdown styling, `LivePreview` widget |
| `docs/decisions.md` | Every settled decision (D-numbers) with rejected alternatives, and open questions (O-numbers). Read it before proposing a change of direction |
| `docs/editor-spike.md` | The editor spike's question, pass/fail criteria and findings |
| `.claude/rules/` | Path-scoped standards (see Context above) |
| `resources/`, `i18n/` | Desktop entry, AppStream metainfo, icon; Fluent translations |

New crates go under `crates/`, one responsibility each, named by the noun they own.

## Commands

| Purpose | Command |
|---|---|
| Build / run | `cargo build`, `cargo run`, `cargo run -- path/to/note.md` |
| Test | `cargo test --workspace` |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings` |
| Format | `cargo fmt --all` (check only: `cargo fmt --all -- --check`) |
| Docs | `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` (broken doc links fail) |
| Timing probes | `cargo test --workspace --release -- --ignored --nocapture` |

Always pass `--workspace`: libcosmic then compiles once with one feature set. There is no rustup on the main machine (Arch's `rust` package), so `rust-toolchain.toml` would be ignored there.

## Non-negotiables

1. **Zero warnings.** The bar is `[workspace.lints]` in the root `Cargo.toml` (clippy pedantic, `missing_docs`, `unreachable_pub`, `unsafe_code = "forbid"`; D11). Fix code rather than silencing; a genuine exception is `#[expect(lint, reason = "...")]` at the narrowest scope.
2. **Every public item has a rustdoc comment** that leads with why it exists and states its contract, describing only what it is now (`.claude/rules/rust-code.md`).
3. **Tests come with every logic change**; a bug fix starts with a failing test.
4. **Notes are sacred.** No code path may lose or corrupt a user's note. Until a vault store with atomic writes exists, nothing writes notes at all.
5. **Plain hyphens only** (`-`), never em or en dashes, anywhere: code, comments, docs, commit messages, UI text.
6. **SPDX header** `// SPDX-License-Identifier: MIT OR Apache-2.0` on every source file. New dependencies must be compatible with MIT OR Apache-2.0, preferably from crates.io, and each one needs a reason.

## Architecture in one breath

Models (no UI types) sit under widgets, which sit under the app; dependencies point downward only. The app owns state, widgets publish messages, and `update` applies them. Pothi's own features use the same extension points as third-party plugins, which run as WebAssembly and contribute UI as data (D7). See `.claude/rules/design.md` for SOLID, DRY, KISS and patterns as applied here.

## Workflow

- **Decisions:** read `docs/decisions.md` before changing direction. Settled decisions are not reopened silently. New ones get the next D-number, with rejected alternatives and reasons, in the same commit. Open questions belong to the user.
- **When unsure, verify or ask.** Check what can be checked (source, docs, a test run). Ask the user what only they can answer: one question at a time, recommended option first, real trade-offs for each.
- **DRY vs KISS conflicts** go to the user with the concrete trade-off; they are never settled silently.
- **Commits:** commit and push to `main` as work goes (D8). Small, logical commits; imperative subject of at most 72 characters; a body that explains why. No `Co-Authored-By` trailer.

## Definition of done

A change is done when all of these hold, and not before:

- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes
- [ ] `cargo test --workspace` passes, with new tests for new logic
- [ ] `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` passes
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
| A quality measure improves | Raise its floor so it cannot slip back |

Keep this file under 200 lines: move detail into `.claude/rules/` or `docs/`. Rules copied from the user's global working agreement say so in their Context block; when either copy changes, update the other. At the end of each milestone, prune rules that no longer apply and refresh the Last updated dates.
