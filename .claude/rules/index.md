---
paths:
  - "crates/pothi-index/**"
---

# pothi-index: the index

> **Context**
> - **What this is:** the rules for `crates/pothi-index`, which knows what every note holds and which note each link points to. Loads when a file in that crate is read or edited.
> - **Why:** following links, backlinks, the quick switcher and renames that update links all ask the index, so it must give one answer for every caller and never drift from the notes on disk (D32).
> - **Last updated:** 2026-12-13 (backlink lines).

## A snapshot

- An `Index` is built in one pass and never edited: when files change, Pothi reads a new one in the background. Incremental updates come only when a measurement shows a rebuild is too slow; `cargo bench -p pothi-index` measures it (5,000 notes, 200,000 links: about 0.43 s to read and index, 2026-12-13).
- Work that every query would repeat is done once while building: links are resolved then, so backlinks are a lookup, and each backlink keeps the line its link sits on (D35), so showing backlinks never reads a note. Queries run on the UI thread and stay well under a frame.
- `Index::new` takes notes in any order and holds them in path order; a path given twice keeps its last text. Links are resolved only once every note is known, since a note listed later can change where an earlier note's link points.
- Notes are read only through `pothi_vault::Vault::read`, which keeps every read inside the vault.

## Resolving links

- `resolution.rs` holds the rules that turn a written target into file paths, and `Index::resolve` applies them; no other code decides where a link points. The index holds notes and the images notes embed (D55), an image with an empty outline; at each step a target is tried as written before `.md` is added, so an image is named with its extension and a note usually without. A change to the rules is a decision (`docs/decisions.md`) and comes with tests for the cases it changes.
- `Index::link_target` writes links with the same rules in reverse (D38): the shortest target that names only that note and `resolve` reads back to it. A change to `resolve` keeps the two in step; the tests resolve every target `link_target` gives.
- The rules aim to match Obsidian, so an Obsidian vault's links land on the same notes. Where that match is unverified, `docs/decisions.md` says so.

## Moves (D54)

- **A rename never changes which file a link points to.** `FileMoves` holds the vault's files (notes and images) before and after a move as two path-only indexes (where a link points depends on which notes exist, never on what they say); `retarget` gives the target edits that point each link back at the note it named before, written with `link_target`.
- **A note is rewritten correctly or not at all.** `retarget` parses the rewritten text again; when any link would read back elsewhere, it returns no edits and counts every such link in `left`. Links it can't rewrite in place (no `Link::written`, or a path `spell` refuses) count in `left` too, and callers report them.
