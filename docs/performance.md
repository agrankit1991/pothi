# Performance on large vaults

> **Context**
> - **What this is:** measurements of Pothi on vaults of 5,000 to 50,000 notes, where the time and memory go, what was done about it (D63) and what is still proposed.
> - **Why it exists:** the user asked on 2026-12-13 for a test on a vault with a large number of files. Until then Pothi had been tried on a few dozen notes.
> - **Environment:** Arch Linux, Hyprland, a 12-thread laptop with 15 GB of memory, Rust 1.100.1, optimised builds. Generated vaults live on an in-memory disk (`/tmp` is tmpfs), so reads are as fast as a warm file cache and syncing a write costs nothing; a real disk adds sync time to every save.
> - **How it was measured:** `cargo bench -p pothi-index` (plain vaults), `cargo bench -p pothi-vault` (encrypted vaults beside plain ones), and the real app on a generated 20,000-note vault with `POTHI_LOG=pothi=debug`, which records how long listing and indexing take. The user's research folder (513 notes) was timed with `POTHI_BENCH_VAULT`, which only lists and reads.
> - **Status:** measured 2026-12-13. The two largest costs were fixed the same day (D63: a vault read again shares what did not change, and indexing uses every core); "After D63" has the new timings. The sections before it record what was measured first and are kept as the baseline. The remaining proposals at the end are proposals.
> - **Working notes:** the generated notes have 40 lines and 40 links each, far more links than real notes, so link costs are an upper bound. Timings vary by a few percent between runs.
> - **Last updated:** 2026-12-14 (imports; scans piling up while files change, D67).

## What was found

- **The window stays fast.** Tried in a real window on a 20,000-note vault (2026-12-13): moving between notes had no delay. Listing and indexing run off the UI thread.
- **Every change re-reads the whole vault.** When any note changes on disk, Pothi's own saves included, the app lists the vault and indexes every note again. At 20,000 notes that is 2.6 s of one core after each save. Until it finishes, backlinks, link targets and the quick switcher's list are those from before the change.
- **Indexing uses one core,** and most of its time is resolving links, not reading or parsing.
- **Memory grows with links:** 544 MB with the 20,000-note vault open (27 KB a note at 40 links a note).
- **An encrypted vault adds about 0.14 ms a file at unlock,** on one core, on top of the 1.65 s the password costs by design.

## Plain vaults

`cargo bench -p pothi-index`, notes of 40 lines with 40 links each:

| Step | 5,000 notes | 20,000 notes | 50,000 notes |
|---|---|---|---|
| List the vault | 5 ms | 17 ms | 46 ms |
| Read and index every note | 0.54 s | 2.26 s | 5.64 s |
| of which: read from disk | 0.05 s | 0.19 s | 0.46 s |
| of which: parse each note | 0.17 s | 0.70 s | 1.80 s |
| of which: resolve links and collect backlinks | about 0.3 s | about 1.4 s | about 3.4 s |
| List one note's backlinks | 0.05 ms | 0.09 ms | 0.08 ms |

The cost is linear: about 0.11 ms a note, or 2.8 microseconds a link. The "of which" rows come from running the parts separately, so they add up only roughly.

The user's research folder (513 notes, 14 MiB, 16,704 links): listed in 2 to 9 ms, read and indexed in 0.12 to 0.19 s.

## The app on 20,000 notes

From the diagnostic log (`pothi::app` records at `debug`):

| What | Time |
|---|---|
| List the vault when it opens | 39 ms |
| Index ready after opening | 2.7 s |
| One note changed by another program: list again | 63 ms |
| One note changed by another program: index again | 2.6 s |
| Memory held (resident) | 544 MB |

Not measured: how long a redraw takes with thousands of rows open in the file tree (every open row is built on each redraw; folders start closed), and the quick switcher's time per keystroke. Neither felt slow in the user's try.

## Encrypted vaults

`cargo bench -p pothi-vault`, notes of 1,790 bytes in 50 folders, on the tree layout (D62), beside a plain vault of the same notes:

| Step | Encrypted, 5,000 | Encrypted, 20,000 | Plain, 20,000 |
|---|---|---|---|
| Create or unlock (password stretching) | 1.70 s | 1.70 s | - |
| First listing after opening | 0.20 s | 0.59 s | 22 ms |
| Listing again | 16 ms | 67 ms | 21 ms |
| Read one note | 0.17 ms | 0.18 ms | 0.03 ms |
| Save one note | 0.58 ms | 0.62 ms | 0.06 ms |
| Create and write every note | 5.4 s | 37.7 s | 0.77 s |

The first listing opens the start of every file for its name (0.14 ms a file on one core) on every core (D64); on one core it took 0.65 s and 2.63 s. File size does not matter: 100 files of 2 MiB list in 5 ms. Indexing an encrypted vault was not measured: the app does not open one yet.

## After D63

The same probe and the same app, after `Index::read` was given the index read before and made to use every core (12 threads here):

| Step | 5,000 notes | 20,000 notes | 50,000 notes |
|---|---|---|---|
| Read and index every note, first time | 0.09 s (was 0.54) | 0.34 s (was 2.26) | 0.87 s (was 5.64) |
| Read again, nothing changed | 0.015 s | 0.05 s | 0.14 s |
| List and read again, one note changed | 0.02 s | 0.08 s | 0.20 s |
| List and read again, one file added | 0.05 s | 0.21 s | 0.55 s |

The research folder: 0.04 s for a first read (was 0.12 to 0.19), 0.006 s to read it again unchanged.

The app on the 20,000-note vault, from its log: index ready 0.39 s after opening (was 2.7 s); after another program changed one note, listed in 71 ms and indexed in 86 ms (was 2.6 s). Memory held: 478 MB (was 544 MB).

What a read after a change still costs is reading every file (told apart by fingerprint, never by timestamp) and, when a file came, went or moved, resolving every link again.

## Imports (D66, measured 2026-12-14)

`cargo bench -p pothi-vault --bench import`, notes of 2.6 KB, with almost no password stretching (it plays no part in an import):

| Import | Encrypted | Plain |
|---|---|---|
| 5,000 notes in 50 folders | 2.0 s | 0.14 s |
| 5,000 notes in one folder | 6.5 s | 0.13 s |
| A generated vault of 20,006 notes in 416 folders (79 MB; 20,402 brought in, its `.pothi` folder left out) | 8.6 s | 0.65 s |
| `~/code/research`, read only (605 brought in, 389 left out; measured before the fix below) | 0.45 s | 0.03 s |

- **Found:** the one-folder case first took 101 s (and the 50-folder case 4.2 s). For every new name the sealed layout listed the folder in full: a stat and several allocations per entry, and a 32-letter scan for each of a name's 24 characters.
- **Done:** a name not yet known is looked for only among the entries that came to the folder since its names were told, known names are passed over by one hash lookup, the name-form check compares ranges, and the import asks about a name once.
- **Still there:** each new name reads its folder's list once, so one folder of n files costs n squared reads of a name, at about 0.2 microseconds each: 20,000 notes in one folder would take about 2 minutes (estimate from the measurement, not measured); the same number spread over 416 folders took 8.6 s (the table above). Telling the layout what the vault itself just wrote would remove it; not built, since it means trusting the folder's modification time between listings.
- The plain import syncs every file; on the in-memory disk used here a sync costs nothing, so a real disk will be slower for both kinds (not measured).

## Scans piling up while files change (D67, found 2026-12-14)

The first import of the generated 20,006-note vault into an encrypted vault in a real window (not the probe) was stopped by the user after 5 minutes with 11,713 of 20,402 entries in; alone, the same import takes 8.6 s.

- **Found, from the window's log (`POTHI_LOG=pothi=debug`):** the import's own writes set off the file watch, and every signal (one per quarter second) started a listing and an index read of the whole vault without waiting for those running. 592 listings and 591 index reads started. Up to about 5,000 entries each pair finished within the quarter second (35 ms and 170 ms at 5,150 entries); past that they overlapped, each slowed the others, and they ended at 16 to 27 s per listing and 47 to 74 s per index read, dozens at once on every core. No result was taken in, because each was older than the newest started, so no read shared anything with the one before.
- **Done (D67):** listing and indexing each run one at a time; a change during a run leads to exactly one more run after it.
- **After the fix, same import in a real window:** all 20,402 entries in within about 16 s (from the log's times: the first listing during the import at 542 entries, the last at 20,411). 64 listings and 38 index reads ran, the slowest 0.34 s and 0.77 s, and the last index read covered all 20,411 entries. The time is about twice the import alone (8.6 s): the listings and index reads that keep the tree and the index current while it copies share the cores with it.
- **Later the same day, at 53,012 entries** in that encrypted vault (after two more imports): a listing took 0.85 s and an index read 1.8 s once the copying had ended; while a copy ran they took up to 2.1 s and 2.3 s.
- The headless tests and the probe run no file watch, so they could not show the pile-up and do not measure it; a change to how scans start needs a try in a real window.

## Proposed, in order of effect

Proposals 1 and 2 are built (D63); 3 and 4 are open.

1. **Index only what changed.** Each note's parsed contents are kept and shared with the next index when its text is the same, and its resolved links too when no file came, went or moved; a save then costs reading the files and one note's parse.
2. **Use every core.** Parsing notes and resolving their links are independent per note, so they are spread over the machine's threads with the standard library's scoped threads (no new crate). The names in an encrypted vault's first listing are told the same way (D64).
3. **Hold less per link.** Each backlink keeps a copy of its line of context and of the linking note's path; reading the context when the panel shows it, and sharing paths, would cut memory several times (estimate, not measured).
4. **Draw only the rows in view** in the file tree, once a folder with thousands of notes is opened and felt to be slow.
