# Settings Registry

> Part of the [architecture](Architecture.md). The one definition of every setting, what derives from it, scopes, apply
> modes, keys and deep links.

## Settings registry

Every setting is **defined once** in `crates/core/src/registry/`. Everything else derives from that definition:

| Derived from the registry | From |
| --- | --- |
| GUI rows (toggle, slider, dropdown, color, entry) | the value type; auto-built for standard settings, on the setting's page |
| Search index | title, subtitle, keywords and synonyms, group title, and the sway directive; pages by title, description and keywords |
| CLI keys | the key: `sway-things set input.touchpad.tap true` |
| TOML schema and validation | the key is the path in `settings.toml`; the value type has the range or the choices |
| Defaults and "Reset to default" | the default of the value type |
| Generator output | the render function builds the commands, the mapping names the generated file |
| Conflict detection | the sway directive and block context the setting maps to; the read function gives the value of a user's line |
| Version and fork gating | `min_sway(…)`, `swayfx_only(…)` |
| Dependencies | `depends_on("effects.blur", When::On)`: the row is locked with the reason (Turn on “Blur” first) while the other setting's value in effect doesn't meet the condition (on, one of some choices, above a number). If the other setting is locked for the same kind of reason, its reason shows, so the row names what to change first. `first("none", …)` on a setting gives its own words for one of its choices, where the page has no row of its title |
| Scope | global / per-host / per-device / per-output / per-collection / per-workspace / per-app (decides the host-overlay default); `host_by_default()` sends a per-device value for a whole type to the host overlay too, for values that name something of the machine (an output) |
| Unit | `unit(Unit::Seconds)`: shown after the value where it stands alone, as in a group's summary ("3 s", with a space as in the SI). Several members with the same unit show with their names there, those with `short("Above")` always and with that name |
| GSettings copy | `gsettings(INTERFACE, "cursor-theme")`: the value is copied there for the apps that read GSettings; a setting without a sway directive lives there only, see [GSettings](Backends-Desktop-Integration.md#gsettings) |
| Font | `font(Font::Monospace)`: the text is a Pango font description, picked with GTK's font dialog (only monospace families for `Font::Monospace`) |
| Apply mode | live, reload, tool-reload, re-login, risky (safety net) |
| Requirements | `requires_tools(&["swayidle"])` → the checkup reports the setting while it is on and the program is missing. The program has to be in the catalog of [helper programs](Architecture.md#module-map) |

```rust
// crates/core/src/registry/input.rs
Setting::toggle("input.touchpad.tap", Page::MouseTouchpad, false)
    .section(msg!("Touchpad"))
    .title(msg!("Tap to click"))
    .subtitle(msg!("Tap the touchpad instead of pressing it. Unless set, the device decides."))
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
- **Programs:** `requires_tools` names the programs a setting needs, all of them, and `requires_one_of` those of which
  one is enough. `helpers::Lack::of` says which are missing, and `SettingView::lacking` locks the row with
  `Locked::Missing`; a switch that was turned on can still be turned off (`switches_off`). Media keys with their
  on-screen display on need only SwayOSD.
- **Order in the generated file** is the order of the registry. sway checks some directives against values already in
  effect: `titlebar_border_thickness` comes before `titlebar_padding`, so any thickness up to sway's default vertical
  padding of 4 fits before the padding changes, and the padding then fits the thickness.
- **One setting per value:** a directive with several values is several settings. The five colors of `client.focused`
  are `windows.focused.border`, `….background`, `….text`, `….indicator` and `….child_border`. Settings with the same
  directive form a group (`Registry::group`) with one render function that reads all of them, so storing one color
  writes the whole line. Before the first of them is stored, `Applier::set` stores what the user's line sets for the
  others too, so they stay as they are; without such a line they get their defaults. An `input` option is a directive of
  its own per input type (`events` of keyboards and of touchpads), so a group also shares the scope. Each member of a
  group names the same `SettingGroup` (`.group("windows.focused", "Focused window")`): an id, unique and no setting's
  key, and a translatable title the app shows the group's row with. A setting alone in its group names none. Settings
  without a directive that are read together can share such a row too (the four margins of the bar); each is still
  stored on its own. The window color presets (`registry::windows::presets::PRESETS`) are values for these settings, not
  settings of their own: `Preset::values` gives every color of the window states and of the focused tab title, and
  `presets::in_use` names the preset whose colors are all in effect. The palettes are MIT-licensed; the file names their
  holders in its SPDX header and each palette's home in `Source`.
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
  `app.wifi_search`) are settings without a sway mapping, like the settings of a wallpaper collection and the wallpaper
  folder (`wallpaper::FOLDER`, which keeps its key `app.wallpaper_folder` from when it was one of them). A text setting
  can have its own check beyond the type (`SettingBuilder::check_text`; the editor command must split into words) and a
  hint for its empty field (`SettingBuilder::placeholder`).
- **Search:** `SearchIndex::new(registry, translate)` collects the texts of every page and setting once, in English and
  translated, in lowercase. Synonyms are keywords like any other (`dpi`, `sensitivity` → _Pointer speed_), and so is the
  title of a setting's group (_Focused window_ for its _Title bar border_). `search` needs every word of the query in
  one of the texts, case-insensitively. Hits where every word starts a word come before hits inside words (`tap` in _Tap
  to click_ before _metaphor_), then they rank by the weakest field a word was found in: title, keyword, subtitle (a
  page's description), directive. Each hit is a `Link` to its page and setting, so opening one works like a deep link.
  Pages are found by name whether they have settings or not.
- **Pages:** `Page::ALL` lists every page of the app in sidebar order, each with its id, sidebar group (`Group`), title
  and one-line description. The id is what deep links and the CLI use (`sway-things open mouse-touchpad`). Every setting
  names its page, and the registry lists the settings in page order. `Page::links` names the settings of other pages a
  page points to (Accessibility: the cursor size, the text size, the key repeat delay); a test checks that each exists
  and is on another page.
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

The registry is layer 2 of the core ([Layers of the core](Architecture.md#layers-of-the-core)): it may use only the
foundation and the sway layer, none of the modules that use it (outputs, GSettings, the editor, cursors), and the
architecture test reports every edge to a higher layer. Keys and defaults other modules share with it are defined in the
registry and re-exported there: `outputs::MODE` is `registry::output::MODE`, `gsettings::INTERFACE` is
`registry::look::INTERFACE`, `editor::KEY` is `registry::app::EDITOR_COMMAND`, the editor command's word splitting is
`registry::words`, and the wallpaper keys and the check of a collection name are `registry::wallpaper`, re-exported by
`wallpaper`. The keys of Keyboard Shortcuts are `registry::shortcuts` (re-exported by `bindings::ours`), with the main
modifier they stand for and the items of the bindings as text (`registry::shortcuts::item`: read, checked and written
back); they read a line with the binding reader of the sway layer (`sway_config::bindings`: `line`, `keys`, `command`,
and who wrote a line, `Origin` and `FileLine`), which uses only `sway_config::line`, `command` and `i18n`. A `SwayCmd`
holds a binding line as its two rendered texts (`Line::sway_cmd`), so `command` doesn't name the reader's types. The
keys, defaults and checks of Screenshots & Clipboard are `registry::capture` (re-exported by `capture`, `capture::name`
and `capture::shortcuts`); the check of its keys uses `sway_config::bindings::keys` the same way. The keys of Apps &
Autostart, the kinds of default apps, the autostart entries and the checks of their values are `registry::apps`
(re-exported by `apps::launchers`, `apps::mime`, `apps::autostart` and `apps::entry`); the checks of the terminal's and
launcher's commands and keys use the same binding reader. The same holds for the other pure checks a value check needs:
environment.d's syntax, the output name of xdg-desktop-portal-wlr and the variables handed to the user manager are
`registry::environment` (re-exported by `environment::syntax`, `environment::screencast` and `apps::autostart`), a
locale's name is `registry::region` (re-exported by `region::locales`), a module name of waybar is `registry::bar`
(re-exported by `bar`), and the launcher of a bar taken over is `command::bar::LAUNCHER`. A key that code reads by name,
in the core or a front end, is a constant of the registry module that defines the setting
(`registry::app::SAFETY_NET_TIMEOUT`, `registry::windows::FOCUSED_CHILD_BORDER`, `registry::input::XKB_LAYOUT`, …),
never a string literal; the architecture test checks it (R4).

Pages that don't fit the row model are hand-written GTK widgets: the Displays canvas, the pages of the live services
(Bluetooth, Network, Sound), the list of bindings on Keyboard Shortcuts with its dialog, the key rows and notes of
Screenshots & Clipboard, and the bar layout editor (the module chips of the Bar page). They still read and write
settings through the registry.
