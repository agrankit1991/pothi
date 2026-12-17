# Pothi

Pothi (पोथी, a handwritten book) is a notes app for the COSMIC desktop: it keeps notes as plain markdown files and shows them as you write. Formatting appears in place, and the markup comes back only on the line you are editing. It is written in Rust on [libcosmic](https://github.com/pop-os/libcosmic).

![Pothi's window: the file tree, four notes in tabs, a note with a heading, links, a task list and a table drawn in place, and the Context panel with the note's outline and backlinks](docs/images/overview.png)

*Pothi on a made-up vault: the file tree, tabs, a note drawn as it is written, and the Context panel with the note's outline and backlinks. More pictures are [further down](#screenshots).*

**Status: early, and not released.** There are no packages; Pothi is built from source. It is developed and tried on Arch Linux under Wayland. On Windows and macOS it builds and its tests pass, checked on every push, but nobody has yet run it in a window on either, so expect rough edges there. Many features are covered by automated tests but have not yet been used day to day by anyone, and the encryption has had no independent audit. Keep a backup of notes you care about.

## What it does

**Notes are files.** A vault is a folder of `.md` files that any other program can read and edit. There is no database and no import step.

- Saves are atomic, and Pothi asks before it would overwrite a note another program changed.
- A note changed by another program while it is open takes the change in place.
- Autosave, and earlier versions of each note kept in the vault (`.pothi/versions/`), compared and restored from a side panel.
- Create, rename, move and trash notes and folders; a rename keeps every link pointing at its note.

**A live-preview editor.**

- Headings, bold, italic, strikethrough, inline code, quotes and callouts (`> [!note]`).
- Lists and task lists with drawn checkboxes; numbered lists renumber themselves.
- Tables drawn as a grid and edited inside their cells, with rows and columns added, moved and aligned from a menu.
- Code blocks highlighted in 221 languages.
- Images (png, jpeg, webp, bmp) and embedded notes (`![[Note]]`, `![[Note#Heading]]`) shown in place.
- Footnotes, frontmatter, and headings that fold the section under them.

**Links between notes.**

- Wikilinks: `[[Note]]`, `[[Note|label]]`, `[[Note#Heading]]`, with suggestions as you type.
- Backlinks, the note's outline and the vault's tags in a side panel.
- Aliases from frontmatter find a note under its other names.

**Finding things.**

| Keys | What opens |
|---|---|
| `Ctrl+O` | The quick switcher: a note by a few letters of its name |
| `Ctrl+Shift+P` | The command palette: every command by name |
| `Ctrl+F`, `Ctrl+H` | Find and replace in the open note, with regular expressions |
| `Ctrl+Shift+F`, `Ctrl+Shift+H` | Find and replace across the vault, narrowed by folder, name or tag |

**A place to work.** Tabs, a split view (`Ctrl+Alt+B`), daily notes (`Ctrl+Shift+D`) and templates, a file tree with drag and drop, a name filter and sorting by name or by when files last changed, import and export, a settings screen (`Ctrl+,`), and a keymap in which every shortcut can be changed, with Cmd in Ctrl's place on macOS.

**Encrypted vaults.** A vault can be encrypted: one encrypted file per note, opened with a password, with a recovery key shown once when the vault is made. See [Encrypted vaults](#encrypted-vaults) for what this does and does not protect.

**Plugins.** Plugins are WebAssembly components that run in a sandbox. See [Plugins](#plugins).

**Nothing leaves your computer.** Pothi makes no network connection of its own and collects nothing. Images on the web are not loaded. A web link opens in your browser only after you click it and confirm.

### Not built yet

Installers and app bundles for any system, sync, a mobile app, a graph view, math, and translations other than English.

## Screenshots

Every picture shows a made-up vault.

| | |
|---|---|
| ![The quick switcher listing the notes that match two typed letters](docs/images/quick-switcher.png)<br>**Find a note** by a few letters of its name (`Ctrl+O`). | ![The command palette listing the commands that match a typed word](docs/images/command-palette.png)<br>**The command palette** finds every command by its name (`Ctrl+Shift+P`). |
| ![The vault search: matching lines from five notes, a preview of the chosen one, and fields that narrow the search by note name and tag](docs/images/vault-search.png)<br>**Find in vault**, with a preview of the match, filters by note name and tag, and regular expressions (`Ctrl+Shift+F`). | ![Two notes side by side](docs/images/split-view.png)<br>**Split view**: a second note beside the open one (`Ctrl+Alt+B`). |
| ![The View menu with its group of four orders for the file tree](docs/images/sort-menu.png)<br>**Sort files** by name or by when they last changed. | ![The Context panel showing the vault's tags and the open tasks of three notes](docs/images/tasks-plugin.png)<br>**Tags and the Tasks plugin** in the Context panel: the vault's open tasks, ticked from the list. |

![A note in Pothi's editor: a heading, links, a task list, a table, a callout and a code block, drawn in place](docs/images/live-preview.png)

*The editor, drawn by the test suite. The caret is on the first line, so that line shows its `#`.*

## Install

Pothi needs:

- Rust 1.100 or newer, with Cargo.
- The libraries libcosmic builds against. On Arch: `libxkbcommon` and `wayland`. On Debian or Ubuntu: `libxkbcommon-dev` and `libwayland-dev`.
- [just](https://github.com/casey/just), to run the recipes below.
- A network connection for the first build: Cargo downloads the dependencies, libcosmic among them.

Build it, then install it for every user of the computer:

```sh
git clone https://github.com/agrankit1991/pothi.git
cd pothi
just build-release
sudo just install
```

This puts the program in `/usr/bin/pothi` with its desktop entry, AppStream metadata and icon. To install into your home folder without `sudo`:

```sh
just prefix="$HOME/.local" install
```

`~/.local/bin` must then be on your `PATH`. If you plan to use encrypted vaults, prefer the system install: a program in your home folder can be replaced by any other program running as you.

`sudo just uninstall` (or `just prefix="$HOME/.local" uninstall`) removes exactly what `install` put in place. Packagers can stage the files with `just rootdir=<folder> install`.

Without `just`, `cargo build --release --locked` builds `target/release/pothi`, and the `install` recipe in the `justfile` lists the four files to copy.

### Windows and macOS

Pothi builds on both with `cargo build --release --locked`, which gives `target/release/pothi` (`pothi.exe` on Windows), and its tests pass there. It has not been run in a window on either system by anyone yet, and there is no installer or app bundle. What differs from Linux:

- Settings, the state file, the log and plugins live where each system keeps such files: under `%APPDATA%\pothi` and `%LOCALAPPDATA%\pothi` on Windows, under `~/Library/Application Support/pothi` on macOS.
- Links, "Open containing folder" and the file dialogs use the system's own, not the desktop portal.
- On macOS the shortcuts are a Mac's: Cmd where this page says Ctrl (`Cmd+S`, `Cmd+O`, `Cmd+Shift+P`), Option with an arrow for a word, Cmd with an arrow for the edge of a line or of the note, `Cmd+[` and `Cmd+]` for back and forward, and `Cmd+Option+F` to replace, since `Cmd+H` hides a window there. They are the keymap preset `macos`, which any system can choose with `preset = "macos"` under `[keymap]` in the config file; `preset = "pothi"` gives a Mac the Ctrl shortcuts. Not tried on a Mac's keyboard yet. The menus there name the key Super, and the welcome note names Ctrl.
- Closing Pothi's memory to other programs while an encrypted vault is open works on Linux only.
- On Windows, files and folders Pothi makes are as private as the folder they are made in (Windows has no file modes), and a rename checks that the new name is free and then renames, which leaves a moment in which another program could take the name.

### Run it

```sh
pothi                  # reopens the last vault, or shows the welcome note
pothi path/to/folder   # opens the folder as the vault
pothi path/to/note.md  # opens the note in its folder
```

To try Pothi without installing it, run `just run` with the same arguments.

### Files Pothi keeps

| Path | What it is |
|---|---|
| `~/.config/pothi/config.toml` | Your settings. The settings screen writes it and keeps your comments; you can edit it by hand |
| `~/.local/state/pothi/state.toml` | The vault, note and tabs to reopen. Deleting it is safe |
| `~/.local/state/pothi/pothi.log` | The diagnostic log. Pothi's records name notes' paths, never their contents; by default only warnings and errors are kept |
| `~/.local/share/pothi/plugins/` | Plugins you add |
| `.pothi/` inside a vault | Earlier versions of that vault's notes |

## Encrypted vaults

An encrypted vault keeps every note and every name encrypted on disk, in the [age](https://age-encryption.org) format with a hybrid post-quantum key. Pothi decrypts into its own memory only, never into a file, and locks the vault after 15 idle minutes (the time can be changed).

It protects against programs on your account that read files (sync and backup tools, agents with file access, malware that scans your home folder) and against someone who gets a copy of the vault folder.

It does not protect against malware already running as you while the vault is open, against programs running as root, or against a forgotten password with no recovery key. The folder tree stays visible: how many files and folders there are, how large they are and when they changed.

The post-quantum half of the vault's key rests on libraries that have not been independently audited, and neither has Pothi's use of them; secrecy against today's computers also rests on X25519. The design, its limits and the choices behind it are in [`docs/encrypted-vaults.md`](docs/encrypted-vaults.md).

## Plugins

A plugin is one `.wasm` file: a WebAssembly component written against the contract in [`crates/pothi-plugins/wit/plugin.wit`](crates/pothi-plugins/wit/plugin.wit). It can add commands to the command palette and a panel of rows to the side panel.

- A plugin has no access to files, the network, the clock or the environment. It reaches notes only through Pothi, and only if you allow it.
- There are two permissions: reading notes and changing notes. Pothi reads what a plugin asks for from the plugin's code before any of it runs.
- Nothing runs until you turn it on in the settings screen (`Ctrl+,`, Plugins), where each plugin shows what it asks for.
- Each call has a budget of work and memory; a plugin that goes over is stopped.

One plugin ships inside Pothi, off until you turn it on: `todo`, a list of the vault's open tasks. Its source in [`plugins/todo`](plugins/todo) is the example to start from. To add a plugin of your own, put its `.wasm` file in `~/.local/share/pothi/plugins/`.

A plugin you allow to change notes can change them. Turn on only plugins you trust. The design is in [`docs/plugins.md`](docs/plugins.md).

## Working on Pothi

| Command | What it does |
|---|---|
| `just run [PATH]` | Builds and opens Pothi |
| `just check` | Runs every quality gate: formatting, lints, docs, supply chain, tests with coverage |
| `just test` | Runs the tests. They need no display: the interface is tested headless |
| `just install-hooks` | Makes git run `just check` before each push, and check each commit message |
| `just` | Lists every recipe |

`just check` needs [cargo-deny](https://github.com/EmbarkStudios/cargo-deny), [cargo-machete](https://github.com/bnjbvr/cargo-machete) and [cargo-llvm-cov](https://github.com/taiki-e/cargo-llvm-cov). Rebuilding the plugins (`just bundled-plugins`, `just plugin-fixtures`) needs Rust's `wasm32-unknown-unknown` target and [wasm-tools](https://github.com/bytecodealliance/wasm-tools); building Pothi itself does not, because the built plugins are committed.

Where to read more:

- `CLAUDE.md` holds the working rules: the project map, commands, the definition of done and the commit format. `.claude/rules/` holds the detailed standards for each area.
- `docs/decisions.md` records every settled decision with the alternatives that lost, and the open questions.
- `docs/performance.md` holds what large vaults cost, measured.

### Contributing

Bug reports and ideas are welcome as [issues](https://github.com/agrankit1991/pothi/issues). For a change to the code:

- `just check` must pass. New logic comes with tests, and public items with doc comments.
- Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/) with a scope, such as `fix(editor): keep the caret in view after a paste`.
- A change of direction starts with `docs/decisions.md`, where the reasons for the current design are written down.

To report a security problem, see [`SECURITY.md`](SECURITY.md).

## Translating

User-facing text lives in [Fluent](https://projectfluent.org/) files under `i18n/`, one folder per language. To add a language, copy `i18n/en` to a folder named for the language (such as `hi` for Hindi) and translate each message; missing messages fall back to English.

## License

MIT OR Apache-2.0, at your choice: see `LICENSE-MIT` and `LICENSE-APACHE`. The AppStream metadata in `resources/pothi.metainfo.xml` is CC0-1.0.

Pothi's dependencies carry their own licenses, all permissive or MPL-2.0; `deny.toml` holds the policy and `just deny` checks it.
