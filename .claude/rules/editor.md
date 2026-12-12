---
paths:
  - "crates/pothi-editor/**"
---

# pothi-editor invariants

> **Context**
> - **What this is:** the rules that keep the live-preview editor correct. Loads when a file in `crates/pothi-editor/` is read or edited.
> - **Why:** these are the decisions the spike rests on (`docs/editor-spike.md`); breaking one silently breaks caret placement, hit-testing or performance.
> - **Last updated:** 2026-12-12.

## Layers

- `Document` owns the text (as lines without line breaks, always at least one), the caret (`head`) and the selection (`anchor` to `head`). It has no UI types. Every text change restyles once and bumps `revision`; caret-only changes leave `revision` alone.
- `markdown` turns the whole text into one `TextStyle` per byte per line. Syntax bytes carry `markup = true`. It parses the whole document because markdown is not line-local.
- `DisplayLine` is one line as shown, `Rendered` (syntax removed) or `Source` (syntax dimmed), with byte maps both ways. Hidden bytes map to the next shown byte.
- `LivePreview` publishes `Action`s and changes no model state itself; the app applies them with `Document::perform`.

## Rules

- **One paragraph per source line.** The toolkit's hit-test omits the line number; one line per paragraph makes that harmless.
- **A line shows its source when the caret or the selection touches it**; every other line renders.
- **Lay out only what is in view.** Scrolling is anchored to a line (`ScrollTop`), so lines above the view are never measured. Laid-out lines far from the view are dropped.
- **Layout-dependent motions** (up, down, page) are resolved in the widget against laid-out lines and sent as `Action::MoveTo`; text-only motions go to `Document` as `Action::Move`.
- **Positions are byte offsets on character boundaries**; motions move by grapheme cluster (Unicode's Indic conjunct rule makes `स्ते` one cluster).
- Any change to `Document`, `markdown` or `DisplayLine` comes with unit tests. Any change to the widget's input handling comes with a headless test in `tests/live_preview.rs`; only what the simulator cannot reach (a real clipboard, a real input method, the GPU renderer) is listed for manual checks in `docs/editor-spike.md`.
- Visual changes are reviewed with `cargo run -p pothi-editor --example snapshots`, which renders to `target/snapshots/`.
