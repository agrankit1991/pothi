---
paths:
  - "crates/pothi-index/**"
---

# pothi-index: the index

> **Context**
> - **What this is:** the rules for `crates/pothi-index`, which knows what every note holds and which note each link points to. Loads when a file in that crate is read or edited.
> - **Why:** following links, backlinks, the quick switcher and renames that update links all ask the index, so it must give one answer for every caller and never drift from the notes on disk (D32).
> - **Last updated:** 2026-12-16 (a note's tags, D84, and headings, D85; the notes of each tag, D87; aliases, D88; open tasks, D97).

## A snapshot

- An `Index` is never edited: when files change, Pothi reads a new one in the background, handing `Index::read` the one before (D63).
- **A read after another gives exactly what a first read gives.** The index before only saves work: a note's `Contents` (outline, each link's line) are shared when its text on disk has the fingerprint they were read from, and its link targets are shared when, in addition, both indexes list the very same paths (a file that comes, goes or moves can change where any link points). Every file is read each time; nothing trusts a timestamp. Tests that read a vault again compare the result with a first read (`read_again` in `index/tests.rs`).
- **Files are named by number:** a file's place in `files`, which is in path order. Numbers mean nothing in another index unless it lists the same paths, which is the one case targets are shared in.
- Reading notes and resolving links run on every core through `pothi_parallel_map::mapped` (its own crate, shared with the vault's encrypted listing, D64), which keeps the order of its input; work passed to it only reads shared state.
- `cargo bench -p pothi-index` measures all of it (20,000 notes, 800,000 links, 2026-12-13: 0.34 s for a first read, 0.08 s after one note changed, 0.21 s after a file was added).
- **A note's open tasks are kept with it** (`Contents::open_tasks`, D97): each one's line, counted by line breaks as the editor numbers lines, and its text. `with_open_tasks` lists the notes that hold one, so `Index::open_tasks` looks at no other note and a caller that shows the first few stops early.
- **A note's aliases are a lookup** (`Index::aliases`, D88), for finding a note by another name. `resolve` never reads them: an alias is no link target, so link resolution (D32) and renames (D54) stay as they are.
- **A note's headings are a lookup** (`Index::headings`, D85), for the suggestions under a link being typed.
- **A note's tags are a lookup** (`Index::tags`, D84): the outline's, its frontmatter's first, as written. The vault's search filters by them, so it reads no note the filter leaves out; a caller that needs the open note's unsaved tags reads them from its text.
- **The notes of each tag are collected while building** (`by_tag`, D87), keyed by the tag's name lowercased and holding the name as the first note by path writes it. A nested tag is entered under every tag it is nested in, so `notes_tagged("work")` holds the notes of `work/urgent`, the same reading as the vault search's tag filter (D84). A note is entered once per tag however often it names it.
- Work that every query would repeat is done once while building: links are resolved then, so backlinks are a lookup, and each link's line is kept with its note (D35), so showing backlinks never reads a note. Queries run on the UI thread and stay well under a frame.
- `Index::new` takes notes in any order and holds them in path order; a path given twice keeps its last text. Links are resolved only once every note is known, since a note listed later can change where an earlier note's link points.
- Notes are read only through `pothi_vault::Vault::read`, which keeps every read inside the vault.

## Resolving links

- `resolution.rs` holds the rules that turn a written target into file paths, and `Index::resolve` applies them; no other code decides where a link points. The index holds notes and the images notes embed (D55), an image with an empty outline; at each step a target is tried as written before `.md` is added, so an image is named with its extension and a note usually without. A change to the rules is a decision (`docs/decisions.md`) and comes with tests for the cases it changes.
- `Index::link_target` writes links with the same rules in reverse (D38): the shortest target that names only that note and `resolve` reads back to it. A change to `resolve` keeps the two in step; the tests resolve every target `link_target` gives.
- The rules aim to match Obsidian, so an Obsidian vault's links land on the same notes. Where that match is unverified, `docs/decisions.md` says so.

## Moves (D54)

- **A rename never changes which file a link points to.** `FileMoves` holds the vault's files (notes and images) before and after a move as two path-only indexes (where a link points depends on which notes exist, never on what they say); `retarget` gives the target edits that point each link back at the note it named before, written with `link_target`.
- **A note is rewritten correctly or not at all.** `retarget` parses the rewritten text again; when any link would read back elsewhere, it returns no edits and counts every such link in `left`. Links it can't rewrite in place (no `Link::written`, or a path `spell` refuses) count in `left` too, and callers report them.
