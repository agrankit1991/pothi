# Editor spike: live preview on libcosmic

> **Context**
> - **What this is:** the plan and (once run) the findings of a time-boxed spike. It tests whether Pothi can have an Obsidian-style live-preview markdown editor built in pure Rust on libcosmic.
> - **Why it exists:** D2 in `decisions.md` accepted that no Rust GUI toolkit ships such an editor, so we write one. If that turns out infeasible inside libcosmic, D2/D3 reopen and anything built on top is wasted, so this runs first (D9).
> - **Environment:** libcosmic `b713738b` (its iced fork, `cosmic-text` 0.19), Rust 1.100.1, Hyprland on Wayland with NVIDIA. `grim` and `hyprctl` are available for window screenshots. **No IME is installed** (no fcitx5 or ibus) and **no input injector** (`wtype`/`ydotool`), so typing, clicking and IME can only be tried by the user.
> - **How we got here:** reading the fork's sources (2026-12-12) showed:
>   - `Paragraph::with_spans` builds a `cosmic-text` buffer with per-span size, line height, font (weight and style) and colour. Underline, strikethrough and span backgrounds are **not** drawn by `fill_paragraph`; the `rich_text` widget draws them from `span_bounds`.
>   - `hit_test` returns a byte index within a buffer line but not which line. `cursor_position(line, byte, affinity)` and `highlight(line, start, end)` exist in the fork (not upstream iced) and handle wrapping and BiDi.
>   - The stock `text_editor` exposes `Binding::from_key_press`, the standard key map, and handles IME through `shell.request_input_method`; iced draws the preedit itself.
> - **Status:** the editor crate is written (model, markdown styling, widget) and its model is unit-tested to 100% line coverage. The widget has **not** been run in a window yet; the app does not use it yet. Findings are partial.
> - **Last updated:** 2026-12-13.

## Question

Can a custom libcosmic widget give live preview (markup hidden except where the cursor is) with correct caret, selection, mouse and Unicode behaviour, fast enough on large notes?

## Pass/fail criteria

| # | Criterion | How it is checked |
|---|---|---|
| C1 | Headings (larger, bold), **bold**, *italic*, ~~strike~~, `code` (monospace), [links](url) and [[wikilinks]] render with their markup hidden on lines without the cursor | Window screenshot; unit tests on the markup ranges |
| C2 | The cursor's line shows its markup, dimmed, and keeps the styling | Screenshot after moving the cursor (user) |
| C3 | Typing, Enter, Backspace and Delete (including joining lines), multi-line paste, cut and copy | Unit tests on the document model; user |
| C4 | Arrows, word jumps, Home/End, Ctrl+Home/End, PageUp/PageDown; Up/Down keep the column across rendered lines | Unit tests for text motions; user for vertical motion |
| C5 | A click on a rendered line puts the caret on the right source character; drag and Shift+click select | User |
| C6 | Devanagari shapes correctly and the caret moves by grapheme cluster | Screenshot; unit tests |
| C7 | A 5,000-line note opens and scrolls without visible lag; typing stays responsive | Timing measurements; user |
| C8 | IME composition works | **Cannot be checked here** (no IME installed); recorded as untested |

The spike passes if C1-C7 hold, or fail only in ways with a clear fix. It fails if hiding markup, mapping clicks or carets, or performance needs something the toolkit cannot do.

**Out of scope:** saving to disk (the spike never writes your notes), undo/redo, lists/tables/images/embeds rendering, a scrollbar, multiple files, plugins.

## Approach

- **Crate `pothi-editor`** (new workspace member): the editor knows nothing about vaults or the app.
  - `Document`: the text as lines, plus the caret and selection; all editing and text-only motions. No UI types, so it is unit-testable.
  - Markdown styling: parse the whole document with `pulldown-cmark` (offset iterator) into a per-byte style for each line, marking markup bytes (`**`, `#`, `[[`, link targets...) as hidden-in-preview.
  - `DisplayLine`: one source line as displayed, either preview (markup removed) or source (markup shown, dimmed), with byte maps in both directions between display and source.
  - `LivePreview` widget: **one paragraph per source line**, so `hit_test`'s missing line number never matters. Lines touched by the caret or selection render as source. The widget scrolls itself and shapes only the visible lines (line-anchored scrolling), which is the answer to C7. Keys go through the stock `Binding::from_key_press`; vertical motions and clicks are resolved against the layout and sent to the `Document` as explicit positions.
- **App:** the template's demo pages are replaced by one editor showing a sample note, or a file passed on the command line (read only, never written).

## Findings

Partial, as of 2026-12-13. Nothing below has been seen in a window yet.

- **C7, styling cost** (release build, `cargo bench -p pothi-editor`, this machine): styling a 5,000-line note on open takes 8.7 ms, and the full restyle after one keystroke takes 7.7 ms, about half of a 60 Hz frame (16.7 ms). Layout and scrolling are not measured yet. If restyling grows too slow on larger notes, the fix is restyling only the changed region.
- **C3, C4 (text motions) and C6 (grapheme clusters):** covered by the document model's unit tests. How they behave in the window is untested.
