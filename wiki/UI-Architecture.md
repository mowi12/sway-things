# UI Architecture

> Part of the [architecture](Architecture.md). How the GTK app is built: the window, pages built from the registry, the
> custom pages, and translations. The behavior it implements is in the [UX Concept](UX-Concept.md).

- Plain **gtk4-rs**. No libadwaita, because the app has components of its own. No Relm4, because standard rows are
  generated from the registry anyway, and custom widgets need plain gtk-rs.
- `GtkApplication` with app_id **`io.github.mowi12.SwayThings`**, unique on the session bus: starting
  `sway-things-gui [<link>]` again hands the command line to the running instance (`HANDLES_COMMAND_LINE`), which opens
  the [deep link](Settings-Registry.md#settings-registry) and presents its window. An unknown link goes to the caller's
  stderr with exit status 2 and changes nothing. The action `app.open` (a string, empty to only present the window)
  opens a link too, also through `gapplication action io.github.mowi12.SwayThings open "'keyboard'"`. A link that comes
  while the window loads is opened once it is there. `Window::open_link` opens the page and, for a setting, points to
  its row: its group expanded, scrolled into view, its control focused, and tinted with the accent for 1.5 s before it
  fades (at once without animations). A row that isn't shown, like one of an input type without devices, leaves just the
  page open. Without a session bus every start runs on its own.
- **Rows from the registry:** a `SettingRow` per setting, with title, subtitle, the config line in monospace below the
  subtitle while `app.show_directives` is on (off by default; every row follows a switch at once), where a value from
  the user's config comes from, an error under the title when a change failed, and the control for its value type: a
  switch (on/off), a slider over the setting's slider range with the value on its handle, in which every value the
  setting accepts can be typed (whole and decimal numbers; a range with more than 10 000 steps gets a number field), a
  drop-down (choice), a color button (color) and an entry, applied on Enter or when it loses the focus (text). A text
  setting with known values (`SettingRow::with_choices`, the keyboard models) gets a drop-down with search instead,
  which shows a value typed by hand at its end. A list gets a row without a control, and its page shows its own widget
  below the row, which follows the row's device (`connect_device_changed`) and changes the value through it
  (`SettingRow::change`), so refusals show at the row. A locked setting is insensitive, with the reason as tooltip and
  accessible description.
- **Pages from the registry:** `PageView::for_settings(model, page)` builds a page from the registry: a title and a card
  of rows per section, and the generated files the page writes to at the bottom. Every page with settings is built this
  way; custom pages can mix these rows with their own widgets.
- **Page parts** (`crates/gui/src/widgets/page_view/parts.rs`): what a page adds to its rows, in one place, so
  `PageView::for_settings` names no page: the parts above the rows (About's system details and generated files, the list
  of bindings on Keyboard Shortcuts, the notes of Apps Look & Feel and Accessibility, the Displays arrangement, Do Not
  Disturb on Notifications), below them (the test area, the workspace map, the note above the default apps and the list
  of what starts at login on Apps & Autostart, the _On Other Pages_ section of `Page::links` (`widgets/links.rs`), a row
  per setting that opens it through `open_link`; on Notifications, the sections of mako and swaync follow the daemon the
  page is about), the choices of a row and what it follows (a Keyboard Shortcuts or Apps & Autostart setting may have no
  row), and the widgets below a row (the Keyboard page's layouts and options, what a media key switch replaces, what
  keeps the terminal's and launcher's keys from the choice, the notes of Screenshots & Clipboard, the lists of swaync's
  widgets and buttons, the Bar page's parts), and the generated files a page writes to besides those of its directives.
  About's sections are `page_view/about.rs` (with the System Details dialog in `page_view/system_details.rs`) and
  `page_view/checkup.rs` (the Checkup: it runs `Checkup::for_user` with the model's state, include status and validator,
  writes through the model's queue like every other change, and runs again once the queue is done after a fix or a
  reload asked for there) and `page_view/backup.rs` (Backup & Restore with the history dialog; a restore or an import
  goes to the model as one change behind the safety net), the per-device sections `page_view/device_group.rs`.
- **Grouped rows:** the members of a `SettingGroup` go below a `GroupRow` in their section's list: the group's title, a
  summary of the members' values (a swatch per color, else the values joined), the shared config line once while
  `app.show_directives` is on, and a chevron. It is a button, so a click, `Enter` or `Space` unfolds the members below
  it in the same item of the list (`Unfold`), and its accessible state says whether they show. The members'
  `SettingRow`s are indented and never show the config line (`SettingRow::set_grouped`). `PageView::row` counts a member
  of a folded group as shown, and `PageView::point_to` unfolds the group at once before it points to the member.
- **Indicators** (`SettingRow`): for a stored value of its own, a reset button (`Model::reset`; a risky setting through
  `Applier::try_risky_reset`) and a toggle for the host overlay (`Model::move_to`). A conflict comes from
  `conflict::Report` (`Model::report`) while the value is stored: the line that wins over it (`overriding`), else the
  last one it made dead (`overridden`), shown as a badge and a ⋮ `MenuButton` whose popover has the line and _Let my
  config win_ (`Applier::let_config_win`), _Open Config in Editor_ (see [Editor](Reading-Sway.md#editor)) and _Copy
  line_. What the compositor lacks is a badge too, and so is "Applies after reload" for a setting sway only reads from
  its config. The page header's _Reset Page_ (`page_view/reset.rs`: `Model::page_reset`, `Model::reset_page`) resets
  every stored value of the page except those of risky settings, and `Model::undo_page_reset` puts them back. A page
  with a body of its own (Wallpaper) adds it with `PageView::add_page_reset`.
- **Per-device sections:** each run of sections of one input type starts with a `DeviceSelector` row (all devices of the
  type, or one of `Model::devices`), which points the rows of those sections at a device with `SettingRow::set_device`.
  A row for one device without its own value notes that it is the type's value. While the devices are known and none of
  the type is listed (connected or with stored values) and nothing is stored for the type, the run shows its first
  section with a hint instead of the lists. The Mouse & Touchpad page ends with a `TestArea` (a pad that names the last
  click, a strip to scroll).
- **Per-output sections:** a run of sections of per-output settings that don't set a display up starts with the same
  selector for the outputs (`DeviceSelector::of(Instances::Outputs)`: all displays, or one of `Model::outputs` by its
  identifier, shown by name and model), and a row for one output notes that it uses the value of all displays. The
  Displays page picks its output on the arrangement instead. The value for all displays applies to screens plugged in
  later, so these sections never give way to a hint. The pages that need more than rows from the registry and page parts
  are built as described in [Custom Pages](UI-Custom-Pages.md).

## Model, widgets and concurrency

- **Model** (`crates/gui/src/model.rs`; its queue of operations in `model/queue.rs`, the watchers in `model/watch.rs`,
  what it sees of kanshi in `model/kanshi.rs`, the displays' part in `model/displays.rs`): owns the core's `Applier`,
  the include status and the watchers of the user's config and the settings files. In a session it also runs a
  `DeviceWatch`, an `OutputWatch` and a `live::ReloadWatch`, each connecting to the applier's socket itself
  (`Applier::socket`; the model holds no sway client), and lists the devices with stored values after every change
  (`Devices::set_stored`); without one only those are listed, and `devices_known` is false. Rows read from a copy of the
  state, so they never wait for a change in progress. A change is queued and sent one at a time; a setting that changes
  again before its turn sends only its newest value (a slider being dragged). The queue holds `Op`s: the changes of
  settings and the safety net's Keep and Revert directly, the operations of the displays as `Op::Displays(DisplaysOp)`
  (a mirror, the fixed placement, following kanshi's combination, moving along with a trial, healing a picture) and
  those of the session as `Op::Session(SessionOp)` (loading the settings files, reloading sway, overwriting a generated
  file, a command, the bar); the queue hands each group to its own function, which reaches the core's stateful parts
  through `Applier::sessions_mut`. After each operation the keys whose stored value changed are gathered, and once the
  settings stood still for 0.8 s, `Op::AfterChange` runs their follow-ups (`Applier::after_change`; once for every
  setting when the model loads, not in tests); the model hands each `Done` to the pages with `followed`
  (`Model::connect_followed`: the night light's problem, the wallpaper timers' error). The pages that show the displays
  (Displays, Workspaces, the pictures of Wallpaper) reach the displays' part through a `DisplaysController`
  (`Model::displays`, a handle on the model): what is read of the displays besides their settings (the pictures, the
  placement of the workspaces, whether they were arranged here, what the model saw of kanshi and who sets up the
  displays) and the operations that queue a `DisplaysOp`. A row asks the model itself only whether kanshi sets up its
  setting (`Model::kanshi_sets_up`). The files are saved `SAVE_DELAY` after the last change. The model reports `changed`
  (rows read again; a row with a newer value on its way keeps it), `failed` (per setting) and `problem` (shown in a
  banner above the page: a generated file sway rejected or that was changed outside). What changed is gathered
  (`model/changed.rs`) and said once the main loop is idle, before the next frame, so a burst of changes costs one
  re-read: the stored settings that differ after an operation (value or file), or everything when anything else changed
  (the user's config, the devices and outputs, the change that waits, the changes that wait for a reload, the remembered
  displays, a look at kanshi; `Model::emit_changed`). A `SettingRow` or `GroupRow` follows `changed` with
  `Model::connect_changed_reading` and reads again only when one of the settings its view reads changed
  (`SettingView::reads`, plus whether the lines of the sway config are shown); every other subscriber
  (`Model::connect_changed`) on each `changed`. In a debug build with `SWAY_THINGS_MEASURE_CHANGED` set, each `changed`
  writes to stderr how many callbacks it ran and how long they took (`sway-things-gui: changed: N callbacks, M µs`),
  then up to five of its slowest callbacks with the place they subscribed
  (`sway-things-gui: changed: callback <file>:<line>:<column>, M µs`, from `#[track_caller]` on both `connect_changed`
  functions and on the helpers that subscribe for a part, `widgets::rows::follow` and the Bar page's `follow` and
  `follow_present`; `model/measure.rs`). A page times steps of its own work with `measure::part`
  (`sway-things-gui: changed: part <name>, M µs`, inside an emission before its lines); the Wallpaper page does so for
  the stages of its refresh and of the line of what the edited output shows, the Bar page for the stylesheets, the
  current look and the small bars of the looks and for the stylesheets and the items of the preview, and `theme.rs` for
  loading the stylesheet of the look. Every step whose name ends in `load` loads a stylesheet, so the emissions that
  restyle the whole window can be told from the rest. In every build, `SWAY_THINGS_LOG_STALLS=<ms>` (50 if the value
  isn't a number) starts a timer of high priority that ticks every 5 ms; a tick that comes that much later writes to
  stderr how long the main context was blocked and which operation of the model's queue was in progress
  (`sway-things-gui: main context blocked for M ms at T s, while Persist was in progress`; `stalls.rs`). An operation
  that awaits work elsewhere is named too, so the name is a hint, not the cause. Until the main window painted its first
  frame, the line ends in `before the window's first frame` instead: GTK builds, lays out and draws the whole window
  then. Each line also counts the major page faults of the main thread meanwhile (`, N pages read from disk`, from
  `/proc/thread-self/stat`): pages of the program, a library or a font that had to come from disk or swap. What blocked
  is logged too: building the window or a page that took that long (`sway-things-gui: building the page bar took M ms`,
  `stalls::part`), each phase of a frame of the main window that did
  (`sway-things-gui: frame: layout (measuring and allocating) took M ms`; also `updating animations`,
  `drawing and rendering` and `after painting`, each timed up to a handler connected after all others), and when the
  first frame was painted. Unset, nothing ticks.
- **Disk access off the main context:** a read can wait as long as the disk is busy; in a measurement with large files
  being written, reads of a few kilobytes took 150–450 ms. The pages read what they show in `gio::spawn_blocking`. The
  window reads the installed apps, the themes, the keyboard layouts and the package manager of the system
  (`packages::Manager::detect`, which reads the os-release file once and keeps the answer) before it is built, so the
  pages find them without reading. An icon given as an image file by a desktop entry is read in `gio::spawn_blocking`
  and kept for the session (`widgets/icon_file.rs`), with a generic icon until then. What stays on the main context is
  GTK's own: it reads icons and fonts as it lays out and draws, the fonts through memory maps, so under such a load the
  window can still wait for the disk when it shows something for the first time. A debug build adds its own code to
  that: it is more than ten times the size of a release build.
- **Welcome screen and banners:** while the include status isn't active, the window shows `Welcome` in the content pane
  instead of the page: the core's explanation of the status (`IncludeStatus::explanation`, without the line), the line
  with a copy button, a button that opens the config in the user's editor (`editor::open`, see
  [Editor](Reading-Sway.md#editor); the default application only when no editor is found) and a spinner while it waits.
  _Look around first_ or opening a page leaves it for the pages, with a banner above them that leads back. The window
  follows the model's `changed` signal, so the welcome screen and the banner go away as soon as the watcher finds the
  line. Once active, a banner tells how many of the user's lines come after the include, until dismissed. The messages
  above the page are in `widgets/banners.rs`, the notes with _Undo_ over its bottom in `widgets/note.rs`: each
  `PageView` has one place for them (`NotePlace`).
- Custom pages are GObject subclasses.
- **Components:** every building block is a widget in `crates/gui/src/widgets/`, a GObject subclass written in Rust (no
  `.ui` files) with its own CSS node name (`st-page`, `st-page-header`, …). The shell is made of them: `Sidebar`
  (`st-shell`) fills the library's `Sidebar` with the pages of `Page::ALL`, the search and what is beside them: the
  banners and the library's `Scene`, which shows one page and lets the next one fade in. Below `NARROW_WIDTH` in
  `window.rs`, or the width both need, the library's sidebar leaves only its icons. Per page there is a `PageView`
  (header, body, scrolled, at most 760 px wide through `Clamp`); a page without settings that isn't built yet shows a
  `Placeholder`.
- **Pages out of sight cost nothing:** a page is built when it is first opened and kept, but only the page shown is in
  the window. The others are parked outside it (`window.rs`, `open_page`) and come back as they were left: GTK restyles
  and measures every widget in a window again when the text size, the theme or a stylesheet for the whole display
  changes, the hidden children of a stack too, which took most of a second with every page built. A parked page also
  skips `changed`: what subscribes while the window builds a page (`Model::building`), or inside one of its callbacks,
  belongs to that page, and its callbacks don't run while another page is shown. The page is noted as stale, and when it
  is shown again (`Model::showing`), only its callbacks run, once, as for a change of anything. What isn't built for a
  page (the window, the sidebar, dialogs, a page built outside a window) follows every `changed`.
- **Stylesheets:** the look's own, with its tokens and components, comes from `crates/ui`. What only the app's pages
  have is in `crates/gui/src/style.css`, with every color from a token (`var(--st-…)`). GTK lets a later layer win over
  a more specific rule, so the layers have an order (`style.rs`): the look above the user's `gtk.css`, the pages above
  the look (`PAGES`), then the bar's previews (`PREVIEWS`), which look like Waybar, and the user's own bar styles in
  them (`USERS_BAR`). The foundations, the shared components and their helpers, and the construction kits of dialogs,
  item rows, cards and display stages are in [UI Components](UI-Components.md). The [Component Gallery](UI-Gallery.md)
  shows those of `crates/ui`.
- The icons of the sidebar's groups and those the themes don't have (the globe, code brackets and bug of the project
  links) are Lucide's, as symbolic SVGs in `crates/gui/resources/` that GTK recolors with the text color. `build.rs`
  compiles them into a GResource bundle in the binary, which `icons::register` adds to the icon theme at startup, so
  nothing extra is installed. The gallery reads the same files.
- **Theming** (`crates/gui/src/theme.rs`): the accent is the `windows.focused.child_border` value a row shows (stored,
  else the user's config line, else sway's `#285577`), or the look's own blue with `app.accent_source = "theme"`. The
  accent, dark or light and more contrast are the wishes (`tokens::Wishes`) that the library computes every color from.
  Fills get the exact accent with black or white text, whichever contrasts more; where it is drawn on a background it is
  shifted in lightness until it reaches 4.5:1 there. The stylesheet is rebuilt when a wish changes. The app sets GTK's
  theme to its built-in one, so the parts without a style of their own look the same everywhere, and a base rule of the
  library takes away what the user's `gtk.css` paints. The fonts still come through. GTK 4.20 and newer tell whether the
  desktop wants dark and more contrast; before 4.20 the app reads `color-scheme` and `contrast` of
  `org.freedesktop.appearance` from the XDG Settings portal through the core's `environment::portals::appearance` (zbus)
  and follows their changes. The WCAG math (luminance, contrast ratio, text on a fill, a color made readable on a
  background) lives in `crates/core/src/theme.rs`, shared with the GUI's contrast check.
- **No page reaches for the window**: a widget never downcasts `root()` to the window. What a page needs comes with its
  constructor (the model, the `Services`), and what it asks of the window goes through the window's actions:
  `win.show-generated` (`widgets::show_generated`) and `win.open-link` (`widgets::open_link`). So the widgets depend on
  no window, and the architecture test sees no cycle between them. Helpers several building blocks share live in a unit
  of their own below them: `widgets::values` (a value in words, the installed themes the Cursor and Look pages offer),
  `widgets::rows` (a row of a page's own that looks like a setting row, following the model and a row's device).
- **Concurrency**: one event loop. Futures run on the GTK main context (`glib::spawn_future_local`); I/O uses
  executor-agnostic, async-io based crates (zbus, async-process, and our own IPC wire format on async-io); the CLI uses
  `async_io::block_on`. No tokio. `crates/core` must not depend on a specific executor. This way the UI updates directly
  in futures without bridging threads, the dependency tree stays small, and a CLI started as a hook comes up fast.
  Blocking work (a directory listing, a read of the user's sway config, a synchronous process, a lock that waits) never
  runs on the main context: the GUI calls it inside `gio::spawn_blocking` and hands the result back
  (`glib::spawn_future_local`, the widget held weakly). A list that follows the model this way counts its reads and
  shows only the newest. Inside a core `async fn`, a directory listing runs on `blocking::unblock` and a program through
  `async_process`. A core function that blocks says so in a `# Blocking` section of its docs; the
  [architecture test](Testing.md#architecture-tests) checks both.

## Internationalization

gettext from day one. Source strings (msgids) are American English; en_GB and other languages are translations.

- **Marking**: a translatable string is a `Msg` (`crates/core/src/i18n/`), written as `msg!("…")`, which works in
  constants too. The registry's builder methods (`title`, `subtitle`, `section`, `group`, `keywords`, `placeholder`) and
  `Choice::new` take `Msg`, so an unmarked literal doesn't compile. Registry titles, subtitles, sections, group titles,
  keywords, placeholders and choice labels, page and sidebar group titles and descriptions, the headings of the doctor's
  report and its findings, the core's errors, the explanation of the include line, the labels and values of the system
  details, the reasons a row is locked (with the titles and choice labels in them) and the messages of the command line
  (`error:` and `warning:` too) are marked; the GUI's texts are marked too. The command line and the GUI show the core's
  messages and errors with `translated()`. Texts from other programs (sway's errors, the messages of BlueZ and
  NetworkManager, the names the sound server gives its devices, the system's I/O errors) stay as they are. The block of
  system details that About copies for a bug report stays English, for the maintainers who read it. The command line's
  `--help` texts stay English: the man pages and completions are generated from them, and clap's own words (`Usage:`,
  `Options:`, its errors) can't be translated, so a translated help would mix two languages. `--json` output and its ids
  stay English too. A `// TRANSLATORS:` comment above a string becomes a note in the template. Ids derived from a
  string, like the section ids in `ui.toml`, use the English msgid, never the translation.
- **Template**: `scripts/update-pot.sh` extracts the marked strings with `xgettext` (0.24 or newer, the first version
  that reads Rust) into `po/sway-things.pot`, with file names but no line numbers, so the template only changes when the
  strings do. `scripts/check-pot.sh` fails while the template is out of date, and a core test
  (`crates/core/tests/pot.rs`) fails when a string of the registry or the doctor is missing from it. CI runs the check
  in an Arch Linux container, because Debian 13 and Ubuntu 24.04 ship older gettext versions.
- **Desktop entry and metainfo**: their translatable fields (name, generic name, comment, keywords, summary and
  description) go into the same template: `scripts/update-pot.sh` extracts them from `data/*.desktop.in` and
  `data/*.metainfo.xml.in` in a second `xgettext` run. At build time, `msgfmt --desktop` and `msgfmt --xml` merge the
  translations of the languages in `po/LINGUAS` into the installed files.
- **Lookup**: each binary calls `i18n::init()` at startup. It reads the catalogs (`.mo` files) of the text domain
  `sway-things` with a small reader of its own, in pure Rust: no C library, no `setlocale`, no global state outside the
  one catalog set. The catalogs are `<dir>/<language>/LC_MESSAGES/sway-things.mo`, where `<dir>` is
  `$SWAY_THINGS_LOCALEDIR`, else the directory the build set in the same variable, else `/usr/share/locale`. The
  languages are picked as gettext picks them: the list in `LANGUAGE`, else `LC_ALL`, `LC_MESSAGES` or `LANG`; nothing is
  translated in the C locale (also `C.UTF-8`). `de_AT.UTF-8` is tried as `de_AT.UTF-8`, `de_AT`, `de.UTF-8` and `de`,
  and a string missing from the first language's catalog is looked up in the next.
- **Names of the XKB rules**: the models, layouts, variants and options the Keyboard page shows come from
  xkeyboard-config, which translates them in catalogs of its own (text domain `xkeyboard-config`, in
  `/usr/share/locale`; xkb-data on Debian and Ubuntu, xkeyboard-config-lang on openSUSE). `init` loads them for the same
  languages, and `Item::shown` gives a name in the user's language, `Item::label` the English one. Search matches both;
  without the package's translations the names stay English.
- **Messages of the core**: a message the core makes for people and scripts alike (a finding of the doctor, why a row is
  locked, an error) is an `i18n::Text`: the marked `Msg` (or `MsgPlural` and its count) with its values, each data shown
  as it is (a file name, a number) or a `Text` or `Msg` of its own, translated with it (a setting's title, the error
  that caused this one). `text.english()` gives the English text for logs and `--json`, `text.translated()` the text in
  the user's language for display, and `Text::data` holds text that is never translated (a line of the user's config,
  what another program said). An error has `fn text(&self) -> Text`, and its `Display` is the English text.
- **Plural forms**: a message about a count is a `MsgPlural`, written as
  `msg_plural!("{count} problem", "{count} problems")` and extracted with its plural (`msgid_plural`).
  `i18n::ntr(msg, n)` and `i18n::ntrf(msg, n, args)` pick the form for `n` by the rule of the catalog it comes from: the
  C expression of the header's `Plural-Forms` line, which the reader parses itself (gettext's operators and precedence,
  unsigned numbers, at most 1024 bytes and 32 levels deep). A catalog without a readable rule uses English's `n != 1`; a
  division by zero or an index past the forms gives the first form, as in gettext, and a translation without the form
  that is picked falls back to the next language, then to English (the singular for 1, else the plural). The count isn't
  filled in by itself: it is a placeholder like any other.
- **Showing**: `i18n::tr(msg)` gives the translation, or the English source string if there is none or `init` wasn't
  called, so tests stay in English without setup. A message with values in it names them (`{count} problems`), since
  `format!` needs a literal: `i18n::trf(msg, &[("count", &n)])` looks it up and fills them in, in one pass, so a value
  is never read for placeholders itself; `{{` and `}}` are literal braces, and a placeholder without a value stays as it
  is, so a faulty translation can't fail. Translators can move the placeholders. Search indexes both:
  `SearchIndex::new(registry, tr)` matches the translated and the English texts.
- **Pseudo-locale**: `i18n::pseudo::catalog` (core feature `test-support`) turns the template into a catalog in which
  every translation is its msgid with each ASCII letter swapped for an accented one, between `⟦` and `⟧`; placeholders,
  markup tags and entities stay. In it, a plain ASCII word in what is shown didn't go through a catalog, unless it is
  data. `crates/cli/tests/binary.rs` runs the commands that write nothing in that locale and fails on any English word
  that isn't data (what the user typed, the lines of the config, values, paths and versions from the `--json` output but
  not the texts of findings, names of programs, commands, the system's I/O errors). Another test there checks that
  `--json` keeps its English ids. `crates/gui/tests/gui_pseudo.rs` (needs a display; scripts/check-integration.sh runs
  it) opens every page, the welcome screen, the read-only banner and Sound, Bluetooth and Network against their
  stand-ins in that locale and fails on an English word in the labels, buttons, tooltips, placeholders and drop-down
  items of visible widgets, unless it is data (values, device and network names, the names of the XKB rules, paths,
  links, monospace lines of sway config); accessible labels can't be read back from GTK. `crates/core/tests/pot.rs`
  checks that every string marked in the sources is in the template, since xgettext skips some, such as those in the
  attributes of `glib::clone!`. `crates/core/tests/translated.rs` renders nested errors and the reasons a row is locked
  in that locale: every part is translated, so every part is marked and in the template, and the English text stays for
  logs.
