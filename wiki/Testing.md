# Testing

> Part of the [architecture](Architecture.md). Which tests exist and where they run.

`just test` (`cargo test --workspace --locked`) runs the unit, golden-file, command-line, translation, architecture, man
page and doc tests on any machine; it skips the tests that need a running sway, a display or the stand-ins for D-Bus
services, the sound server and CUPS. Those run with `scripts/check-integration.sh`, in the containers of
`ci/containers/`, never on the host. `just check` and `just check-all` run every check
([CONTRIBUTING](../CONTRIBUTING.md#checks)).

This page has the tests that run anywhere: unit, command line, golden files, translations, architecture, fuzzing, test
quality, performance, install, and man pages and completions. The tests that need sway have pages of their own:
[Integration Tests](Integration-Tests.md), against a real sway and the stand-ins, and [GUI Tests](GUI-Tests.md), of the
window on a display.

## Unit tests

- The sway config parser (sample configs, the generated files, arbitrary bytes)
- The IPC client against a stand-in for sway (protocol errors, events). The stand-in also keeps sway's list of
  `for_window` rules (`FakeSway::window_rules`: an equal rule skipped, the last one winning)
- The device list (replies to `GET_INPUTS` as sway sends them, hotplug event sequences against the stand-in, stored
  devices, what switching devices off would leave)
- The XKB rules registry (a sample registry and extras file, missing, broken, oversized and entity-declaring files,
  arbitrary bytes, and the registry of the system if it has one)
- Registry invariants (every setting reads back each value it renders)
- Search (matching in English and in a translation, ranking)
- Reading values as sway reads them
- Conflict detection (sample configs for each kind of directive, both positions, includes in included files, per-device
  lines)
- State merge (shared + overlay)
- Reload and history
- The file watcher against real files: each change is reported, and a burst of writes once. A busy machine can delay or
  split a change's events across the debounce time, and a second report of the same file is right then, so the tests
  take the reports until they settle and check each one; the burst test passes when one of three bursts is one report,
  which writes reported one by one never are. A failure names the step it came from
- The include detection (every spelling of the line, each status, symbolic links) and its watcher
- Applying a change against the stand-in for sway and a fake validator (each apply mode, failures, changes on disk, the
  changes that wait for a reload or a re-login and the reload of sway, letting the user's config win, the safety net:
  keep, revert, one change at a time, no session, the lockout cases, for a change and for a reset, an app's opacity set
  again winning for its new windows)
- Random sequences of changes, imports, saves that fail, reverts and saves of another process: the file has what the
  user was told (property test `settings_stay_as_told`)
- Programs that fail, hang or leave a process behind (`fake_program`)
- Command builders and escaping (property tests against a port of sway's parser)
- The GTK and icon themes in sample directories (the stylesheet a GTK theme needs, the built-in ones, icon directories,
  hicolor, unreadable files)
- The notification daemons' files (mako's from the stored values with the Do Not Disturb section, a missing mako config
  created with the include alone and the user's never written again, a file of someone else's in our place left alone,
  swaync's config being its default while nothing is stored and the stored settings on top of it, its style with the
  colors and the preset, a hand-made swaync config imported and given back), what starts a daemon (`exec` words, D-Bus
  service files), the include of ours among mako's global options only, finding the window of a clicked notification's
  app (Signal under Xwayland, Zulip and KeePassXC with reverse-DNS names, a Chrome app, Firefox's `firefox-esr`), the
  `con_id` criteria and `seat - cursor set`
- GSettings (a choice to an enum key, a decimal to a double key, what GSettings has shown without a stored value, a
  reset, the hook). The real store `Gio` turns a value of each type into the variant of its key and back against a test
  schema compiled into a temporary directory, on a memory backend, and refuses a wrong type and a value out of range;
  without `glib-compile-schemas` that test is skipped
- The doctor against sample setups for each finding (a working setup, the include line missing, partial or unknown,
  lines after it, conflicts per setting and device, problems of the settings files, files missing, out of date after a
  switch from SwayFX to sway, changed outside, foreign or rejected, no sway to validate with, compositors it can't use,
  a stored value GSettings can't take) and its fixes
- Bluetooth: the snapshot from BlueZ's objects (adapters, devices, battery, names cleaned of control characters), the
  batteries of UPower and the kernel's power supplies (sample directories) tied to devices by object path or address,
  never by a serial that isn't an address, to the computer's own battery or to a device that isn't connected (the same
  address on a second adapter), UPower's 0 % without a state as no level, the computer's batteries left out of the
  change stream, error mapping, the agent's checks of PINs and passkeys, rfkill events from a socket and the unblock
  event, the delegates' `PATH` lookup and the UUIDs nm-connection-editor gets
- Network: the snapshot from NetworkManager's objects (devices, speed, addresses and DNS, access points merged into
  networks by SSID, saved networks out of range, VPNs), security from an access point's flags, signal levels and bands,
  SSIDs cleaned of control characters, the checks of SSIDs and passwords, the settings of a new connection (for every
  user, the password kept by NetworkManager, hidden), error mapping, the change stream's noise, which questions the
  secret agent answers; the VPN plugins' `.name` files (service and aliases, a missing or relative auth dialog, files
  others may write), the auth dialog's arguments and input, a VPN's request from its settings, and the key file of
  external UI mode; openconnect's arguments from a profile, its stderr split into lines and prompts, secret fields and
  choices, progress lines, and its result read as nmcli reads it
- Printers: the IPP encoding (requests as RFC 8010 shows them, several values and groups, collections, text with a
  language, broken messages, nesting too deep; round trips and arbitrary or cut-off bytes as property tests), HTTP
  answers (a length, chunked, interim, cut off, garbage, exactly the size limit and one byte more, a body or chunks
  growing past it), where CUPS is found (local only; its socket while it exists, else `localhost:631`), a socket without
  access told apart from a CUPS that is off, printers and jobs from their attributes (reasons, supplies, colors, names
  cleaned), state in words, queue names made from a model, addresses typed by the user, Avahi's TXT records and service
  URIs, the test page's cross-reference table, the group to suggest when CUPS refuses a change (the first of `lpadmin`,
  `wheel` and `sys` that exists), the user's default and options from `~/.cups/lpoptions`, the names of paper sizes, a
  default changed in a driver file with every other byte kept (property test), and setting one against a fake CUPS
- Scanners: the lines of `scanimage -f` and `-L` (sane-airscan eSCL and WSD, escl through ipp-usb, USB and network
  backends, a webcam, none, a backend's noise, a broken line, a device twice, names with control characters), how a
  scanner is connected and its title, the options of `-A` (SANE's test backend, sane-airscan with a feeder, a vendor
  backend with `Binary`, inactive and broken options), the paper sizes that fit and the locale's paper, the formats of
  `--help`, the problems from exit statuses and messages, the PDF writer (JPEG frame headers, PNM bitmaps, gray and
  broken files, run-length round trips, the cross-reference table), the private scan directory and saving next to the
  file, which scanners Avahi finds SANE lists, the hints against fake installations (nothing, scanimage without
  sane-airscan, sane-airscan in a multiarch directory, an IPP-over-USB device with and without ipp-usb, a USB scanner in
  the hwdb without access, udev rules and hwdb lines, `os-release` families) and `doctor`'s _Scanners_ findings
- The XDG desktop portals against fake installations in temporary directories: backends read from their `.portal` files
  (the first directory wins, those meant for the desktop sorted first), a component installed only with its D-Bus
  service and program, the configuration searched like xdg-desktop-portal (per directory, the first desktop's file
  before `portals.conf`), the backend of each interface (an interface's line, `default`, `*`, `none`, the UseIn and gtk
  fallbacks), Sway Things' `sway-portals.conf` wanted only where the user has no file there it would hide, the package
  manager by `os-release`, and `doctor`'s _Environment_ findings; the output chooser's lines for each choice (none
  without its tool or display, no output name that isn't a plain word), the first launcher installed, the file
  xdg-desktop-portal-wlr reads in its order, and its file wanted only where the user has none
- Displays: the geometry of a drop (the places next to a display, the nearer of two slots), which display a new one can
  show, the names offered for workspaces, the displays that show a picture, kanshi's words, the outputs settling after
  the lid and the focus given back from a picture (against the stand-in for sway), and the `hook mirror` and a picture
  set and ended on the page against the stand-in for sway and a stand-in for `wl-mirror` (`mirror::Programs`)
- The bar: JSON with comments as waybar reads it (comments, trailing commas, `\x`, arbitrary text), waybar's default bar
  as the defaults, the config and stylesheet made from the settings (values that can't break out of the CSS), only our
  files written, the module store, the import of a rich config modeled on a real one (nested drawers, instances, images,
  privacy, a calendar with actions, custom modules, an include that loses to the config) without losing anything,
  several bars, includes that need a shell or never end, what starts waybar and the line to change, the swaybars of the
  user's config, a waybar command line's config, swaybar's lines, the templates' scripts and that they never replace a
  file of the user's

## Command line

`crates/cli/tests/run.rs` runs the command line in-process against the stand-in for sway and a fake validator (the
stand-in comes from the core's `test-support` feature). `crates/cli/tests/binary.rs` runs the binary in a temporary home
with the stand-in in `$SWAYSOCK` for the commands that write nothing, among them `open` with a stand-in for the app, and
`hook mirror` in a session of its own with stand-ins for `wl-mirror` and `setsid`, so it neither sees nor ends the
mirrors of whoever runs the tests: workspaces it moves but can't note in `displays.toml` are reported on stderr. The
command line against a real sway is in [Integration Tests](Integration-Tests.md).

## Golden files

Every generator: state in → exact file out (`ci/integration/settings/` → `ci/integration/generated/`), for the oldest
supported sway and SwayFX.

The `*_fixtures.rs` tests share `crates/core/tests/common/`: a fixture that is missing fails, one that is out of date
fails with a line diff of the committed and the generated file, and `SWAY_THINGS_UPDATE_FIXTURES=1` writes them instead.
Every generated file in `ci/integration/` (one with the `DO NOT EDIT.` note) is listed there under the test that writes
it; a test writing other files than its own, and a generated file no test writes any more, fail, so a fixture no longer
generated can't stay behind and keep being validated. A new fixture file goes into that list.

The command builders' fixtures: `input_fixtures.rs`, `output_fixtures.rs`, `window_fixtures.rs` (with SwayFX's effects),
`behavior_fixtures.rs`, `bindings_fixtures.rs` and `escaping_fixtures.rs` (hostile bar IDs, seat names and strings)
write each builder's commands as a config file (`ci/integration/<name>.conf`) and as IPC commands (`<name>-ipc.txt`);
[Integration Tests](Integration-Tests.md) gives them to a real sway. `generate_fixtures.rs` writes the generators' files
of the sample settings into `ci/integration/generated/`, with the environment.d file, the portal configuration and
xdg-desktop-portal-wlr's output chooser.

The file for kanshi: a user's own kanshi config in (`ci/integration/kanshi/config`, modeled on a real one with a profile
per combination and its own `exec swaymsg workspace` lines) → `ci/integration/generated/kanshi/sway-things.conf` with
nothing set up on the Displays page and the workspaces placed round robin (`kanshi_fixtures.rs`).

The handover's reading of a swayidle of the user's (`power::idle::handover`, unit tests): the man page's example, a line
with `sh -c '…'`, a line without arguments, a config with comments and an unknown line, the default config files.

swayidle's arguments and swaylock's config: the sample settings in → `ci/integration/generated/idle/swayidle.args`, one
argument per line, as `sway-things hook idle` starts swayidle with them, and `generated/idle/swaylock.config`, the lock
screen's look for one display (`idle_fixtures.rs`). The look's unit tests (`power::lock_screen`): the theme's colors
from sway's defaults and from the user's config, each display's wallpaper and the shared fit, the custom look as
swaylock reads it, the quotes for `wordexp` and what is left out, a file of someone else's never written, and the extras
of swaylock-effects only for it (no clock without the indicator).

logind's actions (`power::logind`, unit tests): read from its properties with its defaults for what is missing and an
empty plugged-in value as unset, every value read back as itself, and the drop-in's command with every event, refusing a
value logind doesn't know, and the command that removes it.

The laptop's lid (`outputs::lid`, unit tests): the `bindswitch` lines and the `unbindswitch` commands, the user's own
bindings of the lid found but ours, the panel turned off only while another display is on (not one that shows the
panel's picture), and the note of one sway session; kanshi's profiles of ours and the copies of the user's ending with
`hook lid` while the switch is on (`outputs::profiles`); `doctor`'s `lid_bound_twice` and `lid_docked`. The sample
settings switch it on, so `generated/*/80-hooks.conf` has the two lines and passes `sway --validate`.

## Translations

`crates/core/tests/pot.rs`: every string of the registry and of the doctor's report, and every string marked with `msg!`
in the sources, is in `po/sway-things.pot`, also the ones xgettext skips (in the attributes of `glib::clone!`);
`scripts/check-pot.sh` checks the other direction, that the template holds nothing no longer marked.
`crates/core/tests/translated.rs`: the core's messages in a pseudo-locale made from the template are translated in every
part, nested ones too, and only the values filled in stay as they are. The window in that locale is a GUI test
(`gui_pseudo.rs`, [GUI Tests](GUI-Tests.md)).

## Architecture tests

`crates/architecture` (dev only, no default member) parses the sources of `core`, `ui`, `cli` and `gui` with `syn` and
builds their module graph: one node per module file or inline `mod`, one edge per module whose items another one uses.
Edges come from `use` items (groups, globs, renames, `self`, `super`, `crate`), from paths of two or more segments in
expressions, types, patterns and attributes, and from `sway_things_core::…` in the front ends. A path counts for the
module that defines the item: a re-export like `outputs::MODE` (`registry::output::MODE`) is followed to
`registry::output`, also through several re-exports and best effort through globs; each edge also knows the items it
uses (`Graph::uses`), for the rules that look at items. Importing a module (`use crate::state;`) is no edge by itself;
the paths through it are. Items behind `#[cfg(test)]`, `#[cfg(doc)]` or the `test-support` feature, `tests.rs` files,
doc comments and visibilities (`pub(in crate::widgets)`) are left out. It runs with `cargo test --workspace`, offline
and without sway, in a few seconds.

The rules, in `crates/architecture/src/rules.rs`:

- **R1, layers** (`R1-layers`): a core module may use only its own and lower
  [layers](Architecture.md#layers-of-the-core); a top-level module without a layer fails its own test, and so does a
  layer table in that page that lists other modules than `CORE_LAYERS`.
- **R2, cycles**: no cycle between the top-level modules of the core (`R2-module-cycles`), and in every crate no cycle
  between modules of different units (`R2-file-cycles`). A unit is a top-level module, except in the GUI, where each
  `widgets::<x>` is one, so two pages or building blocks may not depend on each other (`cycle_unit` in `rules.rs`). A
  cycle inside one unit, like `network::agent` and `network::nm::snapshot` or `widgets::apps::autostart` and
  `widgets::apps::dialogs`, is allowed. Crate roots and the edges R1 reports are left out: every cycle through an edge
  to a higher layer ends when R1's repair moves it.
- **R7, participants** (`R7-participants`): `apply` and `generate` may not use a module of the features layer; they
  reach a feature through the participant list ([Participants](Architecture.md#participants)), so a new feature adds a
  participant rather than an arm in each of them. The uses that belong to no one feature are allowed by name, each with
  its reason (`PARTICIPANT_EXCEPTIONS` in `rules.rs`: `apply` works out a change of the bindings with `bindings::live`
  on the whole table), instead of a forwarder in `participant` that would only hide them; an entry that no longer occurs
  fails its own test. Nor may they name a key that a feature passes on from the registry (`outputs::POSITION`), which
  `rules::feature_keys` finds. `doctor` isn't under the rule: it names the features by design. A feature it doesn't look
  at needs a reason in `NOT_CHECKED`, such as that another service keeps everything itself
  (`the_checkup_looks_at_every_feature_or_says_why_not`).
- **R3, front ends** (`R3-front-ends`): `cli` and `gui` don't use the core's sway layer (`command`, `sway_config`,
  `ipc`) or the participants; they reach sway through the core's use cases
  ([Front ends](Architecture.md#layers-of-the-core)). It is checked per item, not per module: `FRONT_END_VALUES` in
  `rules.rs` names the values they may use, which talk to nothing (`command::color::Color`, `command::input::InputType`,
  `ipc::compositor::Compositor`, the types of a binding line, …, and of the seam `Sessions` and `SessionsMut`, the front
  ends' way to the stateful parts and the operations the applier lends, and `Done`), each by the module that defines it;
  an entry that is no longer defined there fails its own test. A violation names the item (`core::ipc::Client`), or the
  module for a glob import, one per using module and item. The rule also sees a client the front end never names: a path
  call from a front end to a core function whose signature (its inputs or its output) names an item of the sway layer
  outside `FRONT_END_VALUES` is a violation that names the function (`rules::front_end_calls`, on the call graph of the
  blocking analysis). Method calls on a value aren't seen, which is why `Applier::client` is crate-private: only the
  core holds a sway client.
- **R4, literals**: no string literal outside `core::registry` is a registry key (`R4-key-literals`; the keys come from
  `Registry::builtin()`): code that reads a setting by name uses the constant of the registry module that defines it, so
  a renamed key can't miss a reader. No string literal outside `core::command` spells out a hook (`sway-things hook`,
  `R4-hook-literals`), one violation per module and hook. Literals in code, attributes and macro bodies count; doc
  comments and test-only items don't. No text of `core::doctor` spells out a command to run or a line to write
  (`R4-copied-commands`): it goes into a snippet of the finding, which the app shows with a copy button.
- **R5, stand-ins** (`R5-stand-ins`): a module `stand_in` is declared behind
  `#[cfg(any(test, feature = "test-support"))]`, so the normal build never has one and the front ends' tests can use it.
- **R5, blocking**: a call graph over the functions of the four crates finds which ones block. It starts from the
  primitives that wait (`std::thread::sleep`, `read_dir`, `fsync` as `.sync_all()` or `.sync_data()`, `block_on`, a
  synchronous `std::process` call, the session lock's `wait`, and any use of `core::sway_config::files::Disk`, the real
  file system behind the parser's `Files`, which reads and lists through methods) and follows calls by path (`a::f()`,
  `Type::f()`, `Self::f()`, an imported `f()`, a function passed as a value), methods called on `self` (`self.f()`) and
  methods called on a field of `self` whose type the struct names as a type of the workspace (`self.state.save()` is
  `State::save`). On any other value (`x.f()`), the type is unknown: the call blocks if every method by that name with
  as many arguments does, of the crates the caller can use. The initializer of a `static` or a `thread_local!` (but a
  `const { … }` one) is a function of its own, named after the static, and every use of the static (`APPS.with(…)`,
  `*NAMES`, also by path) calls it: it runs on the first use, which may be any of them. What runs inside
  `gio::spawn_blocking`, `blocking::unblock` or `std::thread::spawn` doesn't count. Whole-file reads and writes without
  `fsync` are no primitives, except the reads of the user's files that may be large or on a slow file system, which
  block like one (`BLOCKING_READS` in `rules.rs`, each with what it reads: the bar's module definitions and the user's
  stylesheet, and the reads of the user's sway config for the bar), and a few fast, bounded reads of `/proc`, the state
  directory and the generated bar file don't block (`NOT_BLOCKING` in `rules.rs`, each with its reason). A core function
  has a `# Blocking` section in its docs exactly when it blocks (`R5-blocking-docs`; methods of trait impls and the
  initializers of statics are left out, the functions that use a static say it). Nothing blocks the GUI's main context:
  a GUI function that may run there (one no other GUI function calls by path, like a signal handler or a page's setup,
  or one such a function calls outside `gio::spawn_blocking`) may not use a primitive or a blocking core function, and
  no `async fn` of the core may block the executor that polls it (`R5-blocking-calls`). The command line has no main
  loop and is left out: it runs one command on an executor of its own, so a blocking call delays only that command,
  which waits for its result anyway. A core `async fn` that only it runs is still reported, and so is the command line's
  logic that moved into the core (`system::Details::for_user`). What the analysis can't see is left to the GUI tests'
  watch of the main context ([GUI](GUI-Tests.md#gui)).
- **R8, components** (`R8-components`): the GUI builds its messages, wrapping labels and controls only with their
  components ([UI Components](UI-Components.md)). Outside `widgets::text` and `widgets::placeholder`, no module makes a
  label wrap (`set_wrap(true)`, `set_wrap_mode` with a mode that breaks words or characters, `set_justify`) or names a
  sign's icon (`help-about-symbolic`, `dialog-information-symbolic`, `dialog-warning-symbolic`, `dialog-error-symbolic`,
  `dialog-question-symbolic`): it takes `text::wrapped` or a message of its kind, so every sign has the color and the
  place of its kind. Method calls are matched by name and the names in their arguments, in code and in macro bodies
  (`calls.rs`); calls that make something other than a label wrap can be allowed by name, each with its reason
  (`COMPONENT_EXCEPTIONS` in `rules.rs`), and an entry that no longer occurs fails its own test. No module names the
  class of a part of a component either (`COMPONENT_CLASSES`, such as `st-row-title`), because who does builds the
  component by hand. A control of GTK that a component of `crates/ui` stands in for (`REPLACED`: `gtk::Switch`,
  `gtk::Spinner`, `gtk::AlertDialog` and others) may not be named, and one that a component has inside (`INSIDE`: the
  password and the search field) may not be made. The baseline lists those the pages still have. `CONTROL_EXCEPTIONS`
  allows the drawer of the bar's preview, which opens as Waybar's does.
- **R9, motion** (`R9-motion`): only `ui::motion` says how long something moves, so everything moves alike and stops
  together when animations are off. Elsewhere in `ui` and `gui`, `set_transition_duration` takes no number, and a
  stylesheet takes its times from the tokens (`var(--st-move)`). A duration in a constant of its own isn't seen.
- **R10, UI library** (`R10-ui-library`): `crates/ui` uses only what `UI_LIBRARY_USES` in `rules.rs` names of the other
  crates: `core::theme` and `core::command::color::Color`. A component takes plain values and reports what the user did,
  the page does the rest. Its functions run on the main context, so R5 covers them like the GUI's. The gallery in
  `crates/ui/examples/` isn't part of this graph: a component's code never lives there.
- **R12, own parts**: `OWN_PARTS` in `own.rs` names every module of the GUI that builds something without `crates/ui`,
  with what it is. A module does when it defines a widget, draws one (`gtk::DrawingArea`), lets something be dragged
  (`gtk::DragSource`, `gtk::DropTarget`, `gtk::GestureDrag`) or has buttons that move something up and down. A new one
  fails until it is a component in the gallery or is listed there. What is only put together from components isn't seen.
- **R13, doors** (`R13-doors`): some things only one module does, because it does them right for the whole app. `ALL` in
  `doors.rs` names the calls, the module and what to use instead. D-Bus services are called only through `core::dbus`,
  so every call says how long it waits. Programs that outlive the app start only through `core::session::detached`,
  which looks whether they run. No module starts a shell. Files are written through `core::atomic`, except by the
  modules listed there.

**Ignored tests.** A test file under `crates/*/tests/` with an `#[ignore]` test must be named in a test array of
`scripts/check-integration.sh`, which runs the ignored tests in the containers
([Integration Tests](Integration-Tests.md)); otherwise it would run nowhere. Not a rule of the graph and not in the
baseline: `every_ignored_test_runs_in_the_integration_script` reads the script and the test files.

**Gallery.** Every component of `crates/ui` must be in the [Component Gallery](UI-Gallery.md): `gallery.rs` builds a
second graph, of the library and the gallery, and lists each public widget and function that the gallery neither uses by
name nor through a component that has it inside. What only a component's own module makes, such as the glass that
`loupe::pick` opens, is named in `SEEN_IN` with where it is seen, and an entry that is no longer needed fails too. The
test can't tell whether every state is shown. It isn't in the baseline either: the gallery comes first, so there is
nothing to repair later.

**Resolver.** `crates/architecture/tests/resolver.rs` runs the module graph on small fixture crates: which paths become
which edges.

**Baseline.** The violations accepted until they are repaired are in `crates/architecture/baseline.toml`, one entry per
rule and edge (`rule`, `from`, `to`) with `why`: the reason and the planned repair. The test fails on a violation that
isn't listed (with the rule, file and line, the edge and what to do), on an entry that no longer occurs (remove it) and
on an entry without a reason, so the list only shrinks. Fix a new violation by moving the dependency; add one only when
it can't be repaired in the same change:

```sh
SWAY_THINGS_UPDATE_BASELINE=1 cargo test -p sway-things-architecture
```

rewrites the file: entries that still occur keep their `why`, entries that no longer occur go, new ones get a
placeholder `why` the test refuses until it is replaced with the reason. A pull request that adds entries says why in
its description.

**Limits.** Macro bodies (`format!`, `msg!`, `glib::clone!`) are token streams, not syntax: they are scanned for `a::b`
sequences that resolve to a module of the workspace, so a path a macro builds itself is missed. Single-segment paths
(`load()` after `use crate::state::load`) count through their `use`, an item a glob brings in through the glob's module.
Resolution is by name: it doesn't tell a module from a function of the same name in another namespace. R5 knows no
types, so a method called on a value goes by its name and the number of its arguments: blocking reached only through a
method whose name one that doesn't block has as well, or one of the standard library (`OF_STD` in `blocking.rs`), is
missed. Give a method that blocks a name of its own, or call it by path (`Collection::pictures(&collection, …)`), where
it matters. A static counts as used where it is named in upper case (`APPS`) or by path, as Rust names statics; a static
named otherwise is seen only by path. Its `std::process` check is a heuristic: a function counts when it names
`std::process::Command` or `Child` and calls `.status()`, `.output()`, `.wait()` or `.wait_with_output()`.

## Fuzzing

The parsers of untrusted files with `cargo-fuzz` (`fuzz/`, `scripts/fuzz.sh`), one target each, on the stable toolchain
without a sanitizer (the parsers have no unsafe code). The sway config parser (`sway_config`): an input is a main
config, and a line `#=> PATH` in it starts a file it can include and a line `#=\| PATH` puts something there that isn't
a regular file, all in `MemoryFiles`, so the fuzzer never touches the file system. The target checks that the parser
ends without a panic, in less than 10 s and 2 GB, and within its limits (directives, text), that no file is read twice,
that nothing but a regular file is read and that every directive and diagnostic belongs to a file that was read. It
starts from the seeds in `fuzz/seeds/sway_config/` (includes, globs, cycles, variables, blocks, hostile includes) and
the sample configs of `ci/integration/` bundled with their includes, with a dictionary of the words the parser treats
specially. CI lints the fuzz crate and fuzzes each change for 60 s per target from the seeds;
`.github/workflows/fuzz.yml` fuzzes each target daily for 15 minutes with the corpus kept in the Actions cache and
minimized, uploads what it finds, and opens a Bug issue per crash signature (the parser, and where it panicked, or
timeout or out of memory) with the minimized input as base64 and hex, or comments on the open issue with that title. The
WireGuard file reader (`wireguard`) gets `.conf` files from `fuzz/seeds/wireguard/`; the target checks that it ends
without a panic, lists no ignored key twice, and that the form's key check and the public key agree on what a key is.
The kanshi config reader (`kanshi_config`) gets a config and copies each profile as Sway Things does; the target checks
that the copy is read as that one profile again. The import (`settings_import`) gets an export; the target checks that
what it takes is exported and imported again without a change. The report job alone may write issues, and the input
reaches the issue only as base64 and hex.

## Test quality

How good the tests are, measured weekly by `.github/workflows/quality.yml` with `scripts/quality.sh`; never on a pull
request and never a gate on a number, since both measures point to gaps rather than set targets:

- **Mutation testing** (`cargo-mutants`) changes the core's code one small mutation at a time (a return value, an
  operator, a deleted statement) and runs its tests; a mutant the tests still pass on is code whose result no test
  checks. The core has about 12,600 mutants (the stand-ins left out), too many for one week, so they are split into 12
  slices tested in turn, each in 4 parallel jobs: the whole core every 12 weeks. Each week also tests the mutants in the
  lines of the core changed on `main` in the last 7 days, in a random order, so a week of many changes is sampled across
  its files when the job reaches its limit. A job stops after 5 hours and keeps what it tested. The test binaries run
  with at most 8 GiB of memory and files of at most 1 GiB (`prlimit`), so a mutant that makes a loop allocate or write
  without end aborts its own tests and counts as caught, rather than filling the runner and losing the job's results.
  The report lists these mutants once more on their own, found by the allocation failure or the file size signal in
  their logs. The mutants are built with line tables only rather than full debug info, which more than halves the build
  directory (about 3 GB rather than 7). Each job notes the free memory and disk once a minute in `resources.tsv` with
  its results and logs the lowest.
- **Coverage** (`cargo-llvm-cov`) of the workspace's tests that run anywhere (`cargo test --workspace`), without the
  stand-ins: an HTML report and a summary. The tests that need sway, a display or the stand-ins' services run only in
  the containers, so the code they test shows as uncovered here.

Each run's report job opens an issue of its own, _Weekly test quality report of_ and the date, with the missed and
timed-out mutants, those that hit a limit, and the files with the least coverage, and assigns it to the repository's
owner; the full results are the run's artifacts. A part whose job failed before it wrote anything still gets its
section, saying it has no results. Locally, run a slice or the changed lines with `scripts/quality.sh mutants …` (it
needs the temporary directory outside `$HOME`, which a doctor test expects, and several GB in it) or the coverage with
`scripts/quality.sh coverage DIR`.

The [stats page](Website.md#repository-stats) charts the coverage and the mutants of every run from these artifacts
(`website/src/stats/collect/quality.mjs`). It reads the artifacts' names, `summary.txt`, `what` and
`mutants.out/outcomes.json`: a change to them changes that collector too.

### Triaging a report

The report is assigned to the maintainer, who triages it as soon as possible after it opens. A missed mutant is a lead
for a test, not a target, so each finding is checked in the code at the run's commit, not by its name alone.

The report keeps the issue type Maintenance and the label `area:ci` the workflow gives it, and gets no Effort and no
milestone. It only collects its sub-issues, which have their own: a milestone on both would count the same work twice,
and how much work it is shows only after the triage.

- **Worth a test:** logic that runs without a daemon, a program or a display: readers and parsers, checks of values,
  layouts, descriptions and texts, file formats, and loops whose mutants time out or hit a limit where no test reaches
  the loop. The mutants are tested only with the tests that run anywhere, so a test against a stand-in in the containers
  can't catch them.
- **Left as they are**, and skipped in `.cargo/mutants.toml` with a comment that says why, so the next turn of the slice
  doesn't report them again: the wrappers around a daemon or program (the D-Bus clients, CUPS, SANE, PulseAudio and the
  like), the checks whether a program is installed, `Display` and `Error::source` impls, fallbacks in data tables, paths
  in the runtime directory, process lookups and code that only talks to sway over IPC. `exclude_re` skips a whole kind
  or a single function. A timeout in a loop the tests do reach and the 0 % GUI files and daemon clients in the coverage,
  which only the container tests run, need no skip.
- **Test issues:** one per area (a page or a module), not one per mutant, from the Refactoring Request form with the
  issue type Maintenance and a title that starts with "Test". Each lists its mutants as `path:line` and the mutation,
  with the commit the lines are as of, says why a broken line would go unnoticed, and names the tests that make every
  mutant fail. It gets `area:core` and its page's label, the next milestone and an Effort, and is linked to the report
  as a sub-issue.
- **A problem of the measurement itself**, a job that crashed, a part without results or changed lines that were missed,
  is a Bug of its own, also a sub-issue, with a milestone and an Effort like any other issue.
- **The triage comment** on the report names the sub-issues with a few words each, any problem of the measurement, and
  what this triage skipped.

The test issues of a report can be resolved together in one pull request, a commit per issue. The report is closed once
all its sub-issues are.

## Performance

Measured by hand, on the machine the numbers are about, never in CI: a runner's disk says nothing about the users'.

- **Saving:** `scripts/bench-save.sh` times `Applier::persist` (the settings files, the history snapshot, the generated
  files and the manifest, each written with `fsync`) and the reads of the settings files, and prints the median, the
  90th and 99th percentile and the maximum of each. It runs the ignored test `apply::bench` of the core in a directory
  of its own under `~/.cache/sway-things-bench`, on the file system the settings live on (`/tmp` is often a tmpfs, where
  `fsync` costs nothing), and removes it; it starts no sway and touches none of the user's files. `--load` writes a
  large file next to it meanwhile, as a copy or a download would, so that `fsync` has to wait; `--runs N` and
  `--release` set the number of saves and the build.
- **The main context of the app:** `SWAY_THINGS_LOG_STALLS=<ms> just gui` logs each moment the window was blocked that
  long, with the operation that ran, the pages read from disk and what blocked: building a page, the layout or the
  drawing of a frame ([UI Architecture](UI-Architecture.md)); `SWAY_THINGS_MEASURE_CHANGED` in a debug build times the
  model's `changed` and its callbacks. The `performance` group of the GUI tests prints the major page faults of each
  step.

## Install

`scripts/check-install.sh`, in the Debian 13 container: for the default `PREFIX=/usr/local` and for `/usr` as packages
use it, builds and installs into a temporary `DESTDIR`, compares the installed files with the expected list, validates
desktop entry and metainfo together (`appstreamcli validate-tree`), the man pages (`groff` without warnings) and the
completions (`bash -n`, `zsh -n`, `fish --no-execute`), then uninstalls and finds no file left, and checks that an
install for another `PREFIX` than the build's is refused.

## Man pages and completions

`crates/cli-docs` generates them (`scripts/update-cli-docs.sh`), and its tests run with `just test`: the committed files
in `data/man/` and `data/completions/` are exactly what it writes (`tests/fresh.rs`); it writes a man page per command,
the extra sections of `sway-things.1` and the completions of each shell (`tests/generate.rs`); and the man page of
`sway-things-gui` describes the arguments the app reads, its links and `--version` (`tests/gui.rs`).
