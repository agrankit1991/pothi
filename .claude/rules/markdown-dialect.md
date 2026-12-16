---
paths:
  - "crates/pothi-markdown/**"
---

# pothi-markdown: the dialect

> **Context**
> - **What this is:** the rules for `crates/pothi-markdown`, the one definition of how Pothi reads a note's markdown. Loads when a file in that crate is read or edited.
> - **Why:** the editor's styling and the index must agree on what is a heading, a link or a tag, or the index counts a link the editor does not show (or the reverse). The user chose one shared crate over copying the parser options (D30, DRY over KISS).
> - **Last updated:** 2026-12-16 (links that leave the vault, D81; frontmatter, D83; aliases, D88; an embed's heading, D95; tasks, D97; footnotes, D106).

## One place

- Only this crate sets up the markdown parser. Other crates call `pothi_markdown::parse` and read events through the `pothi_markdown::pulldown_cmark` re-export, so they share one parser version. `deny.toml` enforces it: `pulldown-cmark` is banned everywhere but here (`wrappers`), so a direct dependency anywhere else fails `just deny`.
- Syntax that pulldown-cmark does not know (tags, later aliases and block ids) is recognised here too, never in the editor or the index.
- **Where a link's target is written** (`Link::written`) and **how a target is spelled** (`spell`) are the dialect's too (D54). A target's place is recorded only when its bytes read back as the parsed target, so a rewrite in place never lands on the wrong bytes; `spell` refuses any target no link can hold. `spelled_targets_read_back_as_written` checks the two against `outline` and runs with every dialect change.
- **Which links leave the vault** (`web_links`, `WebAddress`, D81) is the dialect's too: a link whose address is `http`, `https` or `mailto` and passes `WebAddress::new` (a web address names a site, `WebAddress::site`, which the app shows before opening, D82), a mail address in `<>` read with `mailto:` before it; images and wikilinks never. They are read apart from the outline, which holds links into the vault alone, so the index keeps no web addresses.
- **Aliases are frontmatter's `aliases` or `alias` values** (`Frontmatter::aliases`, D88), read by the same hand-written reader as tags: a comma always separates two, also inside quotes, blanks stay, and a value that is empty or holds `[`, `]` or `|` is left out, since an alias is written as a link's label. The outline carries them (`Outline::aliases`); they change how a note is found, never what a link resolves to.
- **Frontmatter is the dialect's own reading** (`frontmatter`, D83): the block between a first line `---` and the next line `---`, only at the very top of a note, and only when every line between reads as a property, a list item, an indented line, a `#` comment or a blank line. `Events` gives it out first as a metadata block (start, the properties as one text when there are any, end) and the parser reads only what follows, with every event's range shifted back into the note. Its `tags` (or `tag`) property gives the outline tags, before the note's inline ones; it holds no heading, link or inline tag. The properties are read by hand in the forms Obsidian writes (`[a, b]`, `- a` items, a plain value), one pass over the lines; there is no YAML parser. A new property read is added to `frontmatter.rs` with its forms in its tests, as tags and aliases are.
- **What an image or embed shows** (`embed`, D55) is the dialect's too: a file in the vault, read from the destination by the same step as a link's target (`target_and_heading`), or an address outside the vault, which Pothi never loads; the heading named after the file (`![[Note#Heading]]`, D95), kept as written for showing a note's section; and the width a `|300` or `|300x200` after the label asks for.
- **Tasks are the dialect's to name** (`Outline::tasks`, D97): a list item that opens with a checkbox, as the parser's task lists read it (`ENABLE_TASKLISTS`), with where the checkbox is written and what the line holds after it. The editor draws checkboxes from the same events, so the two agree on what a task is.
- **Footnotes are part of the dialect** (D106, `ENABLE_FOOTNOTES`): `[^label]` refers to what `[^label]: text` defines; a label nothing defines is text, and letter case does not tell labels apart. `footnotes` gives where each end is written and `Footnotes::other_end` leads from one end to the other; `footnote_definition_mark` is the one place that knows where a definition's `[^label]` ends, and the editor styles by it. The parser's older footnotes (`ENABLE_OLD_FOOTNOTES`) stay off.
- **Tables are part of the dialect** (D71): a header row over a `|---|` row, one row per line, until a blank line; a line right under a table is one more row. A row holds as many cells as the header, and the parser drops the rest of it. A `|` ends a cell even inside a code span or a wikilink unless it is written `\|`.
- **Where Pothi reads a note differently from the parser, `Events` does it,** so both readers see the same: inside a list item, a lone `-` under the item's text is an empty nested item, never a heading underline (D51); inside a table cell, a wikilink or embed written `[[Note\|shown]]` names `Note`, where the parser leaves the backslash on the destination (D71), and `written_target` finds that target without the backslash, so a rename rewrites it in place. Each such difference has tests in `dialect/tests.rs`, and keeps every event's byte range.

## Changing the dialect

- **The parser's metadata blocks stay off.** `ENABLE_YAML_STYLE_METADATA_BLOCKS` starts a block at any `---` of a note whose next line is not blank (read in pulldown-cmark 0.13.6, `scan_metadata_block`), so text between two rules would be taken for properties; `the_parsers_own_metadata_blocks_are_not_part_of_the_dialect` holds it off.
- Turning a parser option on or off changes what both the editor and the index see. Every option the dialect sets, and every option it leaves off on purpose, has a test in `dialect/tests.rs`; the editor's and the index's tests run with the change (`just check` runs them all).
- A dialect change is a decision: record it in `docs/decisions.md`.

## Untrusted input

- Notes are untrusted (`.claude/rules/security.md`): parsing and extraction never panic and never hang, whatever the bytes. Work stays linear in the note's length; nothing recurses per nesting level without a bound.
