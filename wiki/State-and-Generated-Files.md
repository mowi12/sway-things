# State and Generated Files

> Part of the [architecture](Architecture.md). Where Sway Things keeps its settings and history, how it watches and
> writes them, the results that may fail, and the files it generates for sway and the other tools.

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
├── bar-trial.json         # only while a new bar waits to be kept: the bar before and the new one
├── ui.toml                # which sections are collapsed and how colors are written (app state, not a setting)
├── wallpaper/             # links to the current picture of each output's collection: all, output-<id>;
│                          #   before/: the pictures shown before them
└── history/               # snapshots of the settings files (restore, undo)
    └── 20261110T142355Z/  # both files as they were before a save, named after the UTC time
        ├── settings.toml
        ├── settings.d/<hostname>.toml
        ├── bar.jsonc      # the items of the bar
        └── bar-since, bar-replaced  # only with a bar: since when it was in use, replaced as a whole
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
  settings whose value in effect changed, for the GUI and the generators. The file on disk wins: where it has another
  value than before, a change of that setting that wasn't saved yet is dropped and is among the changed settings; the
  other unsaved changes stay. Whatever doesn't fit the registry is reported with file and key, never silently dropped,
  and the rest still loads: unknown keys, values of the wrong type or out of range, entries of `device` that aren't
  device identifiers, of `display` that can't name an output, of `collection` that aren't collection names, of
  `workspace` that can't name a workspace or of `app_rule` that can't name an app, and settings in such a table that
  can't be set for it. A list whose own check refuses some items keeps the others (`Setting::fitting_items`), so one
  refused environment variable doesn't take the rest with it. The lines stay in the file. A save only changes the lines
  of the settings that changed; comments, order, formatting and unknown keys survive.
- **Schema version:** a top-level `version = 1` key, for migrations. A file without it loads as version 1, and the first
  save adds the line. A file with another version, a syntax error or one that can't be read is reported and left alone:
  nothing in it is in effect, and it is never written. The other file keeps working.
- **Saving needs the include line:** `State::save` takes the write permission that only an active
  [include status](Reading-Sway.md#include-detection) hands out. Loading, changing values in memory and reading need
  none.
- **Several writers:** the app, a command and the hooks may save at the same time, and the user edits files by hand. A
  save (`shared`) takes the lock of the directory, reads the file again, and puts only its own changes on top of what is
  there now, so none undoes what another one wrote; for a setting both changed, the last save counts. That holds for the
  settings, for `displays.toml` (per combination) and for `bar.jsonc` (per module and option); the pictures a collection
  showed before are changed under the lock too. `Applier::persist` holds the lock of the state directory from reading
  the settings to the last generated file (`State::start_saving`), and sends to the session what others changed. Each
  generated file is recorded in the manifest as soon as it is in place. The lock is `flock` on the directory itself, so
  no lock file lies next to the user's files; a save waits for it at most ten seconds. A file that can't be read as
  settings any more, such as one half edited, is never written over.
- **Atomic saves:** a changed file is written to a temporary file next to it and renamed over it (`atomic`). If the file
  is a symbolic link (into a dotfiles repository), the link stays and its target is replaced, or created if it isn't
  there yet. The permissions of a replaced file stay, and `history/` is only for the user. The temporary name carries
  the process id; a file of that name left by a crashed process is removed first, so it never blocks a save. Every write
  is synced to the disk (`fsync`) with its directory, so a power loss leaves the old or the new file. Loading is
  synchronous (`std::fs`): two small files, well under a millisecond even while the disk is busy. Saving is not: `fsync`
  waits as long as the disk is busy, about 30 ms per save on an idle encrypted btrfs on NVMe and up to 0.8 s while a
  large file is written (`scripts/bench-save.sh`, [Testing](Testing.md#performance)). So `Applier::persist` writes the
  settings files (`State::save_unblocked`), the generated files and the manifest, waybar's files and kanshi's on the
  blocking pool, and the app's main context stays free; the CLI awaits the same functions. `atomic::create_new` stages
  the same way but links the file into place, which fails if something appeared there meanwhile, for the files of other
  programs that may only be created, never replaced
  ([Apps and autostart](Backends-Desktop-Integration.md#apps-and-autostart)).
- **App preferences** (accent source, safety-net timeout, editor command, …) live under `[app]` and are ordinary
  registry entries.
- **Export and import:** one file with the settings of both files ([below](#state)). The commands are `export` and
  `import` ([Command Line](Command-Line.md)), and the page About has both.
- **History:** before a save replaces anything, both files and the bar's items (`bar.jsonc`) as they are on disk go to
  `history/` as one snapshot, also if they were changed outside in the meantime. A snapshot is named after its time in
  UTC (`YYYYMMDDTHHMMSSZ`, written and read with `jiff`), with a counter (`-02`) for more than one in a second. A
  snapshot equal to the newest one is skipped, and the newest 50 are kept. The snapshots of the last ten bars in use
  stay longer: of bars that were in use for ten minutes or that another one replaced as a whole, so changes on other
  pages don't push them out (`state/bars.rs`). Two small files of a snapshot say so, `bar-since` and `bar-replaced`.
  `State::earlier_bars` lists them, without the one set up now. A change of the bar writes the items first and the
  settings a moment later; both are one snapshot. If the snapshot can't be written, nothing is replaced. A settings file
  that isn't text is copied to `unreadable-settings.toml` beside the history before an import replaces it. Restoring a
  snapshot loads both files from it, comments and unknown keys included (a file that didn't exist then becomes empty),
  and is written by a normal save, which takes a snapshot in turn, so a restore can be undone. A snapshot of a file that
  can't be loaded can't be restored. `State::differences` says what restoring a snapshot would change, value by value,
  without changing anything. About & Maintenance and `sway-things history` offer the snapshots; a restore goes through
  the safety net as a whole ([Applying Settings](Applying-Settings.md#restore-and-import)).
- **Export and import** (`state/transfer.rs`): `State::export` writes both files as one TOML file, a comment with the
  time and the host name, `version`, the shared file's settings under `[shared]` and the overlay's under `[host]`,
  without their comments. `State::import` replaces both files with such a file like a restore: `[shared]` becomes
  `settings.toml`, `[host]` this machine's overlay. Each part is built again from what loads, so a key the registry
  doesn't know or a value that doesn't fit is left out and reported; a file of another `version`, or one that isn't
  TOML, is refused and nothing changes. A file that isn't such an export is refused (`StateError::NotAnExport`), since
  an import replaces everything. Before an import or a restore, the app and the CLI list the changes that bring commands
  first and in full (`Setting::runs_commands`: a setting whose value decides what runs has to say so in the registry).
  No text setting takes control characters, and only JSON takes line breaks (`Holds`).
- **Backups:** we never write user files, so we never need to back them up. `history/` covers our own state.
- **Window state:** `ui.toml` lists the collapsed sections by page id and section id (the English section title in
  lowercase words joined by dashes, `focused-tab-title`), version 1. The Bar page also lists its folded lanes
  (`lane/start`, `lane/center`, `lane/end`) and groups (by their name, `group/audio`); a section id has no `/`, so they
  never meet. It is UI state, not a setting, so it lives per machine next to the history and never in `settings.toml` or
  the host overlay, and dotfiles diffs stay clean. The app writes it atomically on each collapse or expand while
  `app.remember_collapsed_sections` is on, also while read-only, off the main context and one write at a time (a change
  during a write is written after it, the newest wins); a missing or broken file means every section is expanded, and
  unknown page or section ids are ignored (`ui_state::UiState`). `color_format` (`hex`, `rgb` or `hsl`) is how the color
  picker wrote colors last. It is remembered whether or not the sections are.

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
├── 80-hooks.conf          # hook gsettings, clipboard, night-light, style, idle, timezone; the lid's bindswitch lines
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
  _Generated Config_ and `sway-things show-generated` display; `on_disk` reads the files as they are, with their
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
([Environment](Backends-Desktop-Integration.md#environment)), and how each program lets us set something without
touching the user's files.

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
