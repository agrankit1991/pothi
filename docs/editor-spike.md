# Editor spike: live preview on libcosmic

> **Context**
> - **What this is:** the plan and (once run) the findings of a time-boxed spike. It tests whether Pothi can have an Obsidian-style live-preview markdown editor built in pure Rust on libcosmic.
> - **Why it exists:** D2 in `decisions.md` accepted that no Rust GUI toolkit ships such an editor, so we write one. If that turns out infeasible inside libcosmic, D2/D3 reopen and anything built on top is wasted, so this runs first (D9).
> - **Environment:** libcosmic `b713738b` (its iced fork, `cosmic-text` 0.19), Rust 1.100.1, Hyprland on Wayland with NVIDIA. `grim` and `hyprctl` are available for window screenshots. **No IME is installed** (no fcitx5 or ibus) and **no input injector** (`wtype`/`ydotool`), so typing, clicking and IME can only be tried by the user.
> - **How we got here:** reading the fork's sources (2026-12-12) showed:
>   - `Paragraph::with_spans` builds a `cosmic-text` buffer with per-span size, line height, font (weight and style) and colour. Underline, strikethrough and span backgrounds are **not** drawn by `fill_paragraph`; the `rich_text` widget draws them from `span_bounds`.
>   - `hit_test` returns a byte index within a buffer line but not which line. `cursor_position(line, byte, affinity)` and `highlight(line, start, end)` exist in the fork (not upstream iced) and handle wrapping and BiDi.
>   - The stock `text_editor` exposes `Binding::from_key_press`, the standard key map, and handles IME through `shell.request_input_method`; iced draws the preedit itself.
> - **Status:** **done; the spike passes** (C1-C7 hold; C8 is partly checked). The app shows the editor with a note named on the command line, or a welcome note. Next is vault basics (D16).
> - **Working notes:** `cargo run -p pothi-editor --example snapshots` renders the welcome note headless to `target/snapshots/*.png`; `cargo bench -p pothi-editor` prints the timings; `crates/pothi-editor/tests/live_preview.rs` holds the headless widget tests.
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

2026-12-13. **Verdict: live preview is feasible on libcosmic; the spike passes.**

How it was checked changed from the plan: `iced_test`, the headless simulator in libcosmic's iced fork, drives the real widget with simulated keys, clicks and IME events, and renders it to PNG images without a window. So most checks the plan left to the user are automated tests now (`crates/pothi-editor/tests/live_preview.rs`, 18 tests).

- **C1, rendering: holds.** Headless renders of the welcome note show headings larger and bold, **bold**, *italic*, ~~strike~~, `code` (monospace on a tinted background), web links and `[[wikilinks]]` (underlined, accent colour) with all markup hidden.
- **C2, the caret's line: holds.** The line with the caret shows `##`, `**`, `*`, `~~`, backticks, `[`, `](url)`, `[[` and `]]` dimmed, and keeps the styling of the text between them.
- **C3, editing: holds.** Model unit tests cover the edits; widget tests show typing, Enter, Backspace, Delete and cut publish the right actions. The simulator's clipboard is empty and write-only, so a real copy-and-paste round trip is **unverified**.
- **C4, motions: holds.** Widget tests cover arrows, Ctrl word jumps, Home/End, Ctrl+Home/End, Shift selection, Up/Down through the layout, and PageUp/PageDown (a page keeps one row of overlap).
- **C5, mouse: holds.** Widget tests cover click placement (line start, line end, below the text), clicks on lines with hidden markup (mapped back to the source), double click (word), triple click (line), Shift+click and drag selection.
- **C6, Devanagari: holds.** Renders show पोथी and bold यह मेरा नोट है shaped correctly; model tests cover grapheme-cluster motions.
- **C7, performance: holds** (release builds, this machine). Styling: 9 ms on open, 8 ms per keystroke (a full restyle). Layout: 27 ms for the first open, of which about 23 ms is one-time font start-up; 4.9 ms for later opens. Wheel scrolling: 0.47 ms per step on average, 0.64 ms at worst. A 60 Hz frame is 16.7 ms. If notes grow far larger, restyling only the changed region is the known fix.
- **C8, IME: partly checked.** A test shows committed text is inserted whole and composition alone changes nothing; the toolkit draws the composition itself. A real input method is **untested** (none installed).
- **Real window:** the app ran for 8 s on Hyprland (Wayland, NVIDIA, the GPU renderer) with no errors or warnings. It has **not been looked at**: the renders above come from the CPU renderer.
- **Limit found:** headless renders are dark-theme only. The widget bakes colours into its shaped text at layout time from libcosmic's active theme, a global that only the app runtime can change. In the running app the theme switches correctly, because each layout compares the active theme's look with the one baked in.
