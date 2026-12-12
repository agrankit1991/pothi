# Pothi

Pothi (पोथी, a handwritten book) is a notes app for the COSMIC desktop: it keeps notes as plain markdown files and shows them as you write. Formatting appears in place, and the markup comes back only on the line you are editing. It is written in Rust on [libcosmic](https://github.com/pop-os/libcosmic).

**Status:** early. The live-preview editor works on one note at a time (`pothi NOTE`); opening a folder of notes is next. Nothing is released yet.

## Build and run

Pothi needs Rust 1.100 or newer and the libraries libcosmic builds against (on Arch: `libxkbcommon` and `wayland`; on Debian or Ubuntu: `libxkbcommon-dev` and `libwayland-dev`). Tasks run through [just](https://github.com/casey/just):

| Command | What it does |
|---|---|
| `just run [NOTE]` | Builds and opens Pothi, with a markdown file or the welcome note |
| `just check` | Runs every quality gate: formatting, lints, docs, supply chain, tests with coverage |
| `just install` | Installs the release build with its desktop entry, metainfo and icon (`rootdir` and `prefix` change where) |
| `just` | Lists every recipe |

`just check` needs [cargo-deny](https://github.com/EmbarkStudios/cargo-deny) and [cargo-llvm-cov](https://github.com/taiki-e/cargo-llvm-cov). `just install-hooks` makes git run it before each push.

## How the project works

- `CLAUDE.md` holds the working rules: commands, the definition of done, commit format.
- `docs/decisions.md` records every settled decision with the alternatives that lost, and the open questions.
- `docs/editor-spike.md` holds the editor's design questions and what was found.

## Translating

User-facing text lives in [Fluent](https://projectfluent.org/) files under `i18n/`, one folder per language. To add a language, copy `i18n/en` to a folder named for the language (such as `hi` for Hindi) and translate each message; missing messages fall back to English.

## License

MIT OR Apache-2.0, at your choice: see `LICENSE-MIT` and `LICENSE-APACHE`. The AppStream metadata in `resources/pothi.metainfo.xml` is CC0-1.0.
