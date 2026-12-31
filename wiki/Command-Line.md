# Command Line

> Part of the [architecture](Architecture.md). The `sway-things` binary: its commands, the doctor, and the hooks that
> replace a daemon.

## Commands

`crates/cli/` is the `sway-things` binary. `src/lib.rs` runs a command on a `Session` (an `Applier` and the
`IncludeStatus`), so the tests run it in-process; `src/main.rs` only parses the arguments (clap) and opens the user's
session with `Applier::open`, the same start as the app: settings and generated files in their usual places, the running
sway or, without one, the installed `sway`, and the main config sway loaded or would find, with its include status read
and followed and the displays' owner (sway or kanshi) detected: `Applier::open` returns a ready applier (`Opened`), and
the app's include watch starts from the status it read (`IncludeWatch::starting_from`). `doctor` starts on its own so it
works where that fails, and `open` needs none of it. After `set`, `reset` and `night-light`, `Applier::after_change`
runs what follows the change in the session (the clipboard history's watcher, the night light's tool, swayidle, the
timers of the wallpaper collections; [Applying Settings](Applying-Settings.md)), and the command line reports each
`Done` on stderr.

The man pages (`data/man/`, one per command plus `sway-things-gui.1`) and the shell completions for bash, zsh and fish
(`data/completions/`) are generated from these clap definitions by `crates/cli-docs` and committed, like the translation
template. `sway-things.1` adds the exit status, the environment variables, the files and related pages. The completions
are static: commands, options and the files of `show-generated` complete, setting keys don't.
`scripts/update-cli-docs.sh` regenerates them, and a test (`crates/cli-docs/tests/fresh.rs`) fails while they are out of
date. The page of the app comes from a small clap command that only describes the link argument; a test keeps it in line
with what the app reads.

| Command | What it does |
| --- | --- |
| `get [<key>] [--device <id> \| --collection <name> \| --workspace <name> \| --app <id>] [--json]` | what a row of the app shows (`SettingView`, see [Settings registry](Settings-Registry.md#settings-registry), with `apply::in_effect` like the app: while kanshi sets up the displays, the value the connected displays share and no sway line): the value in effect and where it comes from (`settings.toml`, `settings.d/<host>.toml`, the user's config with file:line, or the default), and the user's line that wins over a stored value. Without a key, every stored value, those of each device, display, collection, workspace and app under it. |
| `set <key> <value> [--device <id> \| --collection <name> \| --workspace <name> \| --app <id>] [--host \| --shared] [--yes] [--overwrite]` | the change through the `Applier`, then `persist` at once. A new value goes to the [default file](State-and-Generated-Files.md#state) of the setting unless `--host` or `--shared` says otherwise (`Applier::move_to`). |
| `reset <key> [--device <id> \| --collection <name> \| --workspace <name> \| --app <id>] [--yes] [--overwrite]` | removes the stored value and sends the value of the user's config where a line there sets it, with the other settings of that line, as a page reset does; else the default. A risky setting is reset through the safety net like `set`, with the value from the user's config if it sets one. |
| `wallpaper next [--device <id>] [--due]` | the next picture of a [collection](Backends-Desktop-Integration.md#wallpaper-collections), for one display by its identifier or in a session by its name, now; with `--due` (run by the timer) only when its time has come, and without a session it stops the timer. |
| `show-generated [<file>]` | the generated files as `persist` would write them, without writing; without a file, every file with content under a `# ==> <path> <==` line. |
| `history [--json]` | the snapshots of the settings files, newest first: id, local time and how many settings differ from now (`--json`: every difference with its value now and then). |
| `history restore <id> [--yes]` | prints what changes (`Section key: now → then`), then restores the snapshot behind the safety net, as for a risky setting: kept with the terminal's countdown, at once with `--yes`, refused without a terminal or `--yes`; without a session it is stored at once. The save takes a snapshot first. |
| `export [<file>]` | the settings as one file ([Export and import](State-and-Generated-Files.md#state)), to the file or to stdout. |
| `import <file> [--yes]` | replaces both settings files with an exported file, like `history restore`; what Sway Things doesn't know is left out with a warning. |
| `open [<link>]` (also `sway-things` without a command) | starts the app, or brings the running window up, at a [deep link](Settings-Registry.md#settings-registry): a page id or a setting key. It checks the link first and lists the valid page ids or the keys closest to an unknown key; then it starts `sway-things-gui [<link>]` in a process group of its own, with stdin closed, and returns at once. It reads neither the settings nor sway. The app is the one `SWAY_THINGS_GUI` names, the one next to `sway-things`, or the first in `PATH`. |
| `notifications dnd [on\|off\|toggle]`, `notifications status\|test\|import-swaync [<file>]` | Do Not Disturb of the daemon that runs (prints `on` or `off`), which daemon runs, a test notification, and the user's swaync config read into the settings ([Notifications](Backends-Session-Tools.md#notifications)). |
| `doctor [--fix [--overwrite]] [--json]` | why settings might not take effect, section by section ([Doctor](#doctor)); `--fix` writes the generated files that are missing or out of date, with `--overwrite` also those changed outside. |
| `hook <gsettings\|displays\|workspaces\|mirror\|new-display\|lid\|wallpaper\|waybar\|clipboard\|night-light\|style\|idle\|timezone\|launch\|autostart\|notification-daemon\|notification-click\|panel\|quick>` | the glue that generated config runs at login, on reload and on hotplug, so nothing has to keep running ([No daemon](#no-daemon-the-cli-as-a-hook)). |
| `screenshot region\|window\|display\|all` | takes a screenshot as Screenshots & Clipboard says ([Backends](Backends-Session-Tools.md#screenshots-clipboard-and-recording)); the screenshot keys run it. |
| `record [region\|display]` | stops the recording Sway Things started, or starts one; without an argument, what the page says. The recording key runs it. `--stop` only stops one. |
| `clipboard pick\|clear` | shows the clipboard history in the launcher and copies the entry picked again, or empties the history. |
| `brightness get\|set <N>%\|up\|down [--device <name>]` | prints the brightness of the screen's backlight in percent (`auto` for a keyboard light in its automatic mode, where `up` and `down` fail), or sets it through logind, in steps of 5 % for `up` and `down`; never below 1 % for a backlight. `--device` names a backlight or keyboard light by its sysfs name. It reads neither the settings nor sway ([Brightness](Backends-Session-Tools.md#brightness-and-night-light)). |
| `power-profile get\|set <power-saver\|balanced\|performance>` | prints the active power profile of power-profiles-daemon (and why performance is reduced, on stderr), or switches to one the computer offers; a profile it doesn't offer is a usage error. It reads neither the settings nor sway ([Power](Backends-Services.md#power)). |
| `night-light on\|off\|toggle` | stores the night light's switch as `set night_light.enabled` does, then has its tool follow it ([Night light](Backends-Session-Tools.md#brightness-and-night-light)); for a key or a bar module. |

- **`--color auto|always|never`** (global, `colorchoice-clap`) decides colors; `auto` colors only a terminal and follows
  `NO_COLOR`, `CLICOLOR` and `CLICOLOR_FORCE` (anstream). Only `doctor` colors its report so far; the other commands
  take the flag and print as before.
- **Values** are typed as `Kind::parse` reads them and `Value`'s `Display` writes them: `true`/`false`, a number, a
  choice's id, `#rrggbb` or `#rrggbbaa`, any text, and a list as its items separated by commas (`us,de`, like
  `xkb_layout`; empty items at the end are dropped, those before others stay: `,nodeadkeys`). A list with a comma in an
  item is printed, and can be typed, as a JSON array. An empty text is an empty list. A value may start with `-`.
- **`--json`** gives an object per setting: `key`, `device`, `value` (a boolean, a number, a list of strings, or a
  string), `source` (`kind`: `shared`, `host`, `config` or `default`, with `file`, `line` and `for_type` where they
  apply), `line` (the sway line), `overridden_by` (`file`, `line`), `unsupported` and `missing` (the programs it needs
  that aren't installed). Without a key, an array.
- **Missing programs:** `set` stores a setting whose program isn't installed and warns that it does nothing without it,
  with the command that installs it; `get` says _Requires swaylock_.
- **Risky settings:** in a terminal (stdin and stderr), `set` and `reset` try the value, ask `Keep? [y/N]` on stderr
  with the seconds left and keep it only on `y`; anything else, the end of input, `Ctrl+C`, a closed terminal or the
  timeout reverts it. Without a terminal they refuse unless `--yes` is given
  ([safety net](Applying-Settings.md#risky-settings-safety-net)).
- **Read-only:** while the [include line](Reading-Sway.md#include-detection) is missing, `set` and `reset` print the
  explanation with the line to add and change nothing; `get`, `show-generated` and `doctor` work, and `doctor --fix`
  writes nothing.
- **Writing:** a generated file that was changed outside is left alone and reported. The settings are saved, what
  follows the change in the session runs, and `doctor --fix --overwrite` replaces the file. If nothing of the change
  belongs in that file, it is only a warning. When sway rejects a generated file, each rejected line is shown with the
  settings it comes from. Problems in the settings files are warnings on stderr.
- **Output that can't be written:** a command runs to its end whatever happens to its output; each stream keeps its
  first write error (`Stream`). A closed pipe (`sway-things get | head`) ends with the command's own exit code and no
  message; any other error on stdout (a full disk) is said on stderr and exits with 1.
- **Exit codes:**

  | Code | Meaning |
  | --- | --- |
  | 0 | done |
  | 1 | failure: sway rejected a command or a generated file, a file can't be read or written, no sway to ask, the app can't be found or started, the output can't be written; for `doctor`, `--fix` couldn't write |
  | 2 | usage: wrong arguments, an unknown key or page, a value the setting doesn't take, `--device` for a setting that isn't per device |
  | 3 | read-only: the include line is missing |
  | 4 | refused: a risky setting without a terminal or `--yes`, a change that wasn't kept, a setting the compositor doesn't support, a lockout, a generated file changed outside and not overwritten |
  | 5 | problems: `doctor` ran and found at least one problem, also after `--fix` |

### Doctor

`crates/core/src/doctor/` checks everything between a stored value and sway, for `sway-things doctor` and the Checkup on
About & Maintenance. `Checkup::diagnose` reads and validates, and writes nothing. It returns a `Diagnosis`: a list of
findings, each with a severity (`ok`, `warning`, `problem`), a stable code, a message, details, a hint how to fix it,
the commands and lines the hint speaks of (`Snippet`: the app shows each with a copy button, `doctor` on a line of its
own), the file and line, the setting and device where they apply, and what `--fix` does about it. `Checkup::for_user`
gathers what the user's own checkup looks at besides the settings: the outputs of the running sway, who sets up the
displays and kanshi's files, the notification daemon, the `$PATH` the hooks run from, GSettings, the XDG directories and
systemd, the scanners and the portals, off the executor where it reads files or runs programs; what isn't there (a
session, a session bus, a companion tool) is left out. A checkup built field by field, as the tests build it, looks only
at what it is given. The CLI passes the compositor, the settings and the include status it found and renders the
diagnosis; `doctor::report` turns it into lines of styled spans (heading, status word, path, command, summary), which
the CLI colors on a terminal and the app copies as plain text, so both print the same report.

| Section | Codes | What is checked |
| --- | --- | --- |
| Compositor | `session`, `no_session`, `session_unusable`, `installed_unsupported`, `version_unknown`, `sway_missing` | the running sway or SwayFX (`GET_VERSION`), or without a session the installed one (`sway --version`) |
| Sway config | `main_config`, `no_config`, `include_active`, `include_not_last`, `include_partial`, `include_unknown`, `include_missing`, `config_diagnostic`, `kanshi_include_missing`, `kanshi_file_foreign`, `kanshi_profile_overlap`, `hook_program`, `swaybg_command`, `notification_daemon`, `no_notification_daemon`, `two_notification_daemons`, `mako_include_missing`, `swaync_not_handed_over`, `swaync_own_config_unused` | the main config in use, the [include status](Reading-Sway.md#include-detection) (with the instructions while read-only, and up to ten of the user's lines after the include if it isn't last), and the parser's diagnostics: unreadable file, not a regular file, unresolved include, include not found, …; kanshi's config without the include of our profiles, a foreign file in their place, a profile of the user's that comes first for a combination we remember ([Outputs](Outputs.md)); whether sway and kanshi can run this `sway-things` for the hooks; the [notification daemon](Backends-Session-Tools.md#notifications) that runs and what starts it, none running and none started, two started, none running while one is D-Bus-activatable (ok), mako's config without our include (or with it after a `[section]` or written as mako refuses it) while mako is chosen or something is set for it, the config of a mako started with `-c` checked instead, swaync running without our files (by its command line) while something besides the start is set for it, swaync on our files while a config of the user's was never imported (only with a session bus); and, while a wallpaper is stored, a `swaybg_command` of the user's that starts no program (`-`) or one that can't be found, so the wallpaper isn't drawn |
| Settings files | `settings_loaded`, `settings_unusable`, `settings_entry`, `setting_skipped`, `setting_not_copied`, `tool_missing`, `history_twice`, `lid_bound_twice`, `lid_docked`, `night_light_not_running`, `idle_not_running`, `osd_not_running`, `screen_not_locked`, `theme_missing` | files that can't be used (problem), entries that are ignored (warning), stored settings that are a comment in the generated file because the compositor doesn't support them, stored values GSettings can't take ([GSettings](Backends-Desktop-Integration.md#gsettings)), a setting that is on, or a stored wallpaper, while a program it needs isn't installed (problem, with what installs it), the clipboard history on while the user's config starts one of its own (warning), and the lid's switch on while the user's config binds the lid itself or logind acts when the lid closes with another display on (warnings). In a session also the night light or the idle handling that is on but doesn't run, with who starts another one or the command that starts it, keys for an on-screen display without its server, why the screen wasn't locked when it last should have been, and a theme that is set but not installed |
| Generated files | `file_current`, `file_not_needed`, `file_missing`, `file_out_of_date`, `file_edited`, `file_foreign`, `file_unreadable`, `file_unchecked`, `file_valid`, `file_invalid`, `validation_skipped`, `bar_file`, `bar_waybar_missing`, `bar_icon_font_missing`, `bar_running`, `bar_other`, `bar_unit_enabled`, `bar_unit_drop_in` | each file against the manifest and what `generate` gives now, and each file of Sway Things on disk through `sway --validate` (the generators' `Validate`), with the settings behind a rejected line while the file is up to date; while a bar is set up here, the files for waybar, whether waybar is installed and runs them, an icon font the bar needs that isn't installed, a swaybar of the user's next to ours, and waybar's systemd unit enabled or a drop-in of it left over ([Bar](Backends-Bar.md#bar)) |
| Conflicts | `no_conflicts`, `config_wins`, `config_back_at_login`, `config_line_dead` | for each stored value, the user's line that wins over it (warning), those for one input device that decide again at login (warning) and those it makes dead (ok), with file:line |
| Apps & Autostart | `desktop_sway`, `desktop_not_sway`, `apps_file`, `autostart_runner`, `autostart_no_runner`, `autostart_twice` | while default apps are chosen, whether `XDG_CURRENT_DESKTOP` names sway (a warning with how to set it if not); a file of the page that can't be written (problem); what runs the XDG autostart entries, with everything that starts at login as details, a warning when entries would start but nothing runs them (with the runner to choose) or when two things do. Only for the user's own checkup, not in tests ([Apps and autostart](Backends-Desktop-Integration.md#apps-and-autostart)) |
| Scanners | `scanners_ready`, `scanimage_missing`, `airscan_missing`, `ipp_usb_not_running`, `scanner_access` | read from files, without asking SANE or Avahi ([Backends](Backends.md)): SANE's scanimage installed (ok), or missing while a USB scanner libsane knows or an IPP-over-USB device is plugged in (problem, with the package); sane-airscan missing while scanimage is installed (warning); an IPP-over-USB device plugged in while ipp-usb doesn't run (problem, with the command that starts it); a USB scanner whose device file the user can't read and write (problem, with the group and the command that joins it). Only for the user's own checkup |
| Environment | `environment_file`, `portal_missing`, `portal_config`, `session_variables`, `portal_not_running`, `portals_ready`, `screencast_chooser` | Sway Things' environment.d file, portal configuration or file of xdg-desktop-portal-wlr that can't be written (problem); an output chooser chosen that doesn't take effect: the user's own file decides, its tool isn't installed (with the install command), or `XDG_CURRENT_DESKTOP` doesn't name sway (warning); the [XDG desktop portals](Backends-Desktop-Integration.md#xdg-desktop-portals), the same four steps as the Environment page: xdg-desktop-portal, -wlr or -gtk not installed (warning, with the install command of the distribution's package manager); with the backends installed, a configuration that doesn't pick wlr for `ScreenCast` or nothing for `FileChooser` (problem, with the switch to make Sway Things' own, or the lines for the user's file that decides); `WAYLAND_DISPLAY` or `XDG_CURRENT_DESKTOP` missing in the systemd user manager (warning, with the switch that passes them); no portal on the session bus (warning: it starts when an app asks); all of it in order (ok). What can't be asked (no user manager, no session bus) isn't reported. `XDG_DESKTOP_PORTAL_DIR` narrows the search to one directory, as it does for xdg-desktop-portal. Only for the user's own checkup |

- **System details:** the text report starts with a _System_ block and `--json` has a `system` object, read by
  `crates/core/src/system/` for About and its System Details dialog too, in four groups. _Software_: the versions of
  Sway Things, the compositor, GTK, the distribution (`PRETTY_NAME` of `/etc/os-release`, else `/usr/lib/os-release`,
  read by `os_release`) and the kernel (`/proc/sys/kernel/osrelease`). _Services_: NetworkManager (its `Version`
  property, asked only while its bus name has an owner, so the question doesn't start it), the sound server (its name,
  which for pipewire-pulse carries PipeWire's version, from libpulse's server info; `not running` without one, answered
  at once), UPower (its `DaemonVersion` property, asked only while its bus name has an owner; it says where the
  Bluetooth page's charging state comes from: UPower, else the kernel's power supplies, else nowhere), CUPS (the version
  in the `Server` header of its answer to `CUPS-Get-Default`; `not running` without an answer) and whether
  cups-pk-helper is installed (its D-Bus system service file). _Hardware_ (`system::hardware`): every graphics card
  under `/sys/class/drm` with its driver and PCI ids, named from hwdata's `pci.ids` where it is installed (the one that
  drives a display is About's _Graphics_ row); the displays of the running sway (`GET_OUTPUTS`: make, model, mode,
  scale, on or off); and its input devices (`GET_INPUTS`: no switches, no devices with vendor 0 such as the ACPI
  buttons, one entry per device with its kinds and `vendor:product`); `no sway session` without a session. No serial
  numbers. _Tools_: which programs of the catalog (`helpers`) are in `PATH` and which aren't, without a version, in two
  lines. `--json` has `tools`, each program with whether it is installed, and adds `gpus`, `displays` and `inputs`
  (`null` without a session) and `install`, the commands by program. The CLI doesn't link GTK, so it runs
  `sway-things-gui --version` (a `GApplication` option handled before the app registers on the bus, so it needs no
  display and reaches no running instance) and reads its `GTK` line; without the app the value is `unknown`. BlueZ (no
  version on D-Bus, `bluetoothd` in a different `libexec` per distribution) and wlroots (reported neither by IPC nor by
  `sway --version`) are left out: an unreliable value is worse than none.
- **Severity:** a problem means a stored setting doesn't take effect, nothing can be saved, or sway reports errors when
  it starts. A warning is worth knowing, but the settings work. A dead line of the user's is ok: that is what storing a
  value means.
- **Without a session:** the compositor is the installed one (`sway version 1.10.1`,
  `swayfx version 0.5.3 (based on sway 1.11.0)`), and the generated files are validated anyway, since `sway --validate`
  needs no session. That is the case of a sway that doesn't start, with the user at a TTY. If `sway` can't be run,
  validation is skipped (a warning, not a failure), and without a version the files can't be compared with what would be
  generated (`file_unchecked`).
- **`--fix`** writes the generated files with `generate::write`, as `persist` does: missing and out of date ones (such
  as `90-effects.conf` after [switching between SwayFX and sway](#no-daemon-the-cli-as-a-hook)), those changed outside
  only with `--overwrite`, those Sway Things didn't make never. Settings files and the user's config are never written.
  It needs the write permission of an active include status, so while read-only it writes nothing and says so. The
  report that follows shows the files as they are after the fix.
- **Exit code:** 0 without problems (warnings don't count), 5 with a problem left, 1 if `--fix` couldn't write.
- **On a terminal** (`--color`, see [Commands](#commands)), the text keeps its layout and words and only gains styles
  from the 16 standard ANSI colors, so the terminal's theme picks the shades: bold headings, the status word green,
  yellow or red (not its padding), paths, file:line, details and hints dim, commands cyan, and the summary bold in the
  color of what it counts. Meanwhile a braille spinner on stderr (`indicatif`, drawn only if stderr is a terminal) says
  what runs: loading the settings, asking sway, reading the config, each section, `sway --validate` per file, and
  writing with `--fix`. `Checkup::diagnose_with` reports each `Step` (a section starts, a file is validated) to a
  callback, so the core stays free of terminal code. The spinner is cleared before the report is printed. Piped,
  `--color never` or `NO_COLOR`, the text is exactly the plain one; `--json` is never colored and shows no spinner.
- **`--json`:** an object with `status` (the worst severity), the number of `problems` and `warnings`, `findings` and
  `fix`. Each finding has `section`, `code`, `status`, `message`, `details` (a list of lines), `hint`, `copy` (what the
  hint says to run or to write, each with `kind`, `command` or `line`, and `text`), `file`, `line`, `key`, `device`
  (each `null` where it doesn't apply) and `fix` (`regenerate`, `overwrite` or `null`). `fix` is `null` without `--fix`,
  else `result` (`done`, `nothing`, `read_only`, `failed`), `message` and `files`, each with `file`, `outcome`
  (`written`, `unchanged`, `not_created`, `edited_outside`, `foreign`, `invalid`) and sway's `errors`.

## No daemon: the CLI as a hook

Sway Things keeps nothing running. Behavior that has to happen without the window goes to existing tools, and where glue
is needed, generated config calls the CLI briefly.

sway and kanshi run it by name, so the first `sway-things` in `$PATH` answers, maybe an installed one of another version
than the app. `HookProgram` finds it and asks for its `--version`. The app looks whenever its window becomes active, and
a banner names both versions; `doctor` reports it as `hook_program`, also another build of the same version.

The hooks:

- **`hook displays`**: switches an output on if none is on ([Outputs](Outputs.md)); the generated `20-output.conf` runs
  it with `exec_always` while Sway Things stores anything for an output. While kanshi runs, it first has kanshi apply
  its profile again (`kanshictl reload`, given five seconds, or `SIGHUP` without kanshictl), since sway just read its
  config, then makes sure a display is on and starts the mirrors again.
- **`hook workspaces`**: puts the workspaces on the displays by the rule of the Workspaces page
  ([Workspace placement](Outputs.md#workspace-placement)); each kanshi profile runs it, and `80-hooks.conf` with
  `--started`, which says that sway just read its config. Reloads sway if it still has the displays of an earlier
  combination.
- **`hook mirror`**: ends the mirrors Sway Things started and starts those of the displays connected now
  ([Mirroring](Outputs.md#mirroring)); kanshi runs it after setting up a profile.
- **`hook new-display`**: asks once whether a display plugged in to a remembered combination mirrors or extends, through
  the notification server, and remembers the answer ([A new display asks once](Outputs.md#a-new-display-asks-once));
  kanshi runs it from the profiles of our file with one display more than a remembered combination. It ends with the
  answer or after two minutes.
- **`hook lid [closed|open]`**: turns the built-in panel off when the lid closes while another display is on, and on
  again when it opens ([The laptop's lid](Outputs.md#the-laptops-lid)); the `bindswitch` lines of `80-hooks.conf` run it
  while the switch is on. Without an action, as logind says the lid is: kanshi's profiles run it after setting up the
  displays.
- **`hook launch <ID>`**: starts an installed app as its desktop entry says, in a terminal if it asks for one;
  `70-autostart.conf` runs it for each app among the autostart entries.
- **`hook autostart`**: hands the session's variables to the systemd user session and starts the XDG autostart entries
  through it; `70-autostart.conf` runs it while systemd starts them. Both return at once
  ([Apps and autostart](Backends-Desktop-Integration.md#apps-and-autostart)).

- **`hook night-light`**: starts the night light's tool (wlsunset or gammastep) as the settings say, or ends the one
  Sway Things started; `80-hooks.conf` runs it with `exec_always` while the night light is on. A night light the user's
  config starts, or one that runs already, is left alone
  ([Night light](Backends-Session-Tools.md#brightness-and-night-light)). `set` and `reset` of a night-light setting and
  `night-light` do the same right away in a session.

- **`hook style`**: gives the apps the light or dark style and the GTK theme it is time for, and starts the timer that
  runs it again when the style turns; `80-hooks.conf` runs it with `exec_always` while the style is automatic. While
  darkman runs, or once the sway that started the timer is gone, it changes nothing and ends the timer
  ([Automatic style](Backends-Desktop-Integration.md#automatic-style)). `set` and `reset` of a setting it goes by do the
  same right away in a session.

- **`hook idle`**: starts swayidle as the Lock Screen page says, or ends the one Sway Things started; `80-hooks.conf`
  runs it with `exec_always` while the switch is on. A swayidle the user's config starts, or one that runs already, is
  left alone ([Idle and lock](Backends-Session-Tools.md#idle-and-lock)). `set` and `reset` of an idle setting do the
  same right away in a session. swayidle in turn runs `hook idle lock`, `screens-off`, `screens-on` and
  `suspend --on battery|ac`: the only lines it gets, since it runs them through `sh -c`. They need nothing loaded:
  `lock` starts `swaylock -f` unless it runs and returns once the screen is locked, `screens-off` and `screens-on` send
  `output * power off|on` over IPC, `suspend` asks logind only on the power source its timeout is for.

- **`hook wallpaper`**: shows the next picture of each
  [collection](Backends-Desktop-Integration.md#wallpaper-collections) whose time has come and starts the timers of those
  that change daily or after an interval (`wallpaper::login`); `20-output.conf` runs it with `exec`, once when sway
  starts, while a display shows a collection, since a reload would move on a collection that changes at login.

The four of the displays are `outputs::hooks` in the core (`displays`, `workspaces`, `mirror`, `new_display`, with a
`HookEnv` of the settings files and kanshi's files), run through one use case that connects by itself (`hooks::run`:
`$SWAYSOCK`, or for a hook kanshi runs without it, sway's newest socket) and returns what it did (`hooks::Ran`); in a
session the applier has, `sessions_mut().displays().run_hook` runs them on its connection. The CLI only prints, so the
user's run and the in-process tests go through the same code. `screenshot` and `record` find what to capture the same
way (`shot::target_in_session`), on a connection closed before the notification waits. A `HookEnv` without kanshi's
files leaves kanshi out, also one that runs, so tests never reach the machine's; likewise one without the lid's note
(`lid_note`) notes no panel. `hook launch` and `hook autostart` are `apps::launch` and `apps::autostart` in the core and
need neither the settings nor sway, so both paths run them before anything else (`run_app_hook` in
`crates/cli/src/hook.rs`).

What a hook loads is one classification in the core, `command::Hook::needs`: nothing (`launch`, `autostart`,
`clipboard`, `timezone`, the notification daemon's hooks and what swayidle runs read what they need themselves;
`run_without_session`), a connection to sway (the four of the displays; `hook_for_user`), or the whole session
(`gsettings`, `wallpaper`, `night-light`, `idle`, `waybar`, which run like any command). `hook idle` with an action is
the one hook whose arguments change it: `Command::needs` gives it nothing to load, so the lock before sleep is quick.
`Hook::warns_of_settings_problems` says from it which hooks warn of the settings files' problems first: those that load
the session, except `waybar`, which reports its own.

Every command is classified the same way, in one table: `Command::needs` (a hook's from `Hook::needs`). `run_for_user`
dispatches on it once: the doctor on its own (it works where the session can't be opened), a hook by what it needs, a
command that needs nothing (`open`, `screenshot`, `record`, `clipboard`, `brightness`, `notifications` but the swaync
import) through `run_alone`, which reads what it needs itself, and the rest on the session `Applier::open` opens. `run`,
which the in-process tests call with a session of their own, runs the same `run_alone` first.
`Command::warns_of_settings_problems` derives from the table which commands warn of the settings files' problems first:
those that load the session, except those that report their own (`hook waybar`, the swaync import).

```text
# ~/.config/kanshi/sway-things.conf (generated)
profile sway-things-1a2b3c4d {
    output "Dell Inc. DELL U2723QE <serial>" enable mode 3840x2160@60Hz position 0,0 scale 1.5 transform normal
    output "eDP-1" disable
    exec sway-things hook workspaces
}

profile sway-things-5e6f7a8b {
    output "eDP-1" enable
}

# ~/.config/sway/sway-things/80-hooks.conf (generated)
exec_always sway-things hook gsettings
```

`hook gsettings` (see [GSettings](Backends-Desktop-Integration.md#gsettings)) runs from `80-hooks.conf`, and so does
`hook clipboard` while the clipboard history is on: it starts `wl-paste --watch cliphist store` detached, once per
session, as the user's own tool ([Backends](Backends-Session-Tools.md#screenshots-clipboard-and-recording)). The user's
run reads the switch and the number of entries from the settings files, the in-process tests from the session's state;
both go through the same `hook_clipboard`. `hook gsettings` and `hook wallpaper` run in the session like the other
commands, with the settings loaded. The keys of Screenshots & Clipboard run `screenshot`, `record` and `clipboard pick`,
which end when done; a recorder runs detached until the same key stops it. Lid hooks may follow in `80-hooks.conf`.
`hook notification-daemon` runs from `80-hooks.conf` too and starts the notification daemon chosen on the Notifications
page unless one runs; `hook notification-click`, `hook quick` and `hook panel` are run by the notification daemon
([Notifications](Backends-Session-Tools.md#notifications)), `hook panel` also by its shortcut and the bar's bell. The
four are `notify::run_notification_hook` in the CLI, for the user and in the tests alike; only `notification-click` gets
a sway, and for the user only the one of the session the daemon shows on. `hook timezone` runs once when sway starts
(`exec`, not at a reload) while the automatic time zone of Region & Time is on: it reads the switch from the settings
files, asks geoclue for the location and sets the zone of the nearest city through timedated if the system has another
(polkit may ask for the password). It needs no sway; it says on stderr which zone it set, or why it set none and the
command that would. `hook waybar` runs from `75-bar.conf` while waybar is the bar: it writes waybar's files of Sway
Things and starts waybar with them unless one runs already or the user's config or a systemd unit starts it, and ends
one it started once the user's own waybar is back or the backend is no longer waybar, so two bars never show (see
[Bar](Backends-Bar.md#bar)); while the bar shows only while a key is held, it has a running one read its files again, so
it finds the bar config sway made at the reload. Like `hook gsettings` it runs in a session with the settings loaded
(`hook.rs`, `hook_waybar`). `sway-things -b <id>` (hidden from the help) is what sway runs as a bar of the user's that
Sway Things took over (`bar <id> swaybar_command sway-things` in `75-bar.conf`): it becomes `waybar -c … -s …` with the
files of Sway Things (`bar::takeover::become_bar`, which `run_bar` calls) after it ended one Sway Things had started
before, or `swaybar -b <id>` if waybar can't be run, so the user keeps a bar.

The names of the hooks, and the switches of `hook quick`, are spelled out once, in `core::command::{Hook, QuickSwitch}`:
the core builds every line that runs a hook from them (`command::hook` and `hook_at_start` for sway's `exec` lines,
`Hook::command_line` for kanshi, mako, swaync, the autostart runner and the doctor). The CLI's clap enums map to them
with an exhaustive `match` (`Hook::name`, `Quick::switch`), and `every_hook_the_core_writes_runs_that_hook` in
`crates/cli/tests/run.rs` parses each name, each switch and mako's click binding as the CLI does, so a renamed hook
fails the build or that test instead of a line in the user's config that runs nothing.

Our generated `20-output.conf` can also contain the `exec kanshi` line, and `hook displays` has kanshi read its config
again. They're our files, so that needs no edit of the user's config.

**SwayFX switching edge case:** `90-effects.conf` is only regenerated when the app or CLI runs. On most distros the
`swayfx` and `sway` packages conflict, so switching means reinstalling. After switching to vanilla sway, sway reports
unknown commands (non-fatal) until `sway-things` runs once. `sway-things doctor` reports the file as out of date and
rejected by `sway --validate`, also without a session, and `sway-things doctor --fix` writes it again.
