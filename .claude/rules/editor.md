---
paths:
  - "crates/pothi-editor/**"
---

# pothi-editor invariants

> **Context**
> - **What this is:** the rules that keep the live-preview editor correct. Loads when a file in `crates/pothi-editor/` is read or edited.
> - **Why:** these are the decisions the spike rests on (`docs/editor-spike.md`); breaking one silently breaks caret placement, hit-testing or performance.
> - **Last updated:** 2026-12-13.

## Layers

- `Document` owns the text (as lines without line breaks, always at least one), the caret (`head`), the selection (`anchor` to `head`) and the undo history. It has no UI types. Every text change restyles once and bumps `revision`; caret-only changes leave `revision` alone.
- **Undo depends on one path for changes.** Every text change goes through `delete` or `replace_selection`, which record an `Edit` (position, removed text, inserted text, selection before and after) in `History`; undo and redo replay those through `swap`. A new way of changing text must record its `Edit` the same way, or undo would replay positions that no longer exist and corrupt the note. The seeded round-trip test (`any_sequence_of_edits_undoes_to_the_start_and_redoes_to_the_end`) guards this.
- **`text_id` names the text, `revision` counts changes.** `History` gives each step an id never reused, and a fresh one whenever a step takes in another edit, so equal `TextId`s from one document mean equal text; the app's unsaved mark relies on this. `revision` is for caches only. The seeded test also checks that one id never names two texts.
- `markdown` turns the whole text into one `TextStyle` per byte per line, plus where each line sits in a code block (`Styling`). Syntax bytes carry `markup = true`. It parses the whole document because markdown is not line-local.
- **Code blocks** (D50). A fenced block's backticks or tildes are syntax (hidden away from the caret); its info string carries `fence_info` and stays shown, dimmed. Its code lines go through the `CodeHighlights` the `Document` keeps, which re-reads only lines whose text or starting state changed; each highlighted byte carries a `TokenKind` in `token`. Inside quotes and lists only the code is highlighted, never the `> ` or the indentation. The widget shades every line of a block (indented blocks too) as one rounded box and colours kinds from the COSMIC palette (`CodeColours`).
- `DisplayLine` is one line as shown, `Rendered` (syntax removed) or `Source` (syntax dimmed), with byte maps both ways. Hidden bytes map to the next shown byte.
- `LivePreview` publishes `Action`s and changes no model state itself; the app applies them with `Document::perform`. With `on_follow` it also publishes followed links (D33): a single click on a link in a rendered line, or a Ctrl+click on any line. The pointer is tested against the link run's rectangles (`span_bounds`, one paragraph span per display run), and the published position is the start of the link's shown text, so it always lies inside the link. The pointer turns to a hand exactly where a click would follow: the click handler and `mouse_interaction` share `followable_link`.
- **Shortcuts come from the keymap** (D43). The app hands the widget `Shortcuts` built from its `Keymap`. A press with Ctrl, Alt or Super held, or a function key, is a chord: one bound to an `EditorCommand` runs it and is captured; one bound to any other command is left alone, so it reaches the app (Alt+Left goes back, D42); an unbound one types its text only when `types_with` allows (Alt, Ctrl+Alt). Plain keys go through the stock key map. Without `.shortcuts(..)` the editor runs no chords at all. A new editing command adds an `EditorCommand` variant with its id, a binding in `crates/pothi-keymap/presets/pothi.toml`, and a widget test.
- **Suggestions are data from the app** (D38). `LivePreview::suggestions(items, on_event)` shows a list under the caret in an overlay (`suggestions.rs`): Down and Up move its selection (kept in the widget's state and started over when the items change), Enter, Tab or a click report `SuggestionEvent::Picked`, Escape reports `Dismissed`. Every other key, and any key held with Ctrl or Alt, edits the note as usual, so typing narrows the list through the app. The editor knows nothing of notes or links; the app decides what to suggest and what a pick inserts.
- **Links dragged from the app's tree** (D45). `LivePreview::on_link_drop(f)` is set only while the app drags a note from its own tree. A move over the editor marks where the link would land (a bar in the link colour), the pointer shows Copy, and a release over the editor publishes the position under the pointer and focuses the editor. A release elsewhere publishes nothing: the app ends the drag on any left release. The editor knows nothing of notes; the app writes the link.

## Rules

- **One paragraph per source line.** The toolkit's hit-test omits the line number; one line per paragraph makes that harmless. Paragraph separators inside a line (`\r`, U+0085, U+2029 and the like) would split it, so `DisplayLine` shows them as stand-ins of the same UTF-8 length (`shown_as`).
- **A line shows its source when the caret or the selection touches it**; every other line renders.
- **Scrolling follows the caret's row**, not its line, so a line taller than the view keeps the caret in view.
- **A covered editor leaves the keyboard alone.** While a dialog shows, the app builds the editor `.covered(true)`: it takes no keys and asks for no input method, and keeps its focus for when the dialog closes. libcosmic's modal dialog layer blocks only the mouse, and focus operations never reach content under it, so without this the note would take every key the dialog's widgets pass on (Up, Down, shortcuts) and compete for the input method.
- **A new `Document` resets the widget.** Each has an id (`DocumentId`); when the widget is handed another, it drops scroll, click and input-method state.
- **Lay out only what is in view.** Scrolling is anchored to a line (`ScrollTop`), so lines above the view are never measured. Laid-out lines far from the view are dropped.
- **Layout-dependent motions** (up, down, page) are resolved in the widget against laid-out lines and sent as `Action::MoveTo`; text-only motions go to `Document` as `Action::Move`.
- **Positions are byte offsets on character boundaries**; motions move by grapheme cluster (Unicode's Indic conjunct rule makes `स्ते` one cluster).
- Any change to `Document`, `markdown` or `DisplayLine` comes with unit tests. Any change to the widget's input handling comes with a headless test in `tests/live_preview.rs`; only what the simulator cannot reach (a real clipboard, a real input method, the GPU renderer) is listed for manual checks in `docs/editor-spike.md`.
- **Styling stays linear.** Inline styles (strong, emphasis, strikethrough, links) are recorded while parsing and applied in one sweep (`apply_spans`), never once per nesting level.
- **Hostile notes.** `display.rs` tests hold styling and display to their contracts on pathological notes (deep nesting, 20,000-character markup runs) and on 300 seeded random notes built from markdown tokens. A new syntax feature adds its tokens to `TOKENS` in `random_notes_keep_every_display_invariant`; `cargo bench -p pothi-editor --bench styling` prints how long the hostile notes take.
- Visual changes are reviewed with `cargo run -p pothi-editor --example snapshots`, which renders to `target/snapshots/`.
