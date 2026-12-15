---
paths:
  - "**/*.rs"
---

# Rust code standards

> **Context**
> - **What this is:** how Pothi's Rust code is written, documented, named and tested. Loads when a `.rs` file is read or edited.
> - **Origin:** the doc-comment, inline-comment and naming rules are copied from the user's global working agreement (`~/.claude/CLAUDE.md`) so the repo stands on its own (D10). When either copy changes, update the other. The "lead with why" and "only what it is now" doc rules came from the user on 2026-12-12 and joined the global agreement on 2026-12-13.
> - **Last updated:** 2026-12-16 (tests open no browser, D81, D82; tests that replace across a vault, D86).

## Doc comments (rustdoc, Rust's Javadoc)

- **Every public item has one:** crate root (`//!`), module, type, trait, function, method, constant, public field. Private items get one when their purpose, contract or invariants are not obvious from the signature. `missing_docs` enforces the public part.
- **Lead with why:** the purpose the item serves and when a caller reaches for it. The code already shows what it does and how; prose that narrates the body adds nothing.
- **Then the contract** a caller cannot see in the signature: what parameters mean, what the return value means, `# Errors`, `# Panics`, side effects, preconditions, invariants, thread-safety.
- **Describe only what it is, as it is now.** No history (`now`, `no longer`, `used to`, `previously`, `changed to`, `instead of`) and no contrasts with what it is not (`unlike`, `not a`, `rather than`). When code changes, rewrite its comments to describe the new code; git keeps the past. A caller obligation is phrased as what the caller does ("apply it with `Document::perform`"), not as a list of what the item lacks.
- **Don't restate the signature.** `/// Returns the line count.` on `fn line_count() -> usize` is noise.

```rust
// Weak: restates the signature and says what it is not.
/// Returns the text of the line. Does not include the line break.
pub fn line(&self, index: usize) -> &str

// Strong: why a caller wants it, plus the contract.
/// One line's text, for per-line work such as layout and hit-testing.
///
/// # Panics
///
/// If `index >= line_count()`.
pub fn line(&self, index: usize) -> &str
```

## Inline comments

- Explain **why**: a non-obvious choice, an outside constraint, a bug or edge case being guarded, a deliberate trade-off, a spec or issue link.
- Keep them sparse. A comment that narrates the next line goes; improve the name instead.
- A comment that drifted out of sync with the code is a bug: fix it in the same change.

## Naming

- Find the correct noun for what a thing **is**. If no honest noun fits, the structure is wrong: split, merge or move until one does.
- No catch-alls: `utils`, `helpers`, `manager`, `handler`, `data`, `common`, `misc`. No names that describe only part of what a thing does.
- The same scrutiny applies to files, modules, crates and directories.
- Booleans read as predicates (`is_focused`, `hides_syntax`); functions read as actions or questions.

## Logging

- Record through `tracing` (`tracing::warn!`, `tracing::debug!`), never `println!` or `eprintln!` outside `main.rs`, so every record reaches the diagnostic log (D41) and its filter. Give each record a target under `pothi::` naming its module (`target: "pothi::session"`).
- Never log note contents or anything typed; paths and counts are fine.

## Errors and panics

- Fallible library functions return `Result` with a typed error enum per crate; add `thiserror` when the first one appears.
- No `unwrap()` outside tests (the `unwrap_used` lint). Prefer restructuring so an invariant lives in the types over `expect`; when `expect` remains, its message states the invariant that makes it safe.
- A user action never panics the app. Code that touches notes on disk never panics at all.

## Lints

- Fix the code; don't silence the lint. When a lint is genuinely wrong for one site, use `#[expect(lint, reason = "...")]` on the narrowest item. `#[expect]` fails once the reason is gone, so stale exemptions surface; the `allow_attributes` lints reject `#[allow]` and reason-less exemptions.
- `[workspace.lints]` in the root `Cargo.toml` is the bar for every crate. Loosening it needs a recorded decision in `docs/decisions.md`.

## Tests

- **Unit tests live in a sibling file** (D25): `vault.rs` ends with `#[cfg(test)] mod tests;`, and the tests, helpers included, are in `vault/tests.rs`. As a child module they reach `vault.rs`'s private items. The coverage gate leaves every `tests.rs` out of the measure and fails on a test module written inline, whose lines would count as code. Tests that need only a crate's public API go in its `tests/` folder (integration tests, each its own crate). Test names read as sentences about behaviour: `enter_splits_and_backspace_joins`.
- Every logic change comes with tests; every bug fix starts with a failing test that reproduces it.
- **Tests never reach the desktop's real trash.** Only `pothi-vault`'s two trash tests (a vault's entry, and a checked folder, D74) move real entries, each in a child process with `XDG_DATA_HOME` in a temporary folder. Elsewhere a trash is only asked for on an entry already gone from disk (the vault refuses before the trash), or finished with a made-up outcome: a background task starts its work as soon as it is created (`.claude/rules/libcosmic.md`).
- **Tests never open the real file manager.** Open containing folder (D39) reaches the desktop portal only for a plain note or folder that exists, so tests ask it only for an entry already gone from disk or replaced by a link, which fail before the portal. `cosmic::task::future` runs nothing until polled, so a test may build such a task and drop it unrun.
- **A test that agrees to a replacement across the vault rewrites its vault's notes** (D86): `VaultReplaceEvent::Answer(true)` builds a `task::blocking`, which starts when created, driven or not. Only temporary vaults are ever open in tests, so this is safe; a test that leaves the task undriven sees the stage stay at replacing.
- **Tests never open the real browser or mail program.** Following a web link only asks the question (D82), so a test may `send` the follow; agreeing (`Message::OpenLink(true)`, or Enter while the question shows) builds a `cosmic::task::future` that asks the desktop portal (D81): a test builds it with `drop(pothi.update(..))` and never drives it with `send`. What the desktop answers is sent as `Message::DesktopAnswered`.
- **Tests draw with tiny-skia, never the GPU** (D89, `.cargo/config.toml`). A test binary run by hand, outside cargo, does not read that file: give it `ICED_TEST_BACKEND=tiny-skia` itself.
- Models are tested without UI. UI is tested headless with `iced_test` (simulated input in, published messages out); see `.claude/rules/libcosmic.md`. Only what the simulator cannot reach is listed for manual checks in the relevant `docs/` file.
- Coverage (D14): core code stays near 98% line coverage; a change's new lines reach at least 80%. `just coverage` enforces both and names the uncovered core lines.
- **Coverage reads the same in every environment.** CI has no `GIT_EDITOR`, no display and another user, so a line that runs only when some variable is set or for some user makes a floor raised locally fail in CI. Write such code so every environment runs the same lines, and test the varying part as a pure function. (Found 2026-12-13: a loop over `GIT_` variables ran here and not on the runner.)
- Timing probes are bench targets (`benches/*.rs`, `harness = false`) that print results and never assert on time; `cargo bench -p <crate>` runs them optimised.

## Files

- First line of every source file: `// SPDX-License-Identifier: MIT OR Apache-2.0`.
- One concept per module, opened by a `//!` doc saying why the module exists.
- Plain hyphens only (`-`), never em or en dashes, in code, strings, comments and docs.
