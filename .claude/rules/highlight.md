---
paths:
  - "crates/pothi-highlight/**"
---

# pothi-highlight invariants

> **Context**
> - **What this is:** the rules that keep Pothi's code highlighting (D50) fast, safe on hostile notes and theme-neutral. Loads when a file in `crates/pothi-highlight/` is read or edited.
> - **Environment:** syntect 5.3 (features `parsing` and `regex-fancy` only) with two-face 0.5.3 (`syntect-fancy`), so the stack is pure Rust. `cargo bench -p pothi-editor --bench styling` prints what code blocks cost.
> - **Last updated:** 2026-12-13.

## Rules

- **Kinds carry no colours.** `TokenKind` says what a piece of code is; the editor picks colours from the desktop theme. A new kind adds a variant, its scope selectors in `SELECTORS`, its place in `KINDS`, and a colour in the editor's `CodeColours`.
- **syntect decides which selector wins.** The kind table is a syntect `Theme` whose foreground red channel holds the kind's number, so syntect's own matching (the most specific selector wins) applies. Scopes come from the bundled definitions: print them for a sample before choosing selectors, rather than guessing (`let` and `u32` are both `storage.type` in Rust).
- **Lines are read with their line break.** The bundled definitions are the "newlines" set, so each line is read as `text + "\n"` and pieces are clipped back to the line.
- **Re-read only what changed.** A line is reused when the line at the same distance from its block's start or end has the same text and starts in the same parser state; otherwise it is read again. A block keeps its lines only while its language is unchanged.
- **Hostile notes stay bounded.** `NOTE_BUDGET` (64 KiB per note, counted in order) and `LONGEST_LINE` (4 KiB; a longer line ends its block's highlighting) cap the reading; fancy-regex's backtracking limit turns a runaway pattern into no match. Reading never panics: a failure ends highlighting for the rest of its block. Raising a limit needs a timing from the bench and a decision-log entry.
- **Supply chain.** syntect reads its packed definitions with bincode, which RustSec flags as unmaintained; the exception in `deny.toml` (D50) holds only while bincode reads bundled data. Loading definitions from plugins (`.sublime-syntax` files) needs syntect's YAML loader and its own review.
