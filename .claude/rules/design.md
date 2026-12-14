---
paths:
  - "**/*.rs"
---

# Design principles

> **Context**
> - **What this is:** how Pothi's code is structured: modularity, SOLID, DRY, KISS and design patterns, each tied to examples in this codebase. Loads when a `.rs` file is read or edited.
> - **Origin:** the principles are copied from the user's global working agreement (`~/.claude/CLAUDE.md`) so the repo stands on its own (D10); the Pothi examples are project-specific. When either copy changes, update the other.
> - **Last updated:** 2026-12-14.

## Modularity

- **Crates by responsibility**, named by the noun they own (`pothi-editor`). Dependencies point one way: app, then feature crates, then models. No cycles.
- **Models carry no UI types.** `Document` knows text, caret and selection; it compiles and tests without a window. Widgets turn models into pixels and input into actions; the app wires them together.
- **Smallest public surface.** Items are private or `pub(crate)` until another crate needs them. Every `pub` item is API that needs docs and stability.
- **Pothi's own features use the same extension points as plugins** (D7). A feature that needs a private shortcut is a sign the extension point is missing something; fix the extension point.

## SOLID, applied

- **Single responsibility.** One reason to change per unit; if describing it needs "and", split it. In the editor: `markdown` changes when syntax rules change, `DisplayLine` when the shown form changes, `Document` when editing behaviour changes, `LivePreview` when input or drawing changes.
- **Open/closed.** Add behaviour by adding code. A `match` that grows with every new feature is a smell: replace it with a registry or a trait (Strategy) so a feature plugs in without editing a central switch.
- **Liskov substitution.** Every implementation honours its trait's whole contract: no "unsupported" panics, no silently ignored methods. Types follow the same idea: `Motion` holds only motions `Document` can resolve, and layout-dependent motions reach it as `Action::MoveTo`.
- **Interface segregation.** Narrow, role-specific traits. Plugins get one host interface per capability (read notes, add commands, contribute a panel), never one interface that exposes everything.
- **Dependency inversion.** Code that touches the outside world (files, clock, notifications, the plugin runtime) does it through a trait passed in by the caller, so logic is testable with fakes. Pure logic takes plain values and needs no injection.

## DRY and KISS

- **DRY** means one authoritative place per piece of *knowledge*: the libcosmic revision lives in `[workspace.dependencies]`; markdown syntax rules live in `markdown.rs`. Two lines that look alike but change for different reasons are not duplication; merging them couples unrelated things.
- **KISS** means the simplest design that meets the real requirement. No generality for needs nobody has stated.
- **Neither outranks the other.** When removing duplication would add indirection, or keeping things simple would duplicate knowledge, stop and ask the user, stating concretely what gets duplicated and what indirection gets added. Record the answer in `docs/decisions.md`. (Example: D10, where the user chose to duplicate code standards into the repo for self-containment.)

## Design patterns

- Use a pattern when it isolates variation, inverts a dependency, or replaces a growing conditional. Name it in the doc comment so the intent is legible.
- A pattern that adds indirection without removing a real problem makes code worse; a plain function or direct call is often the right answer.
- **In use:**
  - **Functional core, imperative shell:** logic lives in core modules that take values and return values, unit-tested to about 98% (D14). Shell files (UI widgets, the app, process and file I/O) only wire the outside world to the core and are listed in `shell-paths` in `Cargo.toml`. A decision inside a shell file is logic in the wrong place: move it into the core. Examples: `xtask/src/main.rs` runs processes and `gate.rs` decides; `src/app.rs` carries out the `Effect`s that `src/session.rs` returns, and shows the dialogs whose state and checks live in `file_form.rs`. Results of background work come back carrying a ticket the core issued, and the core ignores any ticket it is no longer waiting for, so a late result never lands on newer state (D20). Work that every change asks for again (listing the vault, reading its index) goes through a `SingleFlight`, so it runs one at a time and a burst of requests costs one more run, never one each (D67).
  - **Command:** `Action` values describe edits; the widget publishes them and `Document::perform` applies them. Input handling and editing stay separately testable, and the actions are the natural unit for undo.
  - **Unidirectional data flow** (iced's Elm architecture): the app owns state, views borrow it, widgets publish messages, `update` applies them. Widgets never mutate models directly.
- **Planned, when the need arrives:**
  - **Adapter:** the WebAssembly host adapts plugins to Pothi's extension traits.
  - **Repository:** vault storage behind a trait, once a second implementation (an in-memory vault for indexing tests, say) needs it. Until then tests use real temporary folders (D18).
  - **Strategy / registry:** extension points that features and plugins register into.
