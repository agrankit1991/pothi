---
paths:
  - "**/*.rs"
---

# libcosmic and its iced fork: verified facts

> **Context**
> - **What this is:** facts about libcosmic (`b713738b`) and System76's iced fork that were checked in their source and that cost time when guessed. Loads when a `.rs` file is read or edited.
> - **How to use it:** trust these for the pinned revision. After bumping libcosmic in `Cargo.lock`, re-check any fact that the change touches, and add new ones here the moment they cost time.
> - **Source checked:** `~/.cargo/git/checkouts/libcosmic-*/b713738/` (the fork lives in its `iced/` submodule).
> - **Last updated:** 2026-12-13.

## Dependency

- libcosmic is a git dependency (not on crates.io), declared once in `[workspace.dependencies]`. Its `iced/` is the fork `pop-os/iced`, so crates built for upstream iced generally do not fit its types.
- Build with `--workspace` so libcosmic compiles once with one feature set; `-p <crate>` alone resolves different features and recompiles it.
- **Licenses (D12):** libcosmic, `cosmic-config`, `cosmic-config-derive` and `cosmic-theme` are MPL-2.0 (the repo's LICENSE) but declare no license field, so `deny.toml` clarifies them. Never enable libcosmic's `desktop` feature: it pulls in `cosmic-settings-config` from `pop-os/cosmic-settings-daemon`, which is GPL-3.0 (`deny.toml` bans it). Re-check both facts after bumping libcosmic.
- The COSMIC app template (`pop-os/cosmic-app-template`) has no license, so code is never copied from it.

## Paths that differ from upstream habits

- `mouse::Click` and `mouse::click::Kind` live in `cosmic::iced::advanced::mouse`, not `cosmic::iced::mouse`.
- `Padding::x()` / `Padding::y()` return the total horizontal / vertical padding; `horizontal()` / `vertical()` are setters.
- The stock key map is reusable: `cosmic::iced::widget::text_editor::{Binding, KeyPress, Motion, Status}` and `Binding::from_key_press`, which returns `None` unless `status` is `Status::Focused`.
- Theme colours: `cosmic::theme::active().cosmic()` gives `on_bg_color()`, `accent_color()`, `accent_text_color()`; `Color::from(..)` converts them. Fonts: `cosmic::font::default()` and `cosmic::font::mono()`.

## Text

- `Paragraph::with_spans` builds one `cosmic-text` buffer; spans carry size, line height, font and colour. `fill_paragraph` draws glyphs only: underline, strikethrough and span backgrounds must be drawn by the widget from `span_bounds(span_index)`, as `rich_text` does.
- `hit_test(point)` returns a **byte** offset (named `CharOffset`) within a buffer line, without saying which line. Keep one source line per paragraph when hit-testing matters.
- cosmic-text 0.19 starts a new buffer line at every paragraph separator (Unicode bidi class B: `\r`, U+001C to U+001E, U+0085, U+2029) whenever the text is not plain ASCII, so such a character inside one paragraph splits it. Found by the editor review, 2026-12-13.
- Fork-only helpers: `cursor_position(line, byte, affinity)` gives the caret point and `highlight(line, start, end)` gives selection rectangles; both handle wrapping and BiDi.
- `Text` has an `ellipsize` field (`text::Ellipsize::None`).

## Testing without a window

- **`iced_test` works with libcosmic.** It is in the fork; take it as a dev-dependency from the libcosmic git URL (`iced_test = { git = "https://github.com/pop-os/libcosmic.git" }`) so it resolves to the same commit and shares iced's types. `cosmic::Theme` and `cosmic::Renderer` meet its bounds.
- Build with `Simulator::with_size(cosmic::iced::Settings::default(), size, element)`; `iced_test::simulator::Settings` is private. It renders with tiny-skia; `ICED_TEST_BACKEND` picks another backend.
- Its helpers send key events without modifiers; build `keyboard::Event::KeyPressed` by hand for Ctrl or Shift. Its clipboard is null: copy writes nowhere, paste reads nothing.
- `snapshot(&theme)` renders at 2x scale; `matches_image(path)` writes the PNG (named with the renderer, such as `-tiny-skia.png`) when the file is missing, otherwise compares.
- **The active theme is a crate-private global** (`cosmic::theme::active()`), set only by the app runtime. Headless code always sees the default dark theme and cannot switch it.
- `cosmic::Core::default()` builds an app without a window, so `Application::init`, `update` and `view` are testable.
- Integration tests get a scratch directory in `env!("CARGO_TARGET_TMPDIR")`.
- **Tasks run in tests:** `runtime::task::into_stream(task)` drained with `futures::executor::block_on` yields `runtime::Action::Output(cosmic::Action::App(message))` for app messages and `runtime::Action::Exit` for an exit. `drive` in `src/app.rs`'s tests feeds them back through `update`, a small runtime.
- The simulator's `find` and `click` take visible text (`ui.click("Save")`) or a `Point`.
- **The simulator starts from a fresh widget cache**, so state that carries across rebuilds (scrolling, what a widget remembers between documents) needs the runtime's loop: `UserInterface::build(element, size, cache, &mut renderer)`, `update(..)`, `into_cache()`, with a renderer from `<cosmic::Renderer as advanced::renderer::Headless>::new(font, size, None)` run with `iced_test::futures::futures::executor::block_on`. `Window` in `crates/pothi-editor/tests/live_preview.rs` does this. Where a text widget draws its caret shows in `update`'s result: after a `window::Event::RedrawRequested`, `user_interface::State::Updated { input_method: InputMethod::Enabled { cursor, .. }, .. }` holds the caret's rectangle (`Window::caret`).

## App

- `multi-window` is a default feature, so `set_window_title(title, id)` takes the id, from `core.main_window_id()`.
- `cosmic::widget::column()` takes its children as an argument; `cosmic::iced::widget::column![a, b]` is the easy form.
- **Closing:** the header's close button calls `Application::on_app_exit`; returning a message handles it in `update`, returning `None` closes the main window. A compositor close (Alt+F4, Hyprland's killactive) closes at once unless `Settings::exit_on_close(false)`; then it arrives through `window::close_requests()`. That setting also stops the exit when the main window closes, so an app using it must end with `cosmic::iced::exit()` itself, or it lingers with no window.
- `button::icon(handle)` returns an icon-button builder, not `Button`; helpers take `impl Into<Element>`. `on_press_maybe(Option<Message>)` disables a button with `None`. Tooltips: `widget::tooltip(content, label, tooltip::Position::Bottom)`.
- Dialogs: `Application::dialog` returns `widget::dialog().title().body().primary_action().secondary_action().tertiary_action()`; `button::suggested`, `destructive`, `standard` and `text` make the actions.
- Navigation bar: `nav_model()` returning `Some` shows it. `nav_bar::Model::insert()` chains `.text()`, `.icon(icon::from_name(..))`, `.indent(u16)`, `.data(T)` and `.activate()`; read back with `data::<T>(id)`, `iter()`, `active()`, `text(id)`, `indent(id)`.
- Blocking work (disk): `cosmic::iced::runtime::task::blocking(|mut sender| ...)` runs on its own thread; `.map(cosmic::Action::App)` makes it an app task. Async work: `cosmic::task::future(async { .. })`.
- Folder picker (the `xdg-portal` feature): `cosmic::dialog::file_chooser::open::Dialog::new().title(..).open_folder().await`, then `response.url().to_file_path()`.
- Shortcuts: `keyboard::listen()` yields only key events no widget captured.
- **Named icons come only from the COSMIC icon theme.** `icon::from_name(..)` looks in the theme from the COSMIC config (`Cosmic` when there is none, as on Hyprland), then in `Cosmic`; it never tries the desktop's own theme (Adwaita, Papirus). Without the `cosmic-icon-theme` package the lookup returns `None` and icon-only buttons draw blank. Headless tests see the same; `icon::from_name(name).path()` shows what resolved. Checked 2026-12-13.
- Fluent (`i18n-embed`) wraps each argument in Unicode isolation marks (U+2068 to U+2069), so a right-to-left value cannot reorder the surrounding text. Tests expect them.

## Widgets

- `Widget::layout` gets `&mut Tree`, so shaping and caches belong there; `draw` gets `&Tree` only. `update` can mutate state but layout reruns only after a message or `shell.invalidate_layout()`.
- IME: answer `Event::Window(RedrawRequested)` with `shell.request_input_method(InputMethod::Enabled { cursor, purpose, preedit })`; the toolkit draws the preedit itself. Handle `input_method::Event::{Opened, Preedit, Commit, Closed}`.
- `cosmic::Element<'a, Message>` is `iced::Element<'a, Message, cosmic::Theme, cosmic::Renderer>`; implement `Widget<Message, cosmic::Theme, cosmic::Renderer>`.
