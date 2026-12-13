---
paths:
  - "**/*.rs"
---

# libcosmic and its iced fork: verified facts

> **Context**
> - **What this is:** facts about libcosmic (`b713738b`) and System76's iced fork that were checked in their source and that cost time when guessed. Loads when a `.rs` file is read or edited.
> - **How to use it:** trust these for the pinned revision. After bumping libcosmic in `Cargo.lock`, re-check any fact that the change touches, and add new ones here the moment they cost time.
> - **Source checked:** `~/.cargo/git/checkouts/libcosmic-*/b713738/` (the fork lives in its `iced/` submodule).
> - **Last updated:** 2026-12-13 (overlays, simulator typing).

## Dependency

- libcosmic is a git dependency (not on crates.io), declared once in `[workspace.dependencies]`. Its `iced/` is the fork `pop-os/iced`, so crates built for upstream iced generally do not fit its types.
- Build with `--workspace` so libcosmic compiles once with one feature set; `-p <crate>` alone resolves different features and recompiles it.
- **Licenses (D12):** libcosmic, `cosmic-config`, `cosmic-config-derive` and `cosmic-theme` are MPL-2.0 (the repo's LICENSE) but declare no license field, so `deny.toml` clarifies them. Never enable libcosmic's `desktop` feature: it pulls in `cosmic-settings-config` from `pop-os/cosmic-settings-daemon`, which is GPL-3.0 (`deny.toml` bans it). Re-check both facts after bumping libcosmic.
- The COSMIC app template (`pop-os/cosmic-app-template`) has no license, so code is never copied from it.

## Paths that differ from upstream habits

- `mouse::Click` and `mouse::click::Kind` live in `cosmic::iced::advanced::mouse`, not `cosmic::iced::mouse`.
- `Padding::x()` / `Padding::y()` return the total horizontal / vertical padding; `horizontal()` / `vertical()` are setters.
- **Key presses:** `KeyPressed.key` is the key without modifiers (lowercase for letters), `text` is what the layout types with every modifier held (Ctrl+S gives a control character), and `Key::to_latin(physical)` gives the Latin letter on non-Latin layouts. There is no `key::Named::Space`: Space arrives as `Key::Character(" ")`. The stock key map (`Binding::from_key_press`) turns Alt+Left into a plain caret move and captures it, so an app shortcut on Alt+arrows never reaches the app through a stock text editor; Pothi's editor takes chords from its keymap first (D43). Checked 2026-12-13.
- `event::listen_with(f)` takes a plain `fn(Event, event::Status, window::Id) -> Option<Message>`, the event by value; the mouse's side buttons arrive as `mouse::Button::Back` and `Forward`.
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
- Its helpers send key events without modifiers; build `keyboard::Event::KeyPressed` by hand for Ctrl or Shift. A hand-built press with `text: None` types nothing (the key map inserts the event's text), so type with `ui.typewrite(..)`. One `Simulator` keeps its widget state across `simulate` calls while its element stays the same. Its clipboard is null: copy writes nowhere, paste reads nothing.
- `snapshot(&theme)` renders at 2x scale; `matches_image(path)` writes the PNG (named with the renderer, such as `-tiny-skia.png`) when the file is missing, otherwise compares.
- **The active theme is a crate-private global** (`cosmic::theme::active()`), set only by the app runtime. Headless code always sees the default dark theme and cannot switch it.
- `cosmic::Core::default()` builds an app without a window, so `Application::init`, `update` and `view` are testable.
- Integration tests get a scratch directory in `env!("CARGO_TARGET_TMPDIR")`.
- **Tasks run in tests:** `runtime::task::into_stream(task)` drained with `futures::executor::block_on` yields `runtime::Action::Output(cosmic::Action::App(message))` for app messages and `runtime::Action::Exit` for an exit. `drive` in `src/app/tests.rs` feeds them back through `update`, a small runtime.
- The simulator's `find` and `click` take visible text (`ui.click("Save")`), a widget `Id`, a `Point` or a closure over `iced_test::selector::Candidate`.
- **`click(point)` clicks the centre of the first widget holding the point,** often a container around many buttons, not the point itself. To press at an exact spot: `ui.point_at(point)` then `ui.simulate([ButtonPressed(Left), ButtonReleased(Left)])` (`press_at` in `src/app/tests.rs`).
- **libcosmic's text input panics under the simulator's search:** its `operation::TextInput::text` is `todo!()`, and the text, `Id` and `Point` selectors read it whenever they meet (or land on) a text input. On a view holding one, search with a closure that matches only `Candidate::Text` (`text_at` in `src/app/tests.rs`). Only `iced_selector` calls it, and that crate reaches Pothi only through the `iced_test` dev-dependency, so shipped builds are unaffected (checked with `cargo tree -e normal -i iced_selector`, 2026-12-13).
- **`runtime::task::blocking` starts its thread when the task is created,** not when the runtime polls it: dropping the task does not stop the work. A test that merely builds a task for real disk work (moving to the trash, say) does that work.
- **The simulator starts from a fresh widget cache**, so state that carries across rebuilds (scrolling, what a widget remembers between documents) needs the runtime's loop: `UserInterface::build(element, size, cache, &mut renderer)`, `update(..)`, `into_cache()`, with a renderer from `<cosmic::Renderer as advanced::renderer::Headless>::new(font, size, None)` run with `iced_test::futures::futures::executor::block_on`. `Window` in `crates/pothi-editor/tests/live_preview.rs` does this. Where a text widget draws its caret shows in `update`'s result: after a `window::Event::RedrawRequested`, `user_interface::State::Updated { input_method: InputMethod::Enabled { cursor, .. }, .. }` holds the caret's rectangle (`Window::caret`).

## App

- `multi-window` is a default feature, so `set_window_title(title, id)` takes the id, from `core.main_window_id()`.
- `cosmic::widget::column()` takes its children as an argument; `cosmic::iced::widget::column![a, b]` is the easy form.
- **Closing:** the header's close button calls `Application::on_app_exit`; returning a message handles it in `update`, returning `None` closes the main window. A compositor close (Alt+F4, Hyprland's killactive) closes at once unless `Settings::exit_on_close(false)`; then it arrives through `window::close_requests()`. That setting also stops the exit when the main window closes, so an app using it must end with `cosmic::iced::exit()` itself, or it lingers with no window.
- `Application::footer()` returning `Some` shows a strip along the window's bottom: a status bar.
- Button builders take setters from `derive_setters`: `button::icon(handle).label(text)` draws the text beside the icon. Only icon and image buttons have `.selected(bool)`; `button::text` lacks it.
- `button::icon(handle)` returns an icon-button builder, not `Button`; helpers take `impl Into<Element>`. `on_press_maybe(Option<Message>)` disables a button with `None`. Tooltips: `widget::tooltip(content, label, tooltip::Position::Bottom)`.
- **A dialog covers the mouse only.** libcosmic shows `Application::dialog` in a modal popover that captures mouse and touch events and skips `operate` (focus operations) for the content under it, but passes keyboard and input-method events through. Keys a dialog's widgets don't capture (a text input lets Up, Down and Tab go) reach a focused widget underneath, then `keyboard::listen()`. Checked in `src/widget/popover.rs` and `text_input/input.rs`, 2026-12-13.
- Dialogs: `Application::dialog` returns `widget::dialog().title().body().primary_action().secondary_action().tertiary_action()`; `button::suggested`, `destructive`, `standard` and `text` make the actions.
- **Navigation bar menus:** `nav_context_menu()` returns `menu::nav_context(&key_binds, menus)` with **one inner `Vec` per entry, in the model's order**; libcosmic asserts the counts match when it shows a menu, so build the list from `nav.iter()`. A right-click calls `on_nav_context(id)` without selecting the entry (selection is the left button); the core's record of that id is `pub(crate)`, so the app keeps the entry itself. Menu actions implement `menu::Action` (`Copy + Eq`, `type Message = cosmic::Action<Message>`). The open menu's items render in an overlay the simulator's search can't see, so tests call `on_nav_context` and send the picked message themselves.
- `on_escape` is called when Escape reaches the app; dialogs close through it.
- **Context drawer** (a side panel on the right): `Application::context_drawer` returns `cosmic::widget::context_drawer(content, on_close).title(..)` (the `cosmic::app` forms are deprecated); libcosmic calls it only while the drawer shows or animates. Show and hide with `core.set_show_context(bool)`, read with `core.show_context()` (the field itself is private). It overlays the content by default; `core.window.context_is_overlay = false` (set in `init`) docks it beside the content, and on narrow windows libcosmic then collapses the navigation bar. `ContextDrawer::is_enabled()` tells a test the app provides one.
- Lists in COSMIC style: `widget::list::list_column().add(..)` takes elements or `list::button(content).on_press(..)` rows.
- `text_input::focus(id)` and `text_input::select_all(id)` are tasks; give the field `.id(widget::Id::new(..))`. `widget::dropdown(labels, selected_index, on_selected)` takes owned labels as a `Vec<String>`.
- Navigation bar: `nav_model()` returning `Some` shows it. `nav_bar::Model::insert()` chains `.text()`, `.icon(icon::from_name(..))`, `.indent(u16)`, `.data(T)` and `.activate()`; read back with `data::<T>(id)`, `iter()`, `active()`, `text(id)`, `indent(id)`.
- Blocking work (disk): `cosmic::iced::runtime::task::blocking(|mut sender| ...)` runs on its own thread; `.map(cosmic::Action::App)` makes it an app task. Async work: `cosmic::task::future(async { .. })`.
- Folder picker (the `xdg-portal` feature): `cosmic::dialog::file_chooser::open::Dialog::new().title(..).open_folder().await`, then `response.url().to_file_path()`.
- Shortcuts: `keyboard::listen()` yields only key events no widget captured.
- **Long-running sources** (a file watch): `Subscription::run_with(data, builder)`, where `data: Hash` is the subscription's key and `builder` is a plain `fn(&D) -> impl Stream` (no captures; clone what it needs out of `data`). The runtime's tracker keeps a stream running while its key stays in `subscription()`'s result and cancels it when the key goes, which drops the stream. Build the stream with `cosmic::iced::stream::channel(size, async move |output| ..)`: values its future holds (a watcher) live exactly as long as the subscription. `cosmic::iced::futures` re-exports `futures` (`SinkExt`, `StreamExt`, `channel::mpsc`). In tests, `futures::executor::block_on(stream.next())` runs such a stream without the app.
- **Named icons come only from the COSMIC icon theme.** `icon::from_name(..)` looks in the theme from the COSMIC config (`Cosmic` when there is none, as on Hyprland), then in `Cosmic`; it never tries the desktop's own theme (Adwaita, Papirus). Without the `cosmic-icon-theme` package the lookup returns `None` and icon-only buttons draw blank. Headless tests see the same; `icon::from_name(name).path()` shows what resolved. Checked 2026-12-13.
- Fluent (`i18n-embed`) wraps each argument in Unicode isolation marks (U+2068 to U+2069), so a right-to-left value cannot reorder the surrounding text. Tests expect them.

## Widgets

- **Overlays** (a list over other content, such as the editor's suggestions): `Widget::overlay(&mut self, tree, layout, renderer, viewport, translation)` returns `Some(overlay::Element::new(Box::new(..)))` of a type implementing `overlay::Overlay<Message, cosmic::Theme, cosmic::Renderer>`. Its `layout(renderer, bounds)` gets the whole window's size and places its node with `layout::Node::new(size).move_to(point)`, in window coordinates: add `translation` to the widget's own positions. Its `update` sees events before the widgets under it; `shell.capture_event()` keeps a click on it from reaching them. Text is drawn with `renderer.fill_text(text::Text { .., ellipsize: text::Ellipsize::End(text::EllipsizeHeightLimit::Lines(1)) }, point, color, clip)`, where `point` is the corner the alignments name (`align_x: Right` puts the text's right edge at `point.x`). Theme colours for a popup: `bg_component_color()`, `on_bg_component_color()`, `bg_divider()`. Checked 2026-12-13 in `runtime/src/user_interface.rs` and the renderers' `text.rs`.
- **Drag and drop:** `widget::dnd_destination::dnd_destination_for_data(child, |data: Option<T>, action| ..)` wraps a widget as a drop target for a type implementing `cosmic::iced::clipboard::mime::AllowedMimeTypes` (its MIME types, and `TryFrom<(Vec<u8>, String)>` to parse the bytes). It asks for **Move** by default, and a file manager honouring Move deletes the original file after the drop, so a target for notes sets `.action(DndAction::Copy).preferred_action(DndAction::Copy)` (`cosmic::iced::clipboard::dnd::DndAction`). `widget::dnd_source` starts drags. The navigation bar's own drag (`enable_tab_drag`) is not exposed by `nav_bar` and carries a placeholder byte, so it cannot say which entry was dragged; `Application::nav_bar()` can be overridden to draw the bar's list with other widgets. Pothi's build has libcosmic's `wayland` feature, through which the window backend starts and receives drags (`iced/winit/src/clipboard.rs`, then smithay-clipboard). Checked in source 2026-12-13.
- **Drops never finish on Hyprland** (0.57.2; found 2026-12-13 from a traced drag and the sources, D45). Hyprland sends a drag's action once, before the drag enters any window, and ignores `set_actions`; smithay-client-toolkit 0.20 drops an action sent before `enter`; so smithay-clipboard sees no action, and at the drop it skips reading the data and never sends `finish`. Hyprland then waits forever: the source app and the destination freeze, and apps the drag crossed may ignore clicks until restarted. `set_action` can't rescue it (smithay-clipboard forgets the dragged type at the `leave` that follows the drop at once), and `peek_dnd` reads without finishing. Any drag through `dnd_source` or `dnd_destination` is affected, within one app too. Stopping the destination app releases the drag.
- `Widget::layout` gets `&mut Tree`, so shaping and caches belong there; `draw` gets `&Tree` only. `update` can mutate state but layout reruns only after a message or `shell.invalidate_layout()`.
- IME: answer `Event::Window(RedrawRequested)` with `shell.request_input_method(InputMethod::Enabled { cursor, purpose, preedit })`; the toolkit draws the preedit itself. Handle `input_method::Event::{Opened, Preedit, Commit, Closed}`.
- `cosmic::Element<'a, Message>` is `iced::Element<'a, Message, cosmic::Theme, cosmic::Renderer>`; implement `Widget<Message, cosmic::Theme, cosmic::Renderer>`.
