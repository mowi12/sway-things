# Architecture

> The facts about sway, SwayFX and the companion tools this design relies on, with their sources, are in the
> [Sway Reference](Sway-Reference.md).

This page is the overview: the crates and their modules, the settings registry, the state files, the generated files,
version gating, the security model and the platform floor. The topics have pages of their own:

| Page | What it covers |
| --- | --- |
| [Applying Settings](Applying-Settings.md) | The data flow of a change, the safety net, apply modes, the typed sway command builders |
| [Reading Sway](Reading-Sway.md) | IPC, input devices, themes, XKB rules, the config parser, include and conflict detection, the editor |
| [Outputs](Outputs.md) | Displays: the output list, display profiles with kanshi, workspace placement, mirroring, arranging |
| [Backends](Backends.md) | BlueZ, NetworkManager, the sound server, GSettings, and the planned backends |
| [Command Line](Command-Line.md) | The commands, the doctor, the hooks instead of a daemon |
| [UI Architecture](UI-Architecture.md) | The GTK app: rows and pages from the registry, the custom pages, the model, translations |
| [Testing](Testing.md) | Which tests exist and where they run |
| [Packaging](Packaging.md) | Tarball, RPM and Debian packages, OBS, the install script, the AUR |
| [Website](Website.md) | sway-things.org, built from the README |

## Overview

```mermaid
flowchart LR
    subgraph app[Sway Things]
        GUI["sway-things-gui<br/>(gtk4-rs)"]
        CLI["sway-things<br/>(CLI, hooks)"]
        subgraph core[crates/core]
            REG["Settings registry"]
            ST["State<br/>settings.toml + host overlay"]
            GEN["Generators"]
            PAR["Sway config parser<br/>+ conflict detection"]
            BE["Backends<br/>kanshi, BlueZ, NetworkManager, sound"]
        end
    end

    GUI --> core
    CLI --> core
    ST --> GEN
    GEN -->|"own files only"| FILES[("Generated files<br/>~/.config/sway/sway-things/*.conf<br/>~/.config/sway-things/...")]
    core -->|"IPC: run, get_*, subscribe"| SWAY["sway / SwayFX"]
    PAR -->|"read only"| USERCFG[("User's hand-written<br/>sway config")]
    BE -->|"D-Bus, polkit"| SYS["NetworkManager, BlueZ, timedated, localed"]
    BE -->|"PulseAudio protocol"| SOUND["pipewire-pulse or PulseAudio"]
    BE -->|"IPP over its socket"| CUPS["CUPS<br/>(cups-pk-helper, Avahi on D-Bus)"]
    BE -->|"reload signals / ctl tools"| TOOLS["kanshi"]
    SWAY -->|include| FILES
```

The core idea: **apply live over IPC, persist to our own state file, generate our own include files, and only ever read
the user's files.**

The diagram shows what is built. The pages still to come add services and tools the same way (logind over D-Bus; waybar,
swayidle, swaync and mako through their files); their plans are in the [Feature Catalog](Feature-Catalog.md) and below
under _planned_.

## Cargo workspace

| Crate | Binary | Depends on GTK | Responsibility |
| --- | --- | --- | --- |
| `crates/core` | – | no | Settings registry, state (load, merge, save, history), generators, sway config parser, conflict detection, IPC client, backends, typed sway command builders |
| `crates/cli` | `sway-things` | no | The command line: settings (`get`, `set`, `reset`), `open`, `doctor`, `show-generated`, the hooks the generated config runs, and the commands of the pages that need no window ([Command Line](Command-Line.md)) |
| `crates/gui` | `sway-things-gui` | yes | GTK4 application: shell, sidebar, search, rows built from the registry, custom pages |
| `crates/cli-docs` | – (dev only) | no | Writes the man pages and shell completions in `data/` from the clap definitions of the CLI and of the app's one argument |
| `crates/architecture` | – (dev only) | no | The architecture tests: parses the sources of `core`, `cli` and `gui` and checks the [layers](#layers-of-the-core) and cycles of their module graph ([Testing](Testing.md#architecture-tests)) |

All crates share the package metadata and lints of the root `Cargo.toml`: edition 2024, MSRV 1.85, `unsafe_code`
forbidden, clippy pedantic, and no `unwrap`, `expect`, `panic!`, `todo!` or `dbg!` outside tests. The core also denies
`println!` and requires docs for its public API.

`crates/cli-docs` and `crates/architecture` are no default members (`default-members` in the root `Cargo.toml`): a plain
`cargo build` and the distro builds compile only the three shipped crates, never `clap_mangen`, `clap_complete`, `roff`
or `syn`. `--workspace` includes them, so their tests and clippy run with the others.

The CLI deliberately has no GTK dependency, so hooks that run at login or on hotplug start fast and stay small.
`sway-things` with no arguments, or `sway-things open [<link>]`, starts or activates the GUI.

### Module map

Each module starts with a doc comment that says what it is for; this map is where to start reading.

| Crate | Module | What it is |
| --- | --- | --- |
| core | `registry` | every setting, defined once ([Settings registry](#settings-registry)) |
| core | `paths`, `state`, `ui_state`, `watch`, `atomic`, `best_effort` | where Sway Things keeps its files and the XDG directories of the session (`paths::Dirs`), the settings files, the window state, the file watcher, atomic writes, steps whose failure is noted for the caller instead of stopping the whole ([State](#state)) |
| core | `push`, `child`, `channel` | building a `String` with `push!`/`pushln!`, ending and reaping child processes, handing a value to a channel whose receiver may be gone ([Results that may fail](#results-that-may-fail)) |
| core | `participant` | the seam between the features and what applies, generates and checks every setting: each feature that adds more than its registry lines is a participant ([Participants](#participants)) |
| core | `generate`, `manifest`, `command`, `version` | the generated sway files and the record of every generated file, the typed sway commands, version gating ([Generated files](#generated-files-and-the-file-rule), [command builders](Applying-Settings.md#sway-command-builders)) |
| core | `apply`, `view`, `live` | changing a setting end to end, what a row shows, and what a stateful part may use of the applier for one call with the changes that wait ([Applying Settings](Applying-Settings.md)) |
| core | `ipc`, `devices`, `sway_config`, `include`, `conflict`, `xkb`, `cursor`, `look`, `editor` | reading sway and the user's config ([Reading Sway](Reading-Sway.md)) |
| core | `sway_outputs`, `outputs` | the outputs as sway reports them; displays, kanshi, workspace placement, mirroring ([Outputs](Outputs.md)) |
| core | `bindings`, `swayosd` | every key binding of the config and of Sway Things, the bindings the Keyboard Shortcuts page writes, and how a change of them is sent; whether SwayOSD, which the media keys can show, is installed and its server runs ([Key bindings](Reading-Sway.md#key-bindings)) |
| core | `brightness`, `night_light`, `packages` | the backlights through logind, the external monitors through ddcutil, the night light's tools and their location from the time zone, and the install command of the distribution for a missing program ([Backends](Backends-Session-Tools.md#brightness-and-night-light)) |
| core | `capture` | screenshots, the clipboard history and screen recording: the keys of Screenshots & Clipboard, the tools they run, notifications ([Backends](Backends-Session-Tools.md#screenshots-clipboard-and-recording)) |
| core | `session` | what the commands, hooks and the app share in a sway session: `process` finds the processes Sway Things started in `/proc` again, `lock` keeps two of them from doing one thing at once ([Backends](Backends-Session-Tools.md#screenshots-clipboard-and-recording)) |
| core | `power` | the power profile through power-profiles-daemon and the computer's batteries with their charge limit through UPower ([Power](Backends-Services.md#power)); `power::idle`: swayidle started by its hook with the idle settings, and what swayidle runs (swaylock, the screens over IPC, logind's suspend on one power source); `power::lock_screen`: swaylock's config of the lock screen's look ([Idle and lock](Backends-Session-Tools.md#idle-and-lock)) |
| core | `bluetooth`, `network`, `sound`, `printers`, `scanners`, `region`, `notifications`, `gsettings`, `delegate`, `dbus` | the services and tools besides sway (the notification daemons: [Notifications](Backends-Session-Tools.md#notifications); `bluetooth::battery`: whether Bluetooth devices charge, from UPower or the kernel), `scanners`: SANE's scanimage, what is missing for scanners, and a PDF writer; `region`: systemd-timedated, the time zones from tzdata, geoclue, the installed locales and systemd-localed; and the D-Bus helpers BlueZ, NetworkManager and the printers share ([Backends](Backends.md)) |
| core | `environment` | Sway Things' environment.d file, collected from the settings that declare variables, and whether the session read it; `syntax` reads and expands environment.d's syntax, `files` every environment.d file in systemd's order ([Environment](Backends-Desktop-Integration.md#environment)); `portals` checks the XDG desktop portals and makes Sway Things' portal configuration ([XDG desktop portals](Backends-Desktop-Integration.md#xdg-desktop-portals)) |
| core | `apps` | desktop entries, the installed apps, the apps with open windows (`apps::windows`, for the app picker), the terminal and launcher, the default apps, the autostart entries and their runners, and the files of other programs they need ([Apps and autostart](Backends-Desktop-Integration.md#apps-and-autostart)) |
| core | `wallpaper` | wallpapers set outside sway's `output … bg`, by an `exec` line of the user's config; the wallpaper keys are `registry::wallpaper` |
| core | `bar` | the bar: waybar's files, what starts and runs it, the import of the user's config, swaybar's lines ([Bar](Backends-Bar.md#bar)) |
| core | `doctor`, `system`, `os_release`, `systemd` | the checkup and the system details ([Doctor](Command-Line.md#doctor)), the distribution's os-release(5), asking the systemd user manager |
| core | `i18n`, `theme` | translations, colors and contrast ([Internationalization](UI-Architecture.md#internationalization)) |
| cli | `lib`, `main`, `change`, `hook`, `capture`, `notify`, `light`, `idle`, `power`, `wallpaper`, `backup`, `displays`, `doctor`, `output`, `stream`, `prompt`, `spinner` | the arguments and `run`; get, set, reset and show-generated; the hooks; screenshot, record and clipboard; `notifications` and the hooks of the notification daemon; `brightness`, `night-light` and its hook; `hook idle` and what swayidle runs; `power-profile`; `hook wallpaper` and `wallpaper next`; `history`, `export` and `import`; the displays a command names; the doctor's report, `get`'s output, stdout and stderr that keep their first write error, the safety-net prompt, the spinner ([Command Line](Command-Line.md)) |
| gui | `app`, `args`, `window`, `model` | the application, its argument, the main window, the settings behind it ([UI Architecture](UI-Architecture.md)) |
| gui | `widgets` | every building block and custom page, one module each |
| gui | `theme`, `style`, `icons`, `contrast`, `i18n`, `xkb`, `themes`, `apps`, `editor`, `cell`, `draw` | colors, the style sheet, bundled icons, the runtime contrast check, translations, the XKB names, the installed themes and apps (each read once at startup, off the main context), opening the editor, filling a widget's cells once in its constructor, ending a cairo drawing step |

### Layers of the core

Every top-level module of the core belongs to one layer. A module may use its own layer and the ones below it, never a
higher one, and no two top-level modules may depend on each other in a cycle; the architecture test enforces both
([Testing](Testing.md#architecture-tests)). The table is `CORE_LAYERS` in `crates/architecture/src/rules.rs`; a new
top-level module fails the test until it has a layer there and here.

| Layer | Core modules |
| --- | --- |
| 0 foundation | `i18n`, `atomic`, `delegate`, `dbus`, `systemd`, `version`, `watch`, `session`, `manifest`, `best_effort`, `push`, `child`, `channel`, `os_release` |
| 1 sway | `command`, `sway_config`, `ipc` |
| 2 registry | `registry` |
| 3 state | `paths`, `state`, `include`, `ui_state`, `devices`, `gsettings`, `conflict`, `live`, `sway_outputs` |
| 4 features | `apps`, `bar`, `bindings`, `bluetooth`, `brightness`, `capture`, `cursor`, `editor`, `environment`, `look`, `network`, `night_light`, `notifications`, `outputs`, `packages`, `power`, `printers`, `region`, `scanners`, `sound`, `swayosd`, `system`, `theme`, `wallpaper`, `xkb` |
| 5 assembly | `participant`, `generate`, `view` |
| 6 use cases | `apply`, `doctor` |

A layer is assigned per top-level module, its submodules included. Features may use each other as long as no cycle
forms. `apply` and `generate` reach a feature only through the [participants](#participants); `doctor` checks every
feature itself, one file per feature.

The front ends (`cli`, `gui`) don't use the sway layer or the participants, so what is sent to sway, read from it and
watched is decided in the core. Only the core holds a sway client: the applier, or a use case of the core that connects
by itself (the watches of the devices, outputs and reloads, the hooks of the displays, what a screenshot captures, the
notification click). The front ends reach the applier's session through its operations and those it lends
(`sessions_mut()`: the displays, the bar, the wallpaper, the keyboards, autostart), never through a client of their own.
They may use the values of the sway layer that talk to nothing and that pages show or the command line maps from (a
color, an input type, a display's mode, the types of a binding line, the user's config as read, the errors of values,
the compositor), listed in `FRONT_END_VALUES` in `crates/architecture/src/rules.rs` (`R3-front-ends`,
[Testing](Testing.md#architecture-tests)). A core function whose signature names any other item of the sway layer (a
`Client`, a `SwayCmd`, sway's IPC types) is no front-end API.

In `cli` and `gui`, cycles are allowed only inside one top-level module, and in the GUI only inside one `widgets::<x>`,
one per page or building block (`widgets::apps::autostart` and `widgets::apps::dialogs` may use each other;
`widgets::keyboard` and `widgets::xkb_options`, or `window` and `widgets`, may not). The violations of today are listed,
each with its repair, in `crates/architecture/baseline.toml`.

## Settings registry

Every setting is **defined once** in `crates/core/src/registry/`. Everything else derives from that definition:

| Derived from the registry | From |
| --- | --- |
| GUI rows (toggle, slider, dropdown, color, entry) | the value type; auto-built for standard settings, on the setting's page |
| Search index | title, subtitle, keywords and synonyms, group title, and the sway directive; pages by title and description |
| CLI keys | the key: `sway-things set input.touchpad.tap true` |
| TOML schema and validation | the key is the path in `settings.toml`; the value type has the range or the choices |
| Defaults and "Reset to default" | the default of the value type |
| Generator output | the render function builds the commands, the mapping names the generated file |
| Conflict detection | the sway directive and block context the setting maps to; the read function gives the value of a user's line |
| Version and fork gating | `min_sway(…)`, `swayfx_only(…)` |
| Dependencies | `depends_on("effects.blur", When::On)`: the row is locked with the reason ("Turn on Blur first") while the other setting's value in effect doesn't meet the condition (on, one of some choices, above a number) |
| Scope | global / per-host / per-device / per-output / per-collection / per-workspace / per-app (decides the host-overlay default); `host_by_default()` sends a per-device value for a whole type to the host overlay too, for values that name something of the machine (an output) |
| Unit | `unit(Unit::Seconds)`: shown after the value where it stands alone, as in a group's summary ("3 s", with a space as in the SI) |
| GSettings copy | `gsettings(INTERFACE, "cursor-theme")`: the value is copied there for the apps that read GSettings; a setting without a sway directive lives there only, see [GSettings](Backends-Desktop-Integration.md#gsettings) |
| Font | `font(Font::Monospace)`: the text is a Pango font description, picked with GTK's font dialog (only monospace families for `Font::Monospace`) |
| Apply mode | live, reload, tool-reload, re-login, risky (safety net) |
| Requirements | `requires_tools(&["swayidle"])` → "Requires swayidle" indicator plus install hints (no setting needs a tool yet) |

```rust
// crates/core/src/registry/input.rs
Setting::toggle("input.touchpad.tap", Page::MouseTouchpad, false)
    .section(msg!("Touchpad"))
    .title(msg!("Tap to click"))
    .subtitle(msg!("Tap the touchpad instead of pressing it. Unless set, the device decides"))
    .keywords(&[msg!("touchpad"), msg!("trackpad")])
    .scope(Scope::PerDevice(InputType::Touchpad))
    .sway(
        Directive::input("tap"),
        ConfigFile::Input,
        |ctx| Ok(vec![ctx.input()?.tap(ctx.bool("input.touchpad.tap")?)]),
        read_switch, // sway's parse_boolean(…, true)
    )
    .build()
```

- **Value types:** boolean, integer and decimal (each with a range), choice (ids with translatable labels), color, text
  and list of texts. `Setting::check` validates a `Value` against the type. What sway accepts inside a text or a list
  depends on the directive, so the command builders check that when the setting is rendered. A list can have empty
  items, so that it lines up with another list (`["", "nodeadkeys"]`: no variant for the first layout).
- **Defaults are sway's own:** the default is what sway, libinput or SwayFX does with nothing configured (tap off, no
  gaps, `client.focused` child border `#285577`). A setting that isn't stored therefore shows what is in effect without
  Sway Things, and a reset removes the key from the state. libinput defaults that depend on the device are the common
  ones.
- **Rendering:** `Registry::render(setting, values, device, target)` returns the `SwayCmd`s for one target. The render
  function reads values through a `Context`, which checks each stored value against its setting and falls back to the
  default. Over IPC a setting can need more commands than in the config: `windows.gaps.inner` renders `gaps inner 8` for
  both, and over IPC also `gaps inner all set 8` for the workspaces that are already open.
- **Dependencies:** a setting that only matters while another one is set (blur passes while blur is on, a border width
  for the styles with a border) names it with `depends_on`. `SettingView` locks the row with `Locked::Needs` and the
  reason while the value in effect of the other setting (stored, from the user's config or the default) doesn't meet the
  condition. Stored values are still generated. The other setting is on the same page and comes earlier.
- **Order in the generated file** is the order of the registry. sway checks some directives against values already in
  effect: `titlebar_border_thickness` comes before `titlebar_padding`, so any thickness up to sway's default vertical
  padding of 4 fits before the padding changes, and the padding then fits the thickness.
- **One setting per value:** a directive with several values is several settings. The five colors of `client.focused`
  are `windows.focused.border`, `….background`, `….text`, `….indicator` and `….child_border`. Settings with the same
  directive form a group (`Registry::group`) with one render function that reads all of them, so storing one color
  writes the whole line with the defaults of the others. An `input` option is a directive of its own per input type
  (`events` of keyboards and of touchpads), so a group also shares the scope. Each member of a group names the same
  `SettingGroup` (`.group("windows.focused", "Focused window")`): an id, unique and no setting's key, and a translatable
  title the app shows the group's row with. A setting alone in its group names none. The window color presets
  (`registry::windows::presets::PRESETS`) are values for these settings, not settings of their own: `Preset::values`
  gives every color of the window states and of the focused tab title, and `presets::in_use` names the preset whose
  colors are all in effect. The palettes are MIT-licensed; the file names their holders in its SPDX header and each
  palette's home in `Source`.
- **Per-device settings** have `Scope::PerDevice(<input type>)`. Without a selected device they render for the type
  (`input type:touchpad tap enabled`), with one for that device's identifier.
- **One at a time:** a setting built with `.one_at_a_time()` is only stored for one device or output, never for all of
  them (`StateError::OneAtATime`; such a value outside a device table is a problem of the file): an output's position
  for every output would stack them all on one spot, and a mode, a rotation or switching off for every output couldn't
  be tried and reverted safely. The Displays page offers only the scale for _All displays_.
- **Per-output settings** (the Displays and Wallpaper pages) have `Scope::PerOutput`. Without a selected output they
  render for every output (`output * scale 2`), with one for that output's identifier (make, model and serial; see
  [Outputs](Outputs.md)). `Setting::check_device` says whether a string can select a device or an output for a setting.
  Where sway decides by itself while nothing is set (the preferred mode, the position next to the other outputs, a scale
  for the pixel density), the default means "nothing set": an empty mode or position (`""`) and a scale that isn't
  stored render no command. sway has no command that hands such a value back to its own choice, so a reset of one takes
  effect after a reload of sway, live and through the safety net alike.
- **Per-workspace settings** (the gaps of one workspace on the Windows page) have `Scope::PerWorkspace` and render only
  for a workspace, by its name (`workspace "3: mail" gaps inner 4`; `Directive::workspace("gaps")` matches the user's
  `workspace <name> gaps …` lines, the name being every word before `gaps`, as sway joins them). Like a collection's,
  they have no value for every instance. Such a setting names the setting for every workspace it takes the place of
  (`SettingBuilder::overrides`) and the commands that bring an open workspace up to date
  (`SettingBuilder::open_instance`, see [Applying Settings](Applying-Settings.md)). Without a value of its own, a
  workspace renders the gaps of every workspace, so a reset sends those.
- **Per-app settings** (the opacity of one app's windows on the Windows page) have `Scope::PerApp` and render only for
  an app, by the `app_id` or `class` of its windows (`App`, see [Applying Settings](Applying-Settings.md)).
  `Directive::app("opacity")` matches the user's top-level `for_window <criteria> opacity …` lines whose criteria name
  one app: a single `app_id` or `class` whose value is a plain name, anchored or not (`command::single_app`). Criteria
  with more tokens or other regex syntax match more or less than one app and count for none. Without a value of its own,
  an app renders the setting's default, so a reset sends that to its open windows.
- **Settings that set a display up** (mode, position, scale, rotation, on or off) are built with `.sets_up_display()`,
  which also gives them `Scope::PerOutput`. Only these are left to kanshi while it runs, remembered per combination of
  displays and bring the display guard; the wallpaper is per output too, but none of that applies to it.
- **`output` lines with several settings:** sway reads `output DP-4 mode 2560x1440 pos 0 0 scale 1` subcommand by
  subcommand, each taking the words it needs (`registry/output_line.rs`, after `cmd_output` and its handlers in sway's
  `commands/output/`). `Setting::read` splits such a line and reads its own subcommand; aliases count as the registry's
  name (`res` and `resolution` as `mode`, `position` as `pos`, `disable` and `toggle` as `enable`). A line with an
  unknown subcommand or a missing argument sets nothing, as in sway.
- **Lists that line up:** layouts and variants are two settings, each with its own directive
  (`input.keyboard.xkb_layout = ["us", "de"]`, `input.keyboard.xkb_variant = ["", "nodeadkeys"]` → `xkb_layout "us,de"`,
  `xkb_variant ",nodeadkeys"`). The variants render with the number of layouts in effect: a shorter list is padded with
  empty variants, a longer one is a `RenderError::TooManyVariants`. Reading a user's `xkb_variant` splits on commas and
  keeps empty variants, except those at the end, which the padding adds again.
- **Empty means sway's default:** where XKB takes an empty value as none or as its default, the setting's default is
  empty and renders as `""`: no variants (`xkb_variant ""`), no XKB options (`xkb_options ""`, which also overrides
  `XKB_DEFAULT_OPTIONS`) and the default model (`xkb_model ""`, pc105). Like every setting, they are only written when
  stored.
- **Directive:** each sway setting names its directive, the block it stands in (top level or `input`) and, where one
  name covers independent values, the leading arguments (`gaps` + `inner`, `for_window` + `[all]` + `inhibit_idle`). A
  value can render no line at all: idle inhibition that is off leaves the user's own `inhibit_idle` rules alone.
- **Reading:** each sway setting also has a read function, the reverse of rendering: `Setting::read` takes a directive
  of the user's config and returns the value sway reads from it. The helpers follow sway's own parsing: its words for
  true (`parse_boolean`, everything else is false), `strtol` and `atoi` for numbers, `parse_color` with or without `#`
  (an opaque alpha is the same color as none), the defaults of a `client.*` line for the colors it leaves out (the
  indicator of the class, the background as child border). A line sway refuses (`ReadError::Rejected`) is told apart
  from a value sway takes but the setting can't hold (`ReadError::Unsupported`, e.g. out of its range). Every setting of
  a group reads its own value from the same line.
- **Apply mode:** live by default. A setting built on a config-only command (`workspace_layout`, `xkb_numlock`,
  `xkb_capslock`) must use reload. Settings that change what the keys produce (layouts, variants, XKB options) are
  risky. Instead of the safety net, a range keeps other settings usable: the repeat rate is at least 1 per second (sway
  turns repeating off at 0) and the repeat delay at least 100 ms (below that every key repeats almost at once).
- **Preferences of Sway Things itself** (`app.safety_net_timeout`, `app.accent_source`, `app.editor_command`,
  `app.show_directives`, `app.remember_collapsed_sections`, `app.sound_above_100`, `app.bluetooth_search`,
  `app.wifi_search`, `app.wallpaper_folder`) are settings without a sway mapping, like the settings of a wallpaper
  collection. A text setting can have its own check beyond the type (`SettingBuilder::check_text`; the editor command
  must split into words) and a hint for its empty field (`SettingBuilder::placeholder`).
- **Search:** `SearchIndex::new(registry, translate)` collects the texts of every page and setting once, in English and
  translated, in lowercase. Synonyms are keywords like any other (`dpi`, `sensitivity` → _Pointer speed_), and so is the
  title of a setting's group (_Focused window_ for its _Title bar border_). `search` needs every word of the query in
  one of the texts, case-insensitively. Hits where every word starts a word come before hits inside words (`tap` in _Tap
  to click_ before _metaphor_), then they rank by the weakest field a word was found in: title, keyword, subtitle (a
  page's description), directive. Each hit is a `Link` to its page and setting, so opening one works like a deep link.
  Pages are found by name whether they have settings or not.
- **Pages:** `Page::ALL` lists every page of the app in sidebar order, each with its id, sidebar group (`Group`), title
  and one-line description. The id is what deep links and the CLI use (`sway-things open mouse-touchpad`). Every setting
  names its page, and the registry lists the settings in page order.
- **Deep links:** `Link::parse` reads a link as a page id (`keyboard`) or the key of a setting
  (`input.keyboard.repeat_rate`), which opens the setting's page at its row; keys contain dots, page ids don't. An
  unknown page is a `LinkError` that lists the page ids, an unknown key one that lists the keys it comes closest to
  (those that start with the longest known part, `input.keyboard.`). The CLI and the app read links the same way.
- **Sections:** every setting names the section of its page it is shown in (`.section("Touchpad")`, translatable), and
  the settings of a section are next to each other.
- **Sliders:** a number setting can give a slider range and step narrower than what sway accepts
  (`.slider(100.0, 2000.0, 10.0)` for a repeat delay sway takes up to 65535 ms). Without one, the slider covers the
  whole range, in steps of 1 for whole numbers and a hundredth of the range for decimals.
- **Config line:** `Registry::config_line(setting, values, device)` is the line of the generated file for a value, as
  the app shows it under the title: an `input` option without its `input <selector>` (`pointer_accel 0.3`).
- **What a row shows** (`crates/core/src/view.rs`): `SettingView::of(setting, device, state, status, compositor, known)`
  gives the value in effect and its source: the stored value (for a device without one of its own, its type's), else
  what the user's config sets (the last line that decides it, with file and line), else for an output what it runs with
  now (`known` has the outputs), else sway's default. With one value of a group stored, Sway Things writes the whole
  line, so the others show its defaults. It also has the config line and why the setting is locked: no include line, or
  a compositor that doesn't support it. `SettingView::reads(setting, registry)` names the settings whose stored values a
  view reads (its own, the rest of its directive, the one it depends on with what that one reads), so the app builds a
  row's view again only when one of them changed.

Tests check the invariants over every entry: keys are unique and valid TOML paths, defaults fit their type, every
setting renders for the config and every live one for IPC, at the limits of its range and for every choice, config-only
commands force the reload mode, and the declared requirements equal those of the commands built for the default (a value
may need more, like sticky drag lock on sway 1.11; SwayFX settings go to `90-effects.conf`, nothing else does). The
settings that name a `SettingGroup` are exactly those that render one directive together, next to each other on one page
and in one section.

The registry is layer 2 of the core ([Layers of the core](#layers-of-the-core)): it may use only the foundation and the
sway layer, none of the modules that use it (outputs, GSettings, the editor, cursors), and the architecture test reports
every edge to a higher layer. Keys and defaults other modules share with it are defined in the registry and re-exported
there: `outputs::MODE` is `registry::output::MODE`, `gsettings::INTERFACE` is `registry::look::INTERFACE`, `editor::KEY`
is `registry::app::EDITOR_COMMAND`, the editor command's word splitting is `registry::words`, and the wallpaper keys and
the check of a collection name are `registry::wallpaper`, re-exported by `wallpaper`. The keys of Keyboard Shortcuts are
`registry::shortcuts` (re-exported by `bindings::ours`), with the main modifier they stand for and the items of the
bindings as text (`registry::shortcuts::item`: read, checked and written back); they read a line with the binding reader
of the sway layer (`sway_config::bindings`: `line`, `keys`, `command`, and who wrote a line, `Origin` and `FileLine`),
which uses only `sway_config::line`, `command` and `i18n`. A `SwayCmd` holds a binding line as its two rendered texts
(`Line::sway_cmd`), so `command` doesn't name the reader's types. The keys, defaults and checks of Screenshots &
Clipboard are `registry::capture` (re-exported by `capture`, `capture::name` and `capture::shortcuts`); the check of its
keys uses `sway_config::bindings::keys` the same way. The keys of Apps & Autostart, the kinds of default apps, the
autostart entries and the checks of their values are `registry::apps` (re-exported by `apps::launchers`, `apps::mime`,
`apps::autostart` and `apps::entry`); the checks of the terminal's and launcher's commands and keys use the same binding
reader. The same holds for the other pure checks a value check needs: environment.d's syntax, the output name of
xdg-desktop-portal-wlr and the variables handed to the user manager are `registry::environment` (re-exported by
`environment::syntax`, `environment::screencast` and `apps::autostart`), a locale's name is `registry::region`
(re-exported by `region::locales`), a module name of waybar is `registry::bar` (re-exported by `bar`), and the launcher
of a bar taken over is `command::bar::LAUNCHER`. A key that code reads by name, in the core or a front end, is a
constant of the registry module that defines the setting (`registry::app::SAFETY_NET_TIMEOUT`,
`registry::windows::FOCUSED_CHILD_BORDER`, `registry::input::XKB_LAYOUT`, …), never a string literal; the architecture
test checks it (R4).

Pages that don't fit the row model are hand-written GTK widgets: the Displays canvas, the pages of the live services
(Bluetooth, Network, Sound), the list of bindings on Keyboard Shortcuts with its dialog, the key buttons and notes of
Screenshots & Clipboard, and the bar layout editor (the module chips of the Bar page). They still read and write
settings through the registry.

## State

Sway Things keeps its own settings files as the source of truth instead of reading values back from sway: IPC can't
report many values (client colors, gaps, the font) and can't tell a value the user chose from a sway default, and
rewriting sway syntax in place is fragile. The CLI, the history and the export and import build on the same files. The
per-machine overlay exists because dotfiles are shared between machines, and some values differ per machine. Where the
files are is the module `paths` (`Layer`, `Paths` for the settings files, `Locations` for the generated files and their
manifest), below both `state` and `include`; the permission to write (`WriteAccess`) stays in `include`, where only an
include status that found the line can make one.

```text
$XDG_CONFIG_HOME/sway-things/
├── settings.toml          # shared values: commit to dotfiles
├── displays.toml          # display profiles: arrangements per combination of displays, see Outputs
└── settings.d/
    └── <hostname>.toml    # per-machine overrides (optional)

$XDG_STATE_HOME/sway-things/
├── manifest.toml          # every file we generated, with hash, for "changed outside Sway Things" detection
├── ui.toml                # which sections of which pages are collapsed (app state, not a setting)
├── wallpaper/             # links to the current picture of each output's collection: all, output-<id>
└── history/               # snapshots of the settings files (restore, undo)
    └── 20261110T142355Z/  # both files as they were before a save, named after the UTC time
        ├── settings.toml
        └── settings.d/<hostname>.toml
```

```toml
# settings.toml
version = 1

[input.touchpad]
tap = true

[windows.focused]
child_border = "#3b6e4f"

# settings.d/laptop.toml
version = 1

[device."1267:12377:ELAN1300:00_04F3:3059_Touchpad".input.touchpad]
tap = false

[display."Dell Inc. DELL U2723QE ABC123".output]
scale = 1.5
position = "1920,0"
```

- **Sparse:** only settings the user changed are stored. A missing key means _not managed by Sway Things_: the user's
  own config or the sway default applies. A reset removes the key (and tables that are empty afterwards).
- **Keys are TOML paths:** the registry key `input.touchpad.tap` is `tap` in the table `[input.touchpad]`. Colors are
  strings (`#rrggbb`, `#rrggbbaa`), choices are their id, lists are arrays of strings, and a decimal setting also takes
  a whole number.
- **Host overlay:** `settings.d/<hostname>.toml` overrides `settings.toml` key by key. The host name is the kernel's
  (`uname -n`). New values go to the shared file, except those bound to this machine's hardware (a value for one device
  or one output, per-host settings), which go to the overlay. A changed value stays in the file it is in. The UI shows a
  "this machine only" toggle per setting, which moves the value between the two files. A value written to the shared
  file removes the one in the overlay, which would hide it otherwise.
- **Per-device values** are stored below `device."<identifier>"` (the identifier from `GET_INPUTS`) at the same key as
  the value for all devices of the type. A device without a value of its own uses the value of its type.
- **Per-output values** are stored below `display."<identifier>"` at the same key as the value for every output
  (`[output] scale = 2`, which is why the table isn't called `output`). An output without a value of its own uses the
  value for every output.
- **Per-collection values** (`Scope::PerCollection`) are stored below `collection."<name>"`, without the `collection.`
  their keys start with: `collection.order` of the collection _Nature_ is `order` in `[collection.Nature]`. A collection
  name has 1 to 64 characters, no control characters and no spaces at either end. There is no value for every
  collection; the values go to the shared file.
- **Per-workspace values** (`Scope::PerWorkspace`) are stored below `workspace."<name>"` the same way, without the
  `workspace.` their keys start with: `workspace.gaps.inner` of workspace _3: mail_ is `inner` in
  `[workspace."3: mail".gaps]`. A workspace name is any text the command builders take, except `output` and `gaps`,
  which sway reads as keywords. The values go to the shared file.
- **Per-app values** (`Scope::PerApp`) are stored below `app_rule."<id>"` the same way, without the `app_rule.` their
  keys start with: `app_rule.opacity` of `org.gnome.Nautilus` is `opacity` in `[app_rule."org.gnome.Nautilus"]` (`app`
  holds the preferences of Sway Things). An identifier is any text the command builders take. The values go to the
  shared file.
- **Hand edits allowed:** a file watcher reports when either file may have changed, and the state reloads the files
  whose content differs from what it last loaded or wrote. So its own saves cause no reload. A reload returns the
  settings whose value in effect changed, for the GUI and the generators. The file on disk wins: a change to that file
  that wasn't saved yet is dropped and is among the changed settings. Whatever doesn't fit the registry is reported with
  file and key, never silently dropped, and the rest still loads: unknown keys, values of the wrong type or out of
  range, entries of `device` that aren't device identifiers, of `display` that can't name an output, of `collection`
  that aren't collection names, of `workspace` that can't name a workspace or of `app_rule` that can't name an app, and
  settings in such a table that can't be set for it. The lines stay in the file. A save only changes the lines of the
  settings that changed; comments, order, formatting and unknown keys survive.
- **Schema version:** a top-level `version = 1` key, for migrations. A file without it loads as version 1, and the first
  save adds the line. A file with another version, a syntax error or one that can't be read is reported and left alone:
  nothing in it is in effect, and it is never written. The other file keeps working.
- **Saving needs the include line:** `State::save` takes the write permission that only an active
  [include status](Reading-Sway.md#include-detection) hands out. Loading, changing values in memory and reading need
  none.
- **Atomic saves:** a changed file is written to a temporary file next to it and renamed over it (`atomic`). If the file
  is a symbolic link (into a dotfiles repository), the link stays and its target is replaced. The temporary name carries
  the process id; a file of that name left by a crashed process is removed first, so it never blocks a save. File access
  is synchronous (`std::fs`): the files are small, and only loading and saving touch the disk. `atomic::create_new`
  stages the same way but links the file into place, which fails if something appeared there meanwhile, for the files of
  other programs that may only be created, never replaced
  ([Apps and autostart](Backends-Desktop-Integration.md#apps-and-autostart)).
- **App preferences** (accent source, safety-net timeout, editor command, …) live under `[app]` and are ordinary
  registry entries.
- **Export / import (planned):** `settings.toml` (plus overlays) _is_ the export format.
- **History:** before a save replaces anything, both files as they are on disk go to `history/` as one snapshot, also if
  they were changed outside in the meantime. A snapshot is named after its time in UTC (`YYYYMMDDTHHMMSSZ`, written and
  read with `jiff`), with a counter (`-02`) for more than one in a second. A snapshot equal to the newest one is
  skipped, and the newest 50 are kept. If the snapshot can't be written, nothing is replaced. Restoring a snapshot loads
  both files from it, comments and unknown keys included (a file that didn't exist then becomes empty), and is written
  by a normal save, which takes a snapshot in turn, so a restore can be undone. A snapshot of a file that can't be
  loaded can't be restored. `State::differences` says what restoring a snapshot would change, value by value, without
  changing anything. About & Maintenance and `sway-things history` offer the snapshots; a restore goes through the
  safety net as a whole ([Applying Settings](Applying-Settings.md#restore-and-import)).
- **Export and import** (`state/transfer.rs`): `State::export` writes both files as one TOML file, a comment with the
  time and the host name, `version`, the shared file's settings under `[shared]` and the overlay's under `[host]`,
  without their comments. `State::import` replaces both files with such a file like a restore: `[shared]` becomes
  `settings.toml`, `[host]` this machine's overlay. Each part is built again from what loads, so a key the registry
  doesn't know or a value that doesn't fit is left out and reported; a file of another `version`, or one that isn't
  TOML, is refused and nothing changes.
- **Backups:** we never write user files, so we never need to back them up. `history/` covers our own state.
- **Window state:** `ui.toml` lists the collapsed sections by page id and section id (the English section title in
  lowercase words joined by dashes, `focused-tab-title`), version 1. It is UI state, not a setting, so it lives per
  machine next to the history and never in `settings.toml` or the host overlay, and dotfiles diffs stay clean. The app
  writes it atomically on each collapse or expand while `app.remember_collapsed_sections` is on, also while read-only; a
  missing or broken file means every section is expanded, and unknown page or section ids are ignored
  (`ui_state::UiState`).

### File watcher

`crates/core/src/watch.rs` watches a set of files for any part of the app: the settings files, and the sway config files
for the [include detection](Reading-Sway.md#include-detection).

- It uses the `notify` crate (inotify on Linux, kqueue on the BSDs) and watches **directories**, not files: the
  directory of each file, or the nearest one above it that exists. That covers a file that is created later, deleted, or
  replaced by a rename (how editors and `git` save), and a directory that appears or goes away. For a file that is a
  symbolic link, the directory of its target is watched too.
- Events about other files in those directories and reads are ignored.
- It can also watch a **directory** for the files directly in it (created, changed, renamed, deleted), which is how a
  glob such as `include config.d/*` is followed.
- **Debounce:** a burst of events becomes one report once the watched files have been quiet for 200 ms (after 2 s at the
  latest), so a reader doesn't see a half-written file.
- A report only says that a file _may_ have changed; the reader decides. That keeps self-write suppression out of the
  watcher.
- The watcher debounces on its own thread and hands reports over through a channel. It needs no particular executor:
  await the next report on the glib main loop, or block on it in the CLI.

### Results that may fail

No result is dropped silently: clippy's `let_underscore_must_use` is denied in the workspace lints. A result that may
fail takes one of these ways:

- **`?`** where the caller can act on the error.
- **`best_effort`** where the step is on the side of a change and the user should hear about it: the error is noted in
  the caller's problems, which the page or the command line shows, and the rest goes on.
- **The feature's problem** for a live step over IPC that the user asked for and that nothing repeats soon, such as
  having sway start waybar or the notification daemon now: the page says why it doesn't run.
- **The helper of its kind**, which holds the one `#[allow]` and its reason:
  - `push!`/`pushln!` build a `String`, where formatting can't fail;
  - `child::end`, `kill`, `end_unblocked` and `reap` end or wait for a child process, which may have ended already;
  - `channel::tell`, `tell_blocking`, `tell_thread` and `offer` hand a value to a receiver that may be gone (`offer`: a
    full bounded channel already holds the one reply or the pending tick);
  - `atomic::remove_leftover` and `remove_leftover_dir` remove what a step left behind;
  - `best_effort::repeated_later` drops a live step that kanshi's hook or sway's next reload repeats from what is saved;
  - `session::process::signal` ends processes by number.
- **A stated `#[allow]`** for a one-off, with the reason the result doesn't matter there.

The command line keeps the first write error of each output stream instead of dropping it (`Stream` in
`crates/cli/src/stream.rs`): every command runs to its end, then a closed pipe ends quietly with the command's exit code
and any other error on stdout is said and exits with 1 ([Command Line](Command-Line.md)). In the app, `cell::init` fills
the cells a constructor sets once and `draw::done` ends a cairo step in a draw function.

## Participants

A feature that adds something beyond the registry's lines is a participant (`core::participant`), and `PARTICIPANTS`
lists them, in the order of their lines in each file. A participant adds lines to the generated files (pure, from the
stored settings, with `Line::plain`, `Line::rendered` and `Line::comment`); names the files of other programs it keeps
(`other_files`, kept like the generated files through `manifest::keep`) and what happens once one of them changed
(`when_written`); says whether a key is applied as a change of the bindings (`binds`); makes what its lines name exist
before they are written (`prepare`, the wallpaper's links); and says what follows a change in the running session
(`follow_ups`). Follow-ups are data (`FollowUp`: the clipboard history's watcher, the night light's tool, swayidle, the
timers of the wallpaper collections, the user manager reading environment.d again, the portals restarting); only the
applier runs them, off its executor (`FollowUp::run`), and returns what they say (`Done`, a value the front ends may
use): `Applier::persist` the ones of the files it wrote, `Applier::after_change` the ones of a change. A new follow-up
is added in its participant only. So `generate` and `apply` don't name the features, and the architecture test holds
them to it (`R7-participants`), with the few uses it allows by name and reason (`apply` works out a change of the
bindings with `bindings::live`, on the whole table across the participants). The doctor does name them: it checks every
feature by design, one file per feature in `doctor/`. A participant also says when a change it holds takes effect only
at a reload (`waits_for_reload`: swaybar's font taken away).

A feature that keeps state between changes or does async work around persisting is a part of `participant::Sessions`
instead (the notification daemon, `notifications::Session`; the bar, `bar::Session`): the applier calls each part
through the same hooks and lends it a `live::Live` for the call ([Applying Settings](Applying-Settings.md)).

## Generated files and the file rule

**Rule: Sway Things only writes files it created**. A file we created carries a header and is recorded in
`manifest.toml`. If its hash no longer matches, someone edited it. The app shows a warning and asks before overwriting.
The rule is the same for sway and every companion tool, so the promise stays one rule that is easy to explain.

The user includes our files at the end of their config, so that a change made in the app survives a reload; their own
lines that come after the include and set the same thing win, and conflict detection shows them.

### sway

```text
$XDG_CONFIG_HOME/sway/sway-things/
├── 10-input.conf
├── 20-output.conf         # the wallpapers; the displays' lines only while kanshi doesn't run
├── 30-appearance.conf
├── 40-behavior.conf
├── 50-bindings.conf       # the bindings of Keyboard Shortcuts
├── 70-autostart.conf      # the autostart entries and the runner of the XDG autostart entries
├── 75-bar.conf            # swaybar's `bar sway-things …` lines, or the hook that starts waybar
├── 80-hooks.conf          # hook gsettings, clipboard, night-light, idle, timezone; the lid's bindswitch lines
└── 90-effects.conf        # SwayFX only; comments instead of directives on vanilla sway
```

```text
# Generated by Sway Things from ~/.config/sway-things/settings.toml. DO NOT EDIT.
# Change settings in the app or with `sway-things set`. Hand edits are overwritten.
input type:touchpad tap enabled
input type:touchpad pointer_accel 0.3
input "1267:12377:ELAN1300:00_04F3:3059_Touchpad" tap disabled
```

`crates/core/src/generate/` makes these files. So far there are `10-input.conf`, `20-output.conf`, `30-appearance.conf`,
`40-behavior.conf`, `50-bindings.conf` (see [Key bindings](Reading-Sway.md#key-bindings)), `70-autostart.conf` (see
[Apps and autostart](Backends-Desktop-Integration.md#apps-and-autostart)), `75-bar.conf` (see
[Bar](Backends-Bar.md#bar)), `80-hooks.conf` and `90-effects.conf`. `seat` options (`seat * xcursor_theme`) go to
`10-input.conf`; `80-hooks.conf` holds the lines that run hooks of the command line (also the one that starts the
notification daemon chosen on the Notifications page, and the one that starts the night light) (`20-output.conf` ends
with the one that keeps a display on), see [No daemon](Command-Line.md#no-daemon-the-cli-as-a-hook).

- **Content:** `generate` turns the stored settings into file contents without writing anything, which is also what
  _Generated config_ and `sway-things show-generated` display; `on_disk` reads the files as they are, with their
  ownership (absent, current, ours, edited outside, foreign), for the window to mark. Below the header, each line is one
  command exactly as the command builders render it for a config file; there are no blocks. The settings of one
  directive make one line. The order is the order of the registry, the lines for input types before those for single
  devices, so the same state gives the same bytes. The registry decides the file of each setting.
- **Unsupported settings:** a stored setting the compositor doesn't support becomes a comment instead of a command, e.g.
  `# effects.corner_radius: requires SwayFX 0.5 or newer`, so the file stays valid and says why a setting has no effect.
  The same happens to a value the command builders reject. The value stays stored. The compositor is the running one,
  asked over IPC; without a session it is the installed one, read from `sway --version`.
- **Validation:** a file whose content changed is staged next to its place, under a hidden name that `*.conf` doesn't
  match, and checked with `sway --validate --config <staged file>` as a main config of its own. sway runs through
  `async-process` with an argument array. Only a valid file replaces the old one: the staged file itself is renamed into
  place, so exactly the bytes sway checked land there, and only then is the manifest updated; a symbolic link stays one.
  If sway rejects the file, the old one stays, and each error carries the line and the settings behind it. If sway can't
  be run, nothing is replaced.
- **Manifest:** `manifest.toml` records the SHA-256 hash of each generated file by absolute path (the value `sha256sum`
  prints). The record, the header and the handling of other programs' files (`Wanted`, `keep`, `Problem`) are the
  foundation module `manifest`, so `generate` and every feature that writes such a file share them. Before a file is
  replaced, its content is compared:

  | The file on disk… | Result |
  | --- | --- |
  | doesn't exist | created, unless it would hold only the header |
  | already holds the new content | left as it is, and recorded |
  | has the recorded hash | replaced |
  | is recorded with another hash, or isn't recorded but starts with the header | reported as changed outside; replaced only after the user agreed |
  | isn't recorded and doesn't start with the header | never written |

  A generated file that isn't recorded came with the dotfiles from another machine, or the manifest was lost; that is
  why the header counts. A manifest that is missing or broken is empty.
- A file that loses its last setting keeps existing with only the header.
- **Writing needs the include line:** like saving the state, `generate::write` takes the write permission of an active
  [include status](Reading-Sway.md#include-detection). `generate` needs none, so the preview works while read-only.

The user adds **one line** to their own config, normally as the last line:

```text
include ~/.config/sway/sway-things/*.conf
```

The app never adds this line itself. It shows the line with a copy button and detects it via the parser, see
[Include detection](Reading-Sway.md#include-detection).

### Other tools

kanshi ([Outputs](Outputs.md)), mako and swaync ([Notifications](Backends-Session-Tools.md#notifications)), waybar
([Bar](Backends-Bar.md#bar)), wlsunset and gammastep
([Brightness and night light](Backends-Session-Tools.md#brightness-and-night-light)), swayidle and swaylock
([Idle and lock](Backends-Session-Tools.md#idle-and-lock)) and the environment.d file
([Environment](Backends-Desktop-Integration.md#environment)) are built; the other rows are the plan for the pages still
to come.

| Tool | Include support | Strategy |
| --- | --- | --- |
| kanshi | yes (`include`, wordexp) | Our file `~/.config/kanshi/sway-things.conf`; the user adds `include` to their kanshi config. With no kanshi config at all, we create `~/.config/kanshi/config` ourselves |
| waybar | `include` exists, but **the first definition wins**, so included files can only add, never override | **Handover:** our complete config + CSS in `~/.config/sway-things/waybar/`; the user's `exec waybar` line gets `-c`/`-s` (a line to copy), a `bar { swaybar_command waybar }` block goes (sway can't give that command options), a systemd unit gets a drop-in, and without either our `75-bar.conf` starts it. "Import as starting point" reads their file into our state. See [Bar](Backends-Bar.md#bar) |
| swaylock | no (`-C` names the file) | Our config `~/.config/sway-things/swaylock/config`, written by `sway-things hook idle lock` before it starts `swaylock -f -C <path>`; nothing locks without swaylock. See [Idle and lock](Backends-Session-Tools.md#idle-and-lock) |
| swayidle | a config file (`-C`), besides arguments | Started by `sway-things hook idle` from `80-hooks.conf` with arguments and `-C /dev/null`, detached and marked, so a change applies without a reload; it runs only fixed lines of ours. A line of the user's config that starts swayidle, or one that runs without our marker, keeps Sway Things from starting one. See [Idle and lock](Backends-Session-Tools.md#idle-and-lock) |
| mako | yes (`include=`, absolute or `~/` path, only among the global options; later definitions win) | Our file `~/.config/mako/sway-things`; the user adds `include=` after their own global options and before their first `[section]`. With no mako config at all, we create one that only includes ours. See [Notifications](Backends-Session-Tools.md#notifications) |
| swaync | no, but `-c` / `-s` flags | Handover: our `config.json` + `style.css` in `~/.config/sway-things/swaync/`; the user starts swaync with `-c`/`-s`, or the page starts it. See [Notifications](Backends-Session-Tools.md#notifications) |
| dunst | drop-ins in `dunstrc.d/` next to the `dunstrc` dunst found | Not written yet: Do Not Disturb only. A drop-in in `~/.config/dunst/dunstrc.d/` is only read when `~/.config/dunst/dunstrc` exists |
| wlsunset / gammastep | gammastep has a config file and `-c`; wlsunset uses arguments | Started by `sway-things hook night-light` from `80-hooks.conf`: wlsunset with arguments, gammastep with `-c` and our `~/.config/sway-things/gammastep/config.ini`. See [Brightness and night light](Backends-Session-Tools.md#brightness-and-night-light) |
| environment | `environment.d` is a directory | Our own file `~/.config/environment.d/50-sway-things.conf`, then `systemctl --user daemon-reload`. See [Environment](Backends-Desktop-Integration.md#environment) |
| xdg-desktop-portal-wlr | the first of `<desktop>` and `config`, the user's directory before `/etc/xdg` | Our own `~/.config/xdg-desktop-portal-wlr/sway`, only where the user has no such file there; then `systemctl --user try-restart xdg-desktop-portal-wlr`. See [XDG desktop portals](Backends-Desktop-Integration.md#xdg-desktop-portals) |
| xdg-desktop-portal | `<desktop>-portals.conf` before `portals.conf`, the first directory that has one wins | Our own `~/.config/xdg-desktop-portal/sway-portals.conf`, only where the user has no configuration there it would hide; then `systemctl --user try-restart` of the portals. See [XDG desktop portals](Backends-Desktop-Integration.md#xdg-desktop-portals) |
| default apps | XDG spec: desktop-specific list | Our own `~/.config/sway-mimeapps.list`, read before `mimeapps.list` under `XDG_CURRENT_DESKTOP=sway`, and `~/.config/sway-xdg-terminals.list` for `xdg-terminal-exec`; the user's `mimeapps.list` is never touched |
| GTK look, fonts, dark mode, cursor | dconf database | Written via GIO (official API, allowed); see [GSettings](Backends-Desktop-Integration.md#gsettings) |
| XDG autostart | directory of `.desktop` files | Our entries are `exec` lines in `70-autostart.conf`. To disable a system entry we create **our own** override `~/.config/autostart/<name>.desktop` with `Hidden=true` (only if no user file of that name exists). The runner (`xdg-desktop-autostart.target` through our own user unit `~/.config/systemd/user/sway-things-autostart.target`, or `dex -a`) is started from our include |

**Handover** means we generate our own complete file and the user switches the tool to it once (an instruction with a
copy button). Alternatively the user deletes or renames their own file, and we create the standard one.

## Version and fork gating

- `GET_VERSION` tells sway from SwayFX and gives the version; SwayFX also reports the sway it is based on
  (`sway_original_version`). Minimum: **sway 1.10** (Debian 13 ships 1.10.1) and **SwayFX 0.5**. SwayFX bases: 0.5 →
  sway 1.10.1, 0.5.2/0.5.3 → 1.11, 0.6 → 1.12 (adds animations).
- Registry entries carry `min_sway(...)` / `swayfx_only()`, and every built command its minimum sway version (some
  values need a newer sway than their directive) and, for SwayFX directives, its minimum SwayFX version. Controls the
  running compositor doesn't support show as disabled with a reason, instead of disappearing.
- SwayFX settings go to `90-effects.conf`. While vanilla sway runs, the generator writes a comment per stored effect
  instead of the directive, so a vanilla sway config stays valid (sway rejects SwayFX directives).

## Security model

**Runs as the user. No privileged code, no daemon, no network**. These rules are the app's: the CLI, the GUI and what
they generate. A bar template that reaches the network is the user's script once added, run by Waybar, never by Sway
Things, and added only after a dialog says what it sends where
([rule 7](../CONTRIBUTING.md#engineering-rules-non-negotiable), [Templates](Backends-Bar.md#bar)). The install script
(`scripts/install-from-obs.sh`, served at sway-things.org/install) is distribution tooling outside them, as a package
manager is: run once by the user, it becomes root (directly, through `sudo` or `doas`) to add the repository and install
the package, and it downloads from the openSUSE Build Service. Its own row in the table says what protects it.

| Threat | Mitigation |
| --- | --- |
| Command injection via external strings (device names, **SSIDs**, **Bluetooth names**, **printer names, models and job titles**, **scanner device names and models**, file names, workspace names, window titles) | Typed sway command builders with escaping and quoting; processes started with argument arrays, never `sh -c`; the editor command is split into words without a shell and expands nothing; mako runs its `on-button-left` binding through its own `sh -c` with a fixed string of ours and the notification's numeric id only, and swaync runs our hooks as fixed commands with the notification in their environment, which the hooks only compare; xdg-desktop-portal-wlr runs its `chooser_cmd` through `sh -c`, so only fixed commands are written there and an output name is a plain word |
| Malicious or broken `settings.toml` from shared dotfiles | Schema validation; `exec`/`bindsym … exec` lines shown verbatim in _Generated config_; generated sway config validated with `sway --validate` |
| Corrupting the user's config | We never write user files, except the one file the user picks in a Save dialog for something made in the app (a scan, the cheat sheet of the shortcuts), replaced only after the dialog asked and written next to it first; atomic writes; manifest hashes detect foreign edits to our files |
| Locking the user out (no display, no keyboard) | Safety net with auto-revert; last-output and last-keyboard protection |
| Privilege escalation | Only existing polkit-guarded D-Bus services (timedated, localed, NetworkManager, BlueZ, power-profiles-daemon, cups-pk-helper) and CUPS's own authorization (its administrator group, checked through the socket's peer credentials); root-owned files such as `logind.conf` are **read-only**, with a copyable command |
| Hostile answers of CUPS or printers (IPP is binary, and printers and other users choose names, models, messages and job titles) | The IPP decoder has no `unsafe`, never panics, limits nesting and answer size, and is property-tested on arbitrary bytes; strings are cleaned of control characters and only ever set as label text; requests go only to this computer's CUPS, never to a printer |
| Hostile scanners, backends or scan files (names, models and announcements come from devices and the network; the image files from backends) | scanimage runs as an argument array, the device name one argument after `--device-name=`, a name with control characters left out; output and error output read no further than 1 MiB and 16 KiB; the PDF writer parses JPEG and PNM headers with every bound checked and never panics; scans go into a private directory (0700) and only the file the user picks in the file chooser is written, next to it and renamed into place |
| Exposing the computer without the user knowing (a shared printer, Bluetooth visibility, a listening service) | Nothing is exposed by default: what opens a port, shares something on the network or makes the computer or its data visible to others starts off, even where the service would turn it on by itself (CUPS shares a new queue while `DefaultShared` is on, so a printer is added with `printer-is-shared=false`), and only a switch the user turns on changes that, for that one thing |
| Parser exploits | `unsafe_code` forbidden in every crate, limits on what a config expands to, files read no further than 8 MiB and only if they are regular files, fuzzing (on every change and daily), never executes during parsing |
| A tampered install script or repository (the install script runs as root and downloads) | Served from the repository's own site over HTTPS; downloads over HTTPS only, with no fallback; the signing key's fingerprint is pinned in the script and checked before the key is trusted, computed without gpg from the key packet; a key file with a second key or a subkey is refused, since rpm and apt would trust every key in it; the package manager then checks every package against that key; everything runs from the script's last line, so a download cut off halfway runs nothing; `--dry-run` prints every command first |
| Supply chain | `cargo-deny` (advisories, licenses, sources), lockfile committed, vendored release tarballs, GitHub Actions pinned to commit SHAs with least-privilege permissions, CI tools and dprint plugins pinned with checksums |

## Platform floor

| Component | Minimum | Reason |
| --- | --- | --- |
| sway | 1.10 | Debian 13 (trixie) ships 1.10.1 |
| GTK | 4.18 | Debian 13 ships 4.18.6 |
| gtk4-layer-shell | 1.0 | Debian 13 ships 1.0.4; the crate (0.7, for gtk4 0.10) is used without the features of 1.3 |
| Rust (MSRV) | 1.85 | Debian 13 ships 1.85.1. Raised only on demand, at most to trixie-backports (currently 1.96) |
