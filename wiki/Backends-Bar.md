# Backends: Bar

> Part of the [backends](Backends.md). waybar and swaybar: the module definitions, waybar's files, the presets, the
> import of the user's config and swaybar's lines.

## Bar

`crates/core/src/bar/` sets up the bar: waybar through a [handover](State-and-Generated-Files.md#other-tools), or
swaybar through our sway include. The settings are the registry's `bar.*` (page Bar): the program (`bar.backend`: not
set up here, waybar or swaybar), where the bar stands (position, height, displays, layer, margins, whether it reserves
its space, the space between modules), its three module lists, its style, swaybar's status command, and SwayFX's blur
behind waybar. Only the blur has a sway directive (`layer_effects waybar blur enable` and
`… blur_ignore_transparent enable`, in `90-effects.conf`; switched off, only `… blur disable`, since
`blur_ignore_transparent disable` crashes SwayFX 0.6, see [Sway Reference](Sway-Reference.md#swayfx); it depends on the
layer above floating windows, since SwayFX doesn't blur behind the bottom layer); the others have none and apply as a
tool reload (`Apply::ToolReload`, `Effect::AfterToolReload`). A fresh bar has the common items (workspaces and binding
mode, window title, volume, network, battery, clock, tray) with the module definitions of the `config.jsonc` waybar 0.16
ships, its look, and waybar's built-in values where that file sets nothing (layer bottom, exclusive, no margins). That
file and waybar's `style.css` are embedded (`bar/waybar-default/`, MIT); a module of it without a stored definition uses
its definition there.

- **Module definitions** (`bar::Modules`) live in `bar.jsonc` next to the settings files: version 1, `modules` with each
  definition changed here as a whole (the object waybar reads under the module's name), and `bar` with the options of
  the bar that have no setting (`fixed-center`, `name`, `mode`, …). Options are kept as JSON as they are, so what the
  page doesn't know passes through. A module without a stored definition uses the one of waybar's default config, or
  none. The file starts with our header; one without it is reported and neither used nor written. Hand edits are kept:
  the app reads the file again before it changes it. The [history](State-and-Generated-Files.md#state) keeps it with the
  settings.
- **Earlier bars** (`bar::earlier`): the bars of the [history](State-and-Generated-Files.md#state) as bars to set up,
  each with its program, its settings and its items, and the templates whose scripts it needs. In place of which bars of
  the user's it showed isn't part of it: that follows from their sway config as it is now. Settings of other pages never
  come back with it.
- **The catalog** (`bar::catalog`) lists the common modules (clock, battery, network, pulseaudio, wireplumber, tray,
  cpu, memory, disk, temperature, backlight, bluetooth, idle_inhibitor, power-profiles-daemon, privacy, mpris, mpd,
  keyboard-state, the sway modules, custom, group, image) with a title, a description, what each needs to work here (a
  battery in `/sys/class/power_supply`, a backlight, Bluetooth, a thermal zone, a program in `$PATH`, a PulseAudio
  server, power-profiles-daemon's D-Bus service file) and the options of its form with their types (format, text,
  command, whole or decimal number within a range, on/off, a choice, a list of names), after the man pages of waybar
  0.16. `preview` fills a format's placeholders with sample values, a clock's `{:%H:%M}` with the time, and drops Pango
  markup. `bar::privacy` reads and changes the list of what the privacy module watches (`modules`) and keeps the options
  of its entries.
- **waybar's files** (`bar::waybar`, `bar::WaybarFiles`): `config.jsonc` is made by `serde_json` from the settings and
  the definitions of every module the bar shows (members of groups too), so it is valid JSON by construction; waybar has
  no option to check a config without showing a bar, and one it can't read ends it, also at a reload. `style.css` only
  imports `theme.css` and then the user's own stylesheet (`bar.style.extra_css`, an absolute path as a `file://` URL)
  while `bar.style.extra_css_on` is on (`style::extra_css_active`), so the user's rules win; a look of the page turns it
  off (`style::with_preset`, and `current_preset` is `style::OWN`, _Your style_, while it is on); `theme.css` is
  waybar's own stylesheet, nothing (_only your own stylesheet_), or rules made from the shape (one bar, or a pill per
  module on a transparent bar), font (a Pango description split into families, weight, style and size; a comma-separated
  family list such as `Noto Sans, Symbols Nerd Font` becomes a CSS `font-family` list, so an icon font fills in the
  glyphs), padding, corners, opacity and colors, either the user's or those of the windows (`bar::style::Colors::sway`:
  the stored value, else the last line of the user's config, else sway's default). Digits are tabular
  (`font-feature-settings: "tnum"`), so a clock doesn't shift its neighbors. With pills, each pill has a 1 px border in
  the text color at 10 %, pills are 4 px apart, and the workspace buttons sit 3 px inside their pill in its shape, the
  focused one wider. The text on a fill (focused or urgent workspace, mode, critical battery) is the text color where it
  reaches 4.5:1, else white, else black (`style::text_on`). Values are quoted and escaped, so none can end a rule. Each
  file starts with our header and is written only where it changed and only over a file of ours (`WaybarFiles::write`).
- **The preview's stylesheet** (`bar::preview`): the rules of `theme.css` and then the user's own stylesheet (read by
  `UserCss::read`, at most 1 MiB of UTF-8, once for the preview and every look), each confined to the preview: every
  selector is put under the preview's root class, and `window#waybar` (or `window`, `#waybar`) at its start becomes that
  class; the colors a stylesheet defines get the root's prefix, since GTK looks named colors up across the display.
  `@import`, `@keyframes`, every other at-rule and animations are left out, and so is a declaration with a `url()` that
  isn't a file here (`http:`, `//host`); a relative one is resolved against the stylesheet's folder. A rule with nested
  blocks or a selector that starts with a combinator is left out. `css_name` gives a module waybar's id and class
  (`clock#date` → `#clock.date`, `custom/vpn#1` → `#custom-vpn.1`, `group/net` → `#net`). `catalog::custom_sample` and
  `catalog::workspace_label` say what a command's item and a workspace show without running anything. `Scoped` keeps the
  last confined stylesheet per root class and folder, so one that didn't change isn't confined again.
- **Presets** (`bar::style::PRESETS`): _Simple_, _GNOME-like_, _Floating islands_, _Minimal_, _Large & high contrast_,
  _Like your windows_ (the colors of the windows), _Classic Waybar_ (its own look) and _Glass_ (dark glass islands,
  blurred behind; SwayFX only; modeled on a SwayFX pill bar: 45 % dark pills, purple focused workspace with white text,
  Noto Sans with the Nerd Font symbols at 12 px). A preset stores its values and resets the other style settings
  (`PRESET_KEYS`), so it always looks the same; it never changes the items. `with_preset` applies one to a copy of the
  state in memory, for its card's look (`preview`) and to tell which preset the bar has (`current_preset`). The tests
  check that every preset's text reaches 4.5:1 on its background and its focused workspace (with the text `text_on`
  gives it there).
- **Size and visibility:** `style::font_with_size` sets only the size of the font description (the page's sizes set the
  height and the text size together; Waybar's own look takes the font too, in a rule after its stylesheet). Without a
  size in the font, the text is 13 px (`style::TEXT_SIZE`), as in Waybar's own look. `bar.visibility` _While a key is
  held_ is `mode hide` with `modifier` for swaybar. Waybar follows a bar config of sway's over IPC for that
  (`"ipc": true`, `"id": "sway-things-waybar"`), which `75-bar.conf` makes with `swaybar_command true`, so sway starts
  no swaybar for it. Its lines come before those of the bars it replaces, which leave their bar current, so sway would
  make no new one. That line is config-only (over IPC the bar's first line would start a swaybar), so until sway reloads
  the change waits in the reload banner (`Applier::note_waybar_hold`), and the hook has Waybar read its files again
  after a reload, since Waybar asks for the bar config only then.
- **A command's test** (`bar::script`): the page keeps a command item's `exec` as a program and its arguments; `join`
  quotes each word for the shell Waybar runs it with, `split` reads such a text back and refuses anything else a shell
  would do (a pipe, a variable, a glob, a redirection), which then stays text. `test` runs the words once as an argument
  list (no shell), with no input, a time limit, at most 64 KiB of each output, and for a command that prints a line per
  update until its first line; it reports the exit code, the time and the fields of JSON output. Only the user's click
  runs it. `process::version` reads `waybar --version` for the program dialog.
- **What runs** (`bar::process`): the waybar processes of this session are found in `/proc` as
  [`hook mirror`](Outputs.md#mirroring) finds its `wl-mirror`s, as waybar by their name, the first word of their command
  line or their executable (`waybar`, or nix's `.waybar-wrapped`), with the config of their command line (`-c`,
  `--config`, relative to their working directory), their start time and whether they run as a systemd unit (their
  control group). Right before a signal each process is checked to be still the same one (its start time in
  `/proc/<pid>/stat`); a `kill` that can't be run is an error that is reported.
- **What starts waybar** (`bar::starter`): `Starter::detect` reads the user's sway config (outside our files) and splits
  each `exec`/`exec_always` line into commands and words as a POSIX shell would, expanding nothing. A command starts
  waybar when its program is waybar after `exec`, `--no-startup-id`, `env`, `setsid`, `nohup`, their options and
  variable assignments; inside `sh -c '…'` (also bash, dash, zsh, ksh); after `uwsm app [--]`; and
  `systemctl --user start|restart waybar[.service]` starts its unit. `swaybar_command waybar` in a `bar` block or on a
  `bar` line counts too (only as one word: sway runs the command as a program name, so one with options starts nothing),
  and a running waybar unit (before a bar taken over: sway's waybar for that bar gives way to the unit's). A line that
  names waybar but runs something else (`~/.config/waybar/launch.sh`) may start it (`Starter::Maybe`): Sway Things can't
  tell, doesn't start a second bar, and the page and `doctor` say so with the line to use instead. `handover` gives the
  line to copy in its place (`exec waybar -c ~/.config/sway-things/waybar/config.jsonc -s …/style.css`, or the drop-in
  with `ExecStart=` for `systemctl --user edit waybar.service`), none where the line already passes our config as the
  argument of `-c` or `--config` (compared as a whole path, with `~`, `$HOME` and `$XDG_CONFIG_HOME` expanded), and none
  for `swaybar_command`, which can't take `-c`. `handover_commands` gives the commands the user runs themselves for it
  (`cp FILE FILE.bak-sway-things && sed -i 'Ns/^/# /' FILE` on the real path, a block as a range of lines, and the `sed`
  that takes it back; `unit_commands` turns the unit off and on again, see below). `handover_edit` turns it into steps
  for the page: the file and line, what is written there, the edit (`Edit::Replace` with that line, or
  `Edit::RemoveBar`: the `bar` block goes as a whole, so our include starts waybar), and when it takes effect
  (`TakesEffect::Reload` for a `bar` block or `exec_always`, `Login` for `exec`).
- **waybar's systemd unit** (`bar::unit`): Sway Things starts waybar through sway (our `75-bar.conf` or a bar taken
  over). Where waybar's systemd unit is enabled, the unit's waybar is the bar, and ours doesn't start next to it: the
  user or the distribution turned the service on, and Sway Things doesn't end a waybar that systemd started. A
  distribution may enable `waybar.service` for every user (Debian's preset links it in
  `/etc/systemd/user/graphical-session.target.wants/`), and systemd then starts it when the session's target is reached,
  a moment after sway started its bars: no waybar of the unit runs yet when Sway Things looks. `UnitFile::read` asks
  `systemctl --user is-enabled waybar.service` (`enabled` or `enabled-runtime`; `masked` isn't), and tells who enabled
  it from the links: one in a `*.wants`, `*.requires` or `*.upholds` folder of the user's own unit folder only is
  `Enabled::ByUser`, anything else (`/etc/systemd/user`, `/usr/lib/systemd/user`, runtime) is `Enabled::ForAll`. A
  package that links the unit itself below `/usr/lib/systemd/user` counts too: `is-enabled` calls that `disabled` or
  `static`, but systemd follows the link. It also finds a drop-in folder `~/.config/systemd/user/waybar.service.d`.
  `unit_commands` gives `systemctl --user disable --now waybar.service` (and `enable --now` back) for the user's own,
  and `systemctl --user mask --now waybar.service` (and `unmask` with `start` back) for one enabled for every user,
  which `disable` can't change and which needs no root that way. While sway starts (`unit::GRACE`, 10 s after its IPC
  socket was made: `SWAYSOCK`, or sway's newest socket in `$XDG_RUNTIME_DIR`; sway never writes the file again, so its
  time stays), an enabled unit is waited for: `process::unit_comes_up` looks every 200 ms for a waybar in a unit's
  control group, whatever its config, and where one comes and still runs 0.7 s later (one that can't read its config
  ends at once), Sway Things starts no waybar of its own. It stops early once the unit failed after sway started
  (`systemctl --user show`, asked every second; a failure from the session before doesn't count). A session where the
  enabled unit never starts (no `graphical-session.target`) gets our waybar after those 10 s: a unit that is `inactive`
  with no start job doesn't end the wait, because at login every unit is so at first. sway starts its bars before it
  runs the `exec` lines, and one of those starts the session's target. Later in the session an enabled unit that doesn't
  run was stopped or failed, and isn't waited for. A unit that comes up only after the 10 s runs next to ours until the
  next reload of sway, whose hook ends ours (`process::surplus`, a running unit counts as the user's bar). Where the
  unit's waybar is the bar, the hook and `sway-things -b <id>` say so on stderr, in sway's log, with the command that
  turns the unit off (`unit::runs_the_bar`). The page and `doctor` warn while the unit is enabled, with that command,
  and `doctor` notes a drop-in folder left over while the unit is off and nothing starts it. Sway Things never removes
  the drop-in: it didn't write it. To turn the unit off by hand, run `systemctl --user mask --now waybar.service` and
  reload sway, or, for every user, `sudo systemctl --global mask waybar.service` and log in again;
  `rm -r ~/.config/systemd/user/waybar.service.d` removes the drop-in the page suggested.
- **Taking over the user's bar** (`bar::takeover`): `bars` reads the bar configs of a sway config as sway makes them
  (unnamed blocks `bar-0`, `bar-1`, …, named ones, one-line `bar <id> …`, `id` in a block), with the program each runs
  in the end, and the lines of our `75-bar.conf` where our include puts them when the config comes without our files. A
  bar the user made before our include can be taken over (`Bar::can_take`). `bar.take_over` holds the IDs the page took
  over; with Waybar as the bar program, `75-bar.conf` gets `bar "<id>" swaybar_command sway-things` for the first and
  `… swaybar_command true` for the others (`command::bar::take_over`, `silence`). sway then runs `sway-things -b <id>`,
  which becomes `waybar -c … -s …` with our files (`takeover::become_bar`, `exec` of an argument list, no shell), unless
  the waybar of a unit runs or comes up while sway starts (`process::unit_comes_up`): then it ends and says so in sway's
  log (`Became::Unit`), so the unit's waybar is the only one. If waybar can't be run (uninstalled since), it becomes
  `swaybar -b <id>`, so the user keeps their own bar (`takeover::fallback_arguments`); its output goes to
  `$XDG_RUNTIME_DIR/sway-things-waybar.log` (written anew at each start), which the page shows when it switches back
  (`takeover::log_errors`). The folder of our files is compared as given and with links resolved
  (`takeover::in_generated`): the parser names an included file by its real path, and `~/.config/sway` is often a link
  into a dotfiles repository. Before that was so, the hook took the user's taken-over block for a bar of theirs and
  ended the Waybar sway had just started for it, so the bar vanished and the page switched back. `Starter::TakenOver`
  says so: the hook starts no second waybar and ends none of ours (`process::surplus`), `swaybars` leaves taken bars
  out, and `doctor` names each taken bar, or warns about an ID the config doesn't make before our include. With the
  backend `none` (_Your own bar_ in the page's dialog, or `sway-things set bar.backend none` and a reload of sway) the
  lines go and the user's bar is back. `swaybars` lists the `bar` blocks of the user's config that run swaybar (no
  `swaybar_command` of another program), which would show next to ours.
- **Starting ours** (`process::ensure`, which the hook runs): under a lock in `$XDG_RUNTIME_DIR`
  (`sway-things-waybar.lock`, with a token of its own; one older than 15 s is taken over), so the app's start and a
  reload's `exec_always` never start two. Before the lock, where nothing else starts waybar and none of ours runs, the
  waybar of an enabled unit is waited for while sway starts (`process::unit_comes_up`); if it comes, ours doesn't start.
  First, a waybar Sway Things started (not one of a unit) ends (`SIGTERM`) where it would be a second bar
  (`process::surplus`): when the user's config surely starts their own waybar (a `bar` block's `swaybar_command waybar`,
  an `exec` line or a unit start without our config, a running unit) or a waybar with another config runs; one the
  user's own line starts with our config stays. Then nothing if one of ours runs or the user's config or a unit starts
  waybar; nothing either if a waybar with another config runs, which the hook says on stderr, in sway's log. Otherwise
  waybar is started at once (`setsid -f waybar -c … -s …`, an argument list), after checking that it is installed, and
  checked to run our config a moment later. If a waybar with another config comes up within two seconds (at login the
  user's own lines start theirs at the same time), ours ends again, and the hook says so the same way. What went wrong
  (not installed, `setsid` or `kill` missing, waybar ended at once) is noted in
  `$XDG_RUNTIME_DIR/sway-things-waybar.problem` for the page and `doctor`.
- **Applied at once** (`bar::Session::keep`, the bar's part of `participant::Sessions`, after every `persist`, and
  `set_modules` for the page through `applier.sessions_mut().bar()`): with waybar, the files are written where they
  changed, and only the waybar processes of this session that run our config get `SIGUSR2` (`kill -s USR2 -- <pids>`),
  which has waybar read its config and stylesheet again; one that ended 1.5 s later is started again once, and the page
  says that a module option may be one waybar can't take. If nothing else starts waybar, none of ours runs and waybar is
  installed, sway starts the hook over IPC (`exec sway-things hook waybar`, once per run). With swaybar, its lines are
  sent over IPC when they changed or the bar isn't there: `bar sway-things …` changes the bar, or makes it and starts
  swaybar. What runs is looked at each time instead of remembered, so handing the bar back works from the command line
  and right after the app started: a swaybar of ours that sway reports (`GET_BAR_CONFIG`) and that isn't invisible is
  hidden (`bar sway-things mode invisible`) until sway reloads, and a waybar of ours ends (`SIGTERM`) while nothing else
  starts waybar. Processes are only looked at, and sway only asked about its bars, by the user's own applier
  (`Applier::open`), never by one made for tests.
- **`75-bar.conf`**: with waybar `exec_always sway-things hook waybar`, and while the bar shows only while a key is held
  the bar config it follows (`bar sway-things-waybar swaybar_command true`, `… mode hide`, `… modifier Mod4`); the hook
  writes the files (they may have come with the dotfiles from another machine), then runs `process::ensure`. With
  swaybar the one-line commands of `command::bar` with the bar ID `sway-things` (`mode dock` or `mode hide` with
  `modifier`, `position`, `height`, `output *` and then `output` per display, `font "pango:…"`, `colors …`,
  `status_command "…"`); a position left or right is a comment, since swaybar stands only at the top or the bottom. Each
  line also undoes what an earlier one set, so the running bar matches after any change: `output *` empties sway's list
  of displays, which otherwise only grows; waybar's look and none send swaybar's own colors; `status_command -` is none.
  Only a font taken away has no command (sway's font is no value of the bar's): it waits for a reload of sway with the
  reload banner. The status command is the user's text, quoted as sway text; sway runs it with `sh`.
- **Import as starting point** (`bar::import`): the user's config is found as waybar finds it without `-c` (`config`,
  then `config.jsonc`, in `$WAYBAR_CONFIG_DIR`, `$XDG_CONFIG_HOME/waybar`, `~/.config/waybar`, `~/waybar`; not
  `/etc/xdg/waybar`, which holds waybar's default bar) and read as waybar reads it (`bar::jsonc`: `//` and `/* */`
  comments, trailing commas, `\x` as `\u00`; a key given twice keeps its last value). `include`s are merged as waybar
  merges them (`Config::mergeConfig`: objects key by key, otherwise the first definition wins), each path expanded like
  `wordexp` without a shell, relative to the including file, then in waybar's directories; one that needs a shell isn't
  read and is noted, at most 64 files (each file of a pattern counts, and every level of includes reads one) and 16 MiB
  together; a UTF-8 byte order mark is skipped, as jsoncpp does. The app reads it off the main loop. A config with
  several bars gives its first, for every display: the `output` it was limited to is dropped. Values with a setting
  become its values (the height, or of a vertical bar the width; a missing one is 0, which fits the bar to its modules;
  `margin` in each of its spellings); outputs that are negated, `*` or a variable are noted. Every module definition
  (also unused ones) and every other option of the bar are kept, and an item that is only named gets an empty one, or it
  would show waybar's default config instead of its built-in look. Whatever is left out has a note: a value a setting
  can't have, an item with a blank in its name, the bar's own `modes`. The stylesheet next to the config becomes the
  user's own, with no look of ours under it. Nothing is written.
- **A new bar** (`bar::fresh`): `fresh` makes up the bar a user starts with, in the look `simple` with grouped items,
  from what works here (`catalog::Present`, the notification daemon): every `bar.*` setting that isn't the bar program
  or the takeover, `None` for a default, the module definitions and the templates whose files it needs. Definitions the
  user made stay. `is_set_up` says whether there is a bar to go on with. The page applies it, or an imported bar
  (`Setup::of`), in one step with the program. That step can be taken back with Ctrl+Z, also after _Keep_, and the
  history keeps the bar that was replaced (`State::note_replaced_bar`).
- **A new bar that waits to be kept** (`bar::trial`): `bar-trial.json` next to the history holds the bar before and the
  new one. It is written and synced before anything of the new bar is. _Keep_ removes it first, and only then the banner
  goes. A revert removes it once the bar before is saved. If the app ends meanwhile, its next start finds the note
  (`trial::recover`) and brings back what the new bar changed, whatever part of it was written, and the card says so. If
  the user changed one of those settings or the items since, by hand or from the command line, the bar stays as it is.
- **Left and right** (`bar::vertical`): the definitions are made for one line, so `waybar::config` gives a bar at the
  left or right edge fitted ones (`fitted`), as the preview does: short formats get a line per word and `justify`, long
  ones `rotate` (90 at the left, 270 at the right) and a `max-length`, a group without an orientation or with
  `horizontal` gets `inherit`, and a `format-alt` that is long is left out. `bar.height` is written as `width`. `import`
  marks the items of a vertical bar with options that change nothing (`rotate: 0`, `orientation: "orthogonal"`), so they
  stay. The stylesheet adds rules for the side after those of the look (`style::side_rules`), with a least width for
  every text: Waybar puts the label of a command at the left of the bar, so only a label as wide as the bar is centered.
- **Templates** (`bar::templates`): custom modules the page offers, each a module definition and for most a POSIX `sh`
  script that ships inside the program (`crates/core/src/bar/templates/*.sh`, GPL, with our SPDX header and the line
  `# Sway Things template:`): a pomodoro timer, camera in use, updates available, a low battery warning, VPN status, the
  highest system load, the microphone, a power menu and a bell for notifications. The power menu is waybar's own
  (`menu`, `menu-file`, `menu-actions`, since waybar 0.10.4): the file `power-menu.xml` is copied next to the scripts
  (`Template::menu`) and stays the user's, each entry runs one command without shell syntax (“Lock” runs
  `sway-things hook idle lock`: `loginctl lock-session` only sends a signal, which does nothing where no program
  listens), and the looks color it as `#power-menu`. The bell (`notifications.sh`) has a definition for swaync, which
  reports each change, and one for mako, which has no such report, so waybar asks `makoctl` every five seconds and a
  click redraws the bar with signal 8. Both are `custom/notifications`, and `Template::for_daemon` picks the one for the
  daemon in use (`Daemon::in_use`: the one that runs, else the one chosen on the Notifications page, else the only one
  installed). The script leaves out a number of 0, which waybar's formats can't. The pomodoro timer reports its phase as
  classes (`work`, `short`, `long`, `paused`, `ending`; stopped `idle` or `ready` with `next-<phase>`) for the looks,
  waits for a click between phases and redraws the bar at once with signal 10. A template that reaches the network says
  what it sends where in `Template::network`, and the page asks before it adds it: the check for updates (`checkupdates`
  on Arch) and the unofficial usage limits of command line agents (Claude Code, Codex; `Group::AgentUsage`, in the
  picker's _Custom_), all from one script, `ai-usage.sh`, whose modes are the parts of the agents' pill (`head`,
  `alert`, `detail`) or one agent (`show`). They read the login where the vendor's tool keeps it
  (`~/.claude/.credentials.json`, `~/.codex/auth.json`) and never renew it (an expired one says to run the tool once),
  send it only to that vendor's endpoint (`api.anthropic.com`, `chatgpt.com`), as a header on curl's standard input
  (never on a command line), with curl's own User-Agent and without starting another program, keep nothing but the
  answers' percentages and reset times in one cache that every module of the pill shares
  (`$XDG_CACHE_HOME/sway-things/ai-usage`, `umask 077`, at most one request per vendor in five minutes, under `flock`
  for all displays), wait a minute after a failure and ten after "too many requests", and are marked as using an
  undocumented endpoint that may change or break. A click (`refresh`) asks now and redraws the pill with signal 9; every
  command Sway Things writes for them is the quoted script with words, no shell code. The pill's template is several
  definitions (`Template::parts`): `group/ai-usage`, a drawer whose first member, `group/ai-usage-head`, holds the main
  agent's `custom/ai-usage#<agent>` and the other's `custom/ai-alert#<agent>`, with `custom/ai-detail#<agent>` in the
  drawer. The microphone is no script but a second instance of waybar's sound module, `pulseaudio#microphone`, whose
  format is `{format_source}`. Waybar scrolls the output's volume and sets `.muted` for the output on it too, so its
  definition scrolls with `wpctl` and the looks color it by `.source-muted`. The looks draw an agent's picture where
  `~/.config/sway-things/waybar/icons/<agent>.svg` exists (`templates::logos`), the script then leaves out its name.
- **Groups** (`bar::groups`): a group is an item of a lane whose members are in its definition in `bar.jsonc`
  (`"modules"`, a drawer's options under `"drawer"`: `transition-duration`, `transition-left-to-right`,
  `click-to-reveal`, `children-class`), so a member is in exactly one place. `group`, `ungroup` and `move_item` change
  the lists and the definitions together, `free_name` names a group after its title without taking a module's CSS id,
  and `styled` tells the stylesheet which groups are pills and which are parts of another; the page stores both as one
  step of Ctrl+Z.
- **`doctor`** reports, while a bar is set up here, each file for waybar (`bar_file`: up to date, missing or out of
  date, which `--fix` writes, or someone else's), waybar missing (`bar_waybar_missing`), which waybar runs
  (`bar_running`: ours, none, or one with another config, with the line to change; a line that may start it; what went
  wrong when ours was last started), a swaybar of the user's next to ours (`bar_other`), waybar's systemd unit enabled
  (`bar_unit_enabled`) or a drop-in folder of it left over (`bar_unit_drop_in`), and an icon font the bar needs that
  isn't installed (`bar_icon_font_missing`, below).
- **Icon fonts** (`bar::icon_fonts`): a glyph in one of Unicode's private use areas is an icon font's: U+F000–U+F8FF
  Font Awesome's (the Nerd Fonts carry those of Font Awesome 4 too), U+E000–U+EFFF and U+F0001 and up only a Nerd
  Font's. `missing` collects the glyphs of every module definition, the stored ones and those of Waybar's default
  config, used or not, and the families of the bar's font that name an icon font (`Symbols Nerd Font`), and asks
  fontconfig whether an installed icon font covers each (`fc-list :charset=<hex>`, `fc-list <family>`, as argument
  arrays): any Nerd Font that has the glyph counts, so a patched one does for Symbols Nerd Font. A text font doesn't,
  because some (Andika, Awami Nastaliq) have signs of their own at those code points. Without `fc-list` nothing is
  reported. For the same reason the generated stylesheet names an installed icon font after the bar's own
  (`icon_fonts::Families`): left to itself, fontconfig takes any font with the code point. It prefers Symbols Nerd Font,
  then a patched font whose icons keep their width (`… Propo`), then Font Awesome. A bar without a font of its own gets
  the desktop's interface font before it. A missing font names the items that need it, and
  [how to install it](Backends.md#installing-what-is-missing); Debian's and Ubuntu's Font Awesome is 4.7. The Bar page
  shows the same as a warning below the preview; it asks again only when the definitions or the bar's font change, on
  the blocking pool.
