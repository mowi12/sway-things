# Testing

> Part of the [architecture](Architecture.md). Which tests exist and where they run.

`just test` (`cargo test --workspace --locked`) runs the unit, golden-file, command-line, translation, architecture, man
page and doc tests on any machine; it skips the tests that need a running sway, a display or the stand-ins for D-Bus
services, the sound server and CUPS. Those run with `scripts/check-integration.sh`, in the containers of
`ci/containers/`, never on the host. `just check` and `just check-all` run every check
([CONTRIBUTING](../CONTRIBUTING.md#checks)).

This page has the tests that run anywhere: unit, command line, golden files, translations, architecture, fuzzing,
install, and man pages and completions. The tests that need sway have pages of their own:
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
  reset, the hook)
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
  answers (a length, chunked, interim, cut off, garbage), where CUPS is found (local only; its socket while it exists,
  else `localhost:631`), a socket without access told apart from a CUPS that is off, printers and jobs from their
  attributes (reasons, supplies, colors, names cleaned), state in words, queue names made from a model, addresses typed
  by the user, Avahi's TXT records and service URIs, the test page's cross-reference table, the group to suggest when
  CUPS refuses a change (the first of `lpadmin`, `wheel` and `sys` that exists), and the user's default from
  `~/.cups/lpoptions`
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

`crates/architecture` (dev only, no default member) parses the sources of `core`, `cli` and `gui` with `syn` and builds
their module graph: one node per module file or inline `mod`, one edge per module whose items another one uses. Edges
come from `use` items (groups, globs, renames, `self`, `super`, `crate`), from paths of two or more segments in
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
  fails its own test. `doctor` isn't under the rule: it checks every feature by design, one file per feature in
  `doctor/`.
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
  comments and test-only items don't.
- **R5, stand-ins** (`R5-stand-ins`): a module `stand_in` is declared behind
  `#[cfg(any(test, feature = "test-support"))]`, so the normal build never has one and the front ends' tests can use it.
- **R5, blocking**: a call graph over the functions of the three crates finds which ones block. It starts from the
  primitives that wait (`std::thread::sleep`, `read_dir`, `block_on`, a synchronous `std::process` call, the session
  lock's `wait`, and any use of `core::sway_config::files::Disk`, the real file system behind the parser's `Files`,
  which reads and lists through methods) and follows calls by path (`a::f()`, `Type::f()`, `Self::f()`, an imported
  `f()`, a function passed as a value) and methods called on `self` (`self.f()`). The initializer of a `static` or a
  `thread_local!` (but a `const { … }` one) is a function of its own, named after the static, and every use of the
  static (`APPS.with(…)`, `*NAMES`, also by path) calls it: it runs on the first use, which may be any of them. What
  runs inside `gio::spawn_blocking`, `blocking::unblock` or `std::thread::spawn` doesn't count. Whole-file reads and
  writes are no primitives, except the reads of the user's files that may be large or on a slow file system, which block
  like one (`BLOCKING_READS` in `rules.rs`, each with what it reads: the bar's module definitions and the user's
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
- **R8, components** (`R8-components`): the GUI builds its messages and wrapping labels only with their components
  ([UI Components](UI-Components.md)). Outside `widgets::message`, `widgets::text`, `widgets::badge` and
  `widgets::placeholder`, no module makes a label wrap (`set_wrap(true)`, `set_wrap_mode` with a mode that breaks words
  or characters, `set_justify`) or names a sign's icon (`help-about-symbolic`, `dialog-information-symbolic`,
  `dialog-warning-symbolic`, `dialog-error-symbolic`, `dialog-question-symbolic`): it takes `text::wrapped` or a message
  of its kind, so every sign has the color and the place of its kind. Method calls are matched by name and the names in
  their arguments, in code and in macro bodies (`calls.rs`); the calls that make something other than a label wrap are
  allowed by name, each with its reason (`COMPONENT_EXCEPTIONS` in `rules.rs`: the clock's spin button that wraps
  around, the text view of a bar script), and an entry that no longer occurs fails its own test.

**Ignored tests.** A test file under `crates/*/tests/` with an `#[ignore]` test must be named in a test array of
`scripts/check-integration.sh`, which runs the ignored tests in the containers
([Integration Tests](Integration-Tests.md)); otherwise it would run nowhere. Not a rule of the graph and not in the
baseline: `every_ignored_test_runs_in_the_integration_script` reads the script and the test files.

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
Resolution is by name: it doesn't tell a module from a function of the same name in another namespace. R5 follows a
method called on `self` (`self.f()` is `Self::f`), but no other method call (`x.f()`, `self.field.f()`): its receiver is
unknown without types, and going by the method's name alone would tie every `.list()` or `.get()` to whichever types of
the workspace have one, so blocking reached only through such a method is missed; call it by path
(`Collection::pictures(&collection, …)`) where it matters. A static counts as used where it is named in upper case
(`APPS`) or by path, as Rust names statics; a static named otherwise is seen only by path. Its `std::process` check is a
heuristic: a function counts when it names `std::process::Command` or `Child` and calls `.status()`, `.output()`,
`.wait()` or `.wait_with_output()`.

## Fuzzing

The sway config parser with `cargo-fuzz` (`fuzz/`, `scripts/fuzz.sh`), on the stable toolchain without a sanitizer (the
parser has no unsafe code): an input is a main config, and a line `#=> PATH` in it starts a file it can include and a
line `#=\| PATH` puts something there that isn't a regular file, all in `MemoryFiles`, so the fuzzer never touches the
file system. The target checks that the parser ends without a panic, in less than 10 s and 2 GB, and within its limits
(directives, text), that no file is read twice, that nothing but a regular file is read and that every directive and
diagnostic belongs to a file that was read. It starts from the seeds in `fuzz/seeds/` (includes, globs, cycles,
variables, blocks, hostile includes) and the sample configs of `ci/integration/` bundled with their includes, with a
dictionary of the words the parser treats specially. CI lints the fuzz crate and fuzzes each change for 60 s from the
seeds; `.github/workflows/fuzz.yml` fuzzes daily for 15 minutes with the corpus kept in the Actions cache and minimized,
uploads what it finds, and opens a Bug issue per crash signature (where it panicked, or timeout or out of memory) with
the minimized input as base64 and hex, or comments on the open issue with that title. The report job alone may write
issues, and the input reaches the issue only as base64 and hex.

## Test quality

How good the tests are, measured weekly by `.github/workflows/quality.yml` with `scripts/quality.sh`; never on a pull
request and never a gate on a number, since both measures point to gaps rather than set targets:

- **Mutation testing** (`cargo-mutants`) changes the core's code one small mutation at a time (a return value, an
  operator, a deleted statement) and runs its tests; a mutant the tests still pass on is code whose result no test
  checks. The core has about 12,600 mutants (the stand-ins left out), too many for one week, so they are split into 12
  slices tested in turn, each in 4 parallel jobs: the whole core every 12 weeks. Each week also tests the mutants in the
  lines of the core changed on `main` in the last 7 days, in a random order, so a week of many changes is sampled across
  its files when the job reaches its limit. A job stops after 5 hours and keeps what it tested.
- **Coverage** (`cargo-llvm-cov`) of the workspace's tests that run anywhere (`cargo test --workspace`), without the
  stand-ins: an HTML report and a summary. The tests that need sway, a display or the stand-ins' services run only in
  the containers, so the code they test shows as uncovered here.

The report job comments the missed and timed-out mutants and the files with the least coverage on the open issue _Weekly
test quality report_, or opens one; the full results are the run's artifacts. Turn the findings worth a test into issues
of their own and close the report, and the next one opens a new issue. A part whose job failed before it wrote anything
still gets its section, saying it has no results. Locally, run a slice or the changed lines with
`scripts/quality.sh mutants …` (it needs the temporary directory outside `$HOME`, which a doctor test expects, and
several GB in it) or the coverage with `scripts/quality.sh coverage DIR`.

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
