# Backends: Session tools

> Part of the [backends](Backends.md). The tools Sway Things starts or configures in the sway session: screenshots,
> clipboard and recording, idle and lock, brightness and night light, and the notification daemons.

## Screenshots, clipboard and recording

Screenshots, the clipboard history and recording need no `Backend` either: nothing is configured in another tool, the
keys run the command line (`crates/core/src/capture/`, `crates/cli/src/capture.rs`, `hook clipboard` in
`crates/cli/src/hook.rs`), which runs the tools and ends. It loads only the settings files and asks sway only what it
needs, so a key press is quick. The facts behind it are in the
[Sway Reference](Sway-Reference-Session-Tools.md#screenshots-clipboard-and-recording).

- **Screenshots** (`capture::shot`): a region is selected with slurp, which gets the windows on screen (`GET_TREE`,
  `visible`) as boxes to click; the focused window is its `rect`, the focused display its name (`GET_OUTPUTS`). grim
  writes the picture to standard output in the format of the name's extension (`png` by default, `jpg`, `ppm`). The name
  comes from the pattern, filled in with the local time by `g_date_time_format` (`capture::name`); before the picture is
  taken, so a pattern that makes no name costs none. The file is created only if no file of its name exists
  (`create_new`), else `name (2).png` and so on (a thousand tries, then an error, never a name that wasn't checked), in
  the folder (`$XDG_PICTURES_DIR/Screenshots` from GLib's user directories, else `~/Pictures/Screenshots`), made when
  needed. `wl-copy --type <mime>` copies it, with no pipe to its output kept, since it forks and serves the clipboard.
  For _Copy and save_, saving and copying are tried each on its own: when only one works, the notification says which
  (_Screenshot saved, but not copied_) and why, and the command exits with 1; the picture is never lost. A canceled
  selection is `CaptureError::Canceled`: no picture, no message, exit 0.
- **Afterwards:** a notification (`capture::notify`, `org.freedesktop.Notifications` over zbus) with the picture
  (`image-path`), _Open_ (GIO's default app for the file) and _Edit_ (swappy `-f <file> -o <file>`, or satty
  `--filename <file> --output-filename <file>` with `%` doubled; a picture only copied goes to the editor's standard
  input, and only then is it kept in memory while the command waits). The body has `&`, `<` and `>` escaped, since
  servers may read it as markup. The command waits for a button or the notification to close, at most two minutes, only
  if the server shows buttons (`GetCapabilities`). Errors go to standard error and to a notification, since a key has no
  terminal.
- **Processes and locks** (`session::process`, `session::lock`): the watcher and a recorder are found in `/proc` by
  their name, the marker in their environment and the caller's sway session (`XDG_RUNTIME_DIR` and `WAYLAND_DISPLAY`); a
  caller without either finds none, so a command from a TTY or ssh never ends another session's processes. Paths of the
  arguments are kept byte for byte. A lock is `sway-things-<name>.lock` in `$XDG_RUNTIME_DIR`, the same `session::Lock`
  as the mirror's ([Outputs](Outputs.md#a-picture-that-went-comes-back)): taken over only once its holder's process is
  gone or after ten minutes, however long the holder takes, and only the holder whose token is in it removes it.
- **Recording** (`capture::record`): `sway-things record` holds the lock `record` from looking for a recording until a
  new one runs, so a second press meanwhile starts none (it says so). The file is made empty with `create_new` first, so
  no other file is written over, and wf-recorder gets `-y` (it would ask before writing over it); then
  `setsid -f wf-recorder` (else wl-screenrec) `-g <geometry>` or `-o <display>` `-f <file>` `[--audio]`, detached like
  `wl-mirror`, with `SWAY_THINGS_RECORDING=<notification id>` in its environment and its standard error in
  `$XDG_RUNTIME_DIR/sway-things-recording.log`; 0.7 s later it must still run, else its empty file goes. wf-recorder is
  asked for a codec, since its built-in default need not suit the container (openSUSE's is utvideo, which `.mp4` can't
  hold): `-c libx264`, else `libopenh264` (H.264, in the name's `.mp4` or `.mkv`), else `libvpx-vp9` (always `.mkv`),
  each with `-x yuv420p` and `-F crop=trunc(iw/2)*2:trunc(ih/2)*2:0:0`, which crops an odd width or height by a pixel,
  since the H.264 encoders refuse odd sizes in `yuv420p`. A wf-recorder that ended within the 0.7 s gets the next codec,
  with a file of its own; any other failure (no recorder, `setsid` failing, a file that can't be made) tries no other.
  No `ffmpeg` command is needed to find the encoders. After the last codec, the last line of the log is the error.
  wl-screenrec gets no codec. Only `.mp4` and `.mkv` are offered: WebM needs VP8 or VP9, which wl-screenrec can't
  encode. The notification that says it records goes after the server's usual time, so it isn't recorded for long, and
  takes the place of the last one about a recording (its id in `$XDG_RUNTIME_DIR/sway-things-recording.notification`).
  The next press finds the recorder, sends `SIGINT` (`kill -s INT`), waits up to ten seconds for it to end, so the file
  is complete, lets go of the lock and replaces the notification with where the file is and _Open_. The page looks for a
  recording every two seconds while it is on screen and shows _Stop_, which runs `sway-things record --stop`: that only
  stops, so a recording that ended by itself just before doesn't start a new one.
- **Clipboard history** (`capture::clipboard`): `sync_with` has exactly the watcher run that the settings ask for:
  `setsid -f wl-paste --watch cliphist -max-items <n> store` with `SWAY_THINGS_CLIPBOARD=1`, or none; it ends the marked
  ones that differ (also when the history was switched off by hand in `settings.toml`), so running it twice changes
  nothing. It takes the lock `clipboard`, waiting up to three seconds, and reads the settings only once it holds it, so
  of the hook and the app running at once the second acts on what is set by then. A `wl-paste --watch cliphist store` of
  the user's own in the session means none of Sway Things runs; `hook clipboard` says so on stderr, and outside a
  session (no `XDG_RUNTIME_DIR` or `WAYLAND_DISPLAY`) it says why it does nothing. `hook clipboard` in `80-hooks.conf`
  runs it at every start and reload of sway while the history is on; the app runs it when the switch or the number of
  entries changes and stood still for 0.8 s, and the command line after `set` or `reset` of either. `pick` runs
  `cliphist list`, hands it to the launcher's dmenu mode (exit status 1 with nothing on stderr is a cancel; any other
  failure is reported), the line picked to `cliphist decode`, and the entry to `wl-copy`, with `--type` for a PNG, JPEG,
  GIF, BMP or WebP picture found by its first bytes; an entry without data is reported, not copied. `skips_passwords`
  compares the versions of wl-paste and cliphist. clipman isn't offered: it keeps only text.
- **Programs** (`capture::tools`): each with its package; `missing_for` says which part that is on misses what, for
  `doctor` and the page.

## Idle and lock

`crates/core/src/power/idle/` needs no `Backend` either: swayidle is started with an argument list, like the night
light's tool. The facts behind it are in the [Sway Reference](Sway-Reference-Session-Tools.md#idle-and-lock-screen).

- **Settings** (`idle.*`, `registry::idle`): the switch (off by default: nothing runs until it is on), and a switch and
  minutes for each step: lock (on, 5), screens off (on, 10), suspend on battery (off, 15) and when plugged in (off, 60),
  1–120 minutes for the first two and 5–240 for suspending; and lock before sleep (on). Every timeout counts from the
  last input, so their order is free. They have no sway directive; while the switch is on, `80-hooks.conf` runs
  `sway-things hook idle`.
- **The plan** (`idle::plan`): `-w -C /dev/null`, then `timeout <s> 'sway-things hook idle lock'`,
  `timeout <s> '… screens-off' resume '… screens-on'`, `timeout <s> '… suspend --on battery'` and `'… --on ac'`,
  `before-sleep '… lock'`, `after-resume '… screens-on'` (screens turned off before a suspend come back with it) and
  `lock '… lock'` for logind's lock event (`loginctl lock-session`), each as its step says. swayidle runs its commands
  through `sh -c`, so these fixed lines of `command::IdleAction` are all it gets, never a word from outside;
  `-C /dev/null` keeps a swayidle config of the user's out, which swayidle would read besides the arguments; `-w` has it
  wait for each, so the lock is in place before the computer sleeps. Without swaylock, the steps that lock are left out;
  with nothing left, swayidle doesn't start and the page says so.
- **Starting it** (`idle::sync`): as the night light's tool, under the session's lock `idle`: swayidle detached
  (`setsid -f`) with `SWAY_THINGS_IDLE=<fingerprint of its arguments>`; one whose fingerprint matches is kept, the
  others Sway Things started in this session are ended (which runs their pending `resume`: screens it turned off come
  back), its standard error goes to `$XDG_RUNTIME_DIR/sway-things-idle.log`, and 0.5 s later it must still run (a
  swayidle built without logind ends at once when asked for `before-sleep` or `lock`). A swayidle of the user's own is
  never ended, and none is started while one runs without the marker or an `exec` line of the user's config starts one
  (`idle::own_lines`). The app runs it 0.8 s after the settings stood still, off the main loop.
- **Handover** (`idle::handover`): what a swayidle of the user's does, shown read-only: `line_args` splits the `exec`
  line like a shell (the script of `sh -c '…'` again) and takes the words after `swayidle` up to the end of its command;
  a swayidle that runs gives its arguments from `/proc`. `plan_of` reads their events (`timeout`, `resume`,
  `before-sleep`, `after-resume`, `lock`, `unlock`, `idlehint`) and those of the config it reads (`-C`, else the first
  of `$XDG_CONFIG_HOME/swayidle/config`, `~/.swayidle/config`, `/etc/swayidle/config`). Nothing of it is run; the
  commands are only shown as text.
- **What swayidle runs** (`hook idle <action>`, `idle::act`), with argument arrays only: `lock` starts `swaylock -f`
  unless the screen is locked, and returns once it is (`idle::locking`, below); `screens-off` and `screens-on` send
  `output * power off|on` over IPC; `suspend --on <source>` asks logind's `Suspend(false)` on the system bus only if the
  computer runs on that source: UPower's `OnBattery`, else the kernel's power supplies (a charger online is AC, a
  discharging battery or chargers all offline is battery, no battery is AC). Nothing watches the charger: the source is
  checked when the timeout fires. `lock` writes the lock screen's look first (below) and gives it to swaylock with `-C`.
- **Locked or not** (`idle::locking`): a swaylock that runs says nothing, as it reads its pictures before it asks sway
  for the lock. The screen counts as locked once `swaylock -f` returned with success; the process that holds the lock is
  then noted for the session. A swaylock gets three seconds, less than logind waits before it suspends. After that, or
  if it fails, it is ended and a second one starts with `swaylock/config-plain`, the same look without pictures. Exit
  code 2 means that sway refused the lock, as another program holds it, so the screen is locked. A call that comes while
  another one locks waits for it. If nothing locks, the hook shows a notification with the reason, the last line of
  `$XDG_RUNTIME_DIR/sway-things-lock.log`.
- **The lock screen's look** (`lock.*`, `registry::lock_screen`, `power::lock_screen`): Sway Things' own
  `$XDG_CONFIG_HOME/sway-things/swaylock/config` (header first; a file without it is someone else's and never written,
  and swaylock then locks with its own look), so the user's own swaylock config stays out. `lock_as_set` writes it right
  before swaylock starts, from the settings files, the displays and the config of the sway session: a collection's next
  picture and a changed accent show at the next lock. _Follow the app's theme_ (`Look::of`, the default): each display's
  wallpaper as the Wallpaper page has it (stored, else the user's `output … bg` lines, else none) as
  `image=<name>:<path>`, the fit where every display with a picture has the same one (else `fill`, swaylock has one
  `scaling`), the focused display's color behind it, and `Colors::theme`: the accent (`client.focused` child border) for
  the ring and while checking, halfway to white for a key press, the focused title bar at `c0` inside, its text, the
  urgent window's border for a wrong password, no line. _Custom_: a color, one picture for every display with its fit,
  the indicator (`no-unlock-indicator` when off) and its radius (thickness a fifth of it), and the seven colors, which
  start as swaylock's own. A wrong password sets the ring and the text (and the backspace highlight), checking the ring
  and the text; the inside stays, and the cleared state looks like the normal one. Every path goes in single quotes for
  swaylock's `wordexp`; a path with a control character or two spaces, and a display name with `:` or a control
  character, are left out, so the color shows instead.
- **The background** (`lock_screen::Background`, `lock.background`): made ready right before swaylock's config is
  written (`Look::for_now`), and not at all while the screen is locked. For the blurred screen, `background::take` runs
  `grim -t ppm -o <name> -` for every display at once, shrinks each to a quarter in Rust (grim's own `-s` takes ten
  times as long as the picture itself, 0.8 s at 3440×1440), blurs each picture in Rust (three passes of a box blur, with
  a radius by the longer side, so it looks the same on every display, a turned one too), darkens it and writes a PNG
  without compression. The pictures are in `$XDG_RUNTIME_DIR/sway-things-lock-<pid>-<number>` (mode 0700), and go as
  soon as `swaylock -f` returns: swaylock reads them before it locks. A folder whose process is gone goes at the next
  lock. After a second the screen locks with what is there (a display that is turned off gives no picture); a display
  without one keeps the look's. The look's own pictures are read before too, and those that don't answer within a second
  are left out. Two displays take under half a second in the container, with software rendering. A folder's pictures are
  dealt one per display, read whole before; if that takes more than a second, such as on a network drive that doesn't
  answer, the look's own show, since swaylock would wait for them before it locks. swaylock gets no picture that no
  display shows, since it reads every one it is given.
- **Trying the look** (`lock_screen::lock_with`): _Lock Now to Try_ writes the config of the look the page shows and
  locks with it, as the hook does.
- **swaylock-effects** (`lock_screen::is_effects`): the same binary name and version line, told apart by `--effect-blur`
  in `swaylock --help` (on standard error); only then does the page show its extras and the config get them: _Blur the
  background_ (`effect-blur=7x5`, the picture; not while the screen itself is the background, which is blurred already)
  and _Show the clock_ (`clock` and `indicator`, which keeps the indicator on screen; none while the custom indicator is
  off). swaylock stops reading its config at an option it doesn't know, so a plain swaylock never gets them.

## Brightness and night light

Neither needs a `Backend`: the brightness is live state nothing stores, and the night light is a tool started with an
argument list. The facts behind it are in the
[Sway Reference](Sway-Reference-Session-Tools.md#brightness-and-night-light).

- **Backlights** (`brightness`): `devices` reads `/sys/class/backlight` and the keyboard lights of `/sys/class/leds`
  (`*::kbd_backlight`), the screens first by preference (firmware, platform, raw), as systemd and GNOME prefer them.
  `Logind` sets one through `Session.SetBrightness` on `/org/freedesktop/login1/session/auto` over the system bus, so
  neither root nor brightnessctl is needed. A backlight never goes below 1 % (`Device::min_raw`, at least one raw step),
  so the panel can't go black; the keyboard light goes down to off. A keyboard light that reads above its
  `max_brightness` is in the firmware's automatic mode (`Level::Auto`; on ThinkPads 3 of 2): it has no percent and no
  step up or down, and the kernel caps every write at the maximum, so it can only be left by setting a step, not set. A
  backlight above its maximum is capped. Nothing is stored: the kernel or `systemd-backlight` brings the backlight back
  at boot. `sway-things brightness` uses the same code.
- **External monitors** (`brightness::ddc`): `ddcutil detect --brief` lists the displays that answer over DDC/CI,
  without built-in panels (eDP, LVDS, DSI); each is addressed by its I²C bus (`--bus`), which stays while it is
  connected. `getvcp 10` and `setvcp 10` read and set the brightness (VCP feature `0x10`). Each call takes 50 to 500 ms,
  so the page runs them off the main loop and sends a value only once the slider stood still for 0.5 s, one at a time.
  `ddc::access` opens the `/dev/i2c-*` for reading and writing (which sends nothing) to tell missing rights from a
  missing `i2c-dev` module.
- **Night light settings** (`night_light.*`, `registry::night_light`): the switch, the tool (`wlsunset` by default, or
  `gammastep`), the schedule (`sunset`, `times`, `always`), the location (`timezone` or `custom` with latitude and
  longitude), the times (`from`, `to`, `HH:MM`) and the temperatures (night 4000 K, day 6500 K, both 1000–6500 K). They
  have no sway directive; while the switch is on, `80-hooks.conf` runs `sway-things hook night-light`.
- **The plan** (`night_light::plan`): wlsunset gets `-l`/`-L` from sunset to sunrise, or `-S <to> -s <from> -d 1800`
  with fixed times, and `-t <night> -T <day>`; it wants the day warmer than the night, so an equal or warmer day becomes
  `-t <night − 1> -T <night>`. _Always on_ is that pair at any times. gammastep gets `-c` with our
  `$XDG_CONFIG_HOME/sway-things/gammastep/config.ini` (header first; a file without it is someone else's and never
  written), with `adjustment-method=wayland`, the temperatures and either `location-provider=manual` with `[manual]` or
  `dawn-time`/`dusk-time` fading over half an hour before the night ends and after it starts, kept within the day. With
  fixed times the night must span midnight (`to` earlier than `from`), as both tools want it.
- **The location** (`night_light::location`): the time zone (`TZ`, else where `/etc/localtime` points into
  `/usr/share/zoneinfo/`) and its main city's coordinates from `zone1970.tab`, else `zone.tab`. Nothing asks a service
  where the computer is; a zone without coordinates (UTC) asks for a location by hand or fixed times.
- **Starting it** (`night_light::sync`): like the clipboard history's watcher, under the session's lock `night-light`.
  The tool runs detached (`setsid -f`) with `SWAY_THINGS_NIGHT_LIGHT=<fingerprint>` in its environment, a hash of the
  tool, its arguments and the config; one whose fingerprint matches the settings is kept, the others Sway Things started
  in this session are ended, and waited for up to three seconds (gammastep fades back while it holds the displays), then
  killed. The new one's standard error goes to `$XDG_RUNTIME_DIR/sway-things-night-light.log`; 0.5 s later it must still
  run, else the last line of the log is the reason. A night light of the user's own is never ended, and none is started
  while one runs (wlsunset, gammastep, gammastep-indicator, redshift, wl-gammarelay, sunsetr, found in `/proc` without
  the marker) or an `exec` line of the user's config starts one (`night_light::own_lines`). The app runs it 0.8 s after
  the settings stood still, off the main loop.

## Notifications

The notification daemon is no `Backend` either: `crates/core/src/notifications/` asks the one that runs and writes files
for it, each in its own format.

- **Which daemon runs:** `Notifications` (zbus, on the session bus) asks the owner of `org.freedesktop.Notifications`
  for `GetServerInformation` (mako says `mako`, swaync `SwayNotificationCenter`, dunst `dunst`) and the bus for its
  process. Every call goes to that unique name, never to a well-known one: a call to a name nobody owns makes the bus
  start whichever daemon has a D-Bus service file for it, and mako and swaync both have one for
  `org.freedesktop.Notifications`. So asking never starts a daemon.
- **What starts it** (`starts`): the `exec` lines of the user's sway config where a daemon is the program run (each
  command of the line, split at `;`, `&` and `|`, `sh -c` taken apart, variables and `exec`/`env` before it skipped: not
  `pkill mako`, `systemctl restart mako` or `swaync-client`; `killall swaync; swaync` starts one), our line in
  `80-hooks.conf`, a systemd unit (the process's control group ends in `….service`), else D-Bus activation or another
  program. The config a running daemon was given with `-c` comes from its `/proc/<pid>/cmdline`. Two daemons started
  from the config are reported: only the first to take the name shows notifications (swaync and mako end when they don't
  get it). A daemon the bus starts on demand (a D-Bus service file for the name, `starts::activatable`) counts as one.
- **Do Not Disturb:** mako: its modes (`ListModes`/`SetModes` on `fr.emersion.Mako`, what `makoctl mode -a/-r` calls),
  with `[mode=do-not-disturb] invisible=1` in our file; swaync: `GetDnd`/`SetDnd`; dunst: the property `paused` of
  `org.dunstproject.cmd0`. The page follows changes made elsewhere through `PropertiesChanged` (mako ≥ 1.10, dunst),
  swaync's `SubscribeV2` and `NameOwnerChanged`, and looks again every three seconds while on screen.
  `sway-things notifications dnd on|off|toggle` does the same from a key or a bar module. mako keeps its modes across
  `Reload`, so a change of the settings leaves Do Not Disturb on. The page asks for the owner of the name again before
  it switches, so a daemon that restarted meanwhile is the one switched.
- **Settings:** the registry has the page's settings (`notifications.*`); they have no sway directive except
  `notifications.blur` (SwayFX: `layer_effects` for `notifications`, which mako and dunst use, and swaync's
  `swaync-notification-window` and `swaync-control-center`, in `90-effects.conf`). Their apply mode is _tool reload_:
  `Applier::persist` writes our files from the stored values and, when one changed, has the daemon that runs read its
  config again (mako's `Reload`, swaync's `ReloadConfig` and `ReloadCss`). A value that isn't stored isn't written, so
  the daemon's own default applies; the defaults in the registry are the daemons' own (mako 1.11, swaync 0.12.6).
  Settings the daemons share (position, display, colors, clicking) have one key; the others are per daemon
  (`notifications.mako.*`, `notifications.swaync.*`).
- **mako** (`mako::generate`): our options are global (mako reads an included file as if it stood at the line, starting
  in the global section), then `[urgency=critical]` for its timeout and the Do Not Disturb section. The files are
  written when a setting of the page (or a window color it may follow) changed, and when the daemon chosen on the page
  lacks them, never on a change of another page: our file while mako is installed, has a config or is chosen (mako
  rejects its whole config over an include it can't find), and the user's mako config, with the include line alone, only
  for a mako chosen on the page and only where none exists, the running mako wasn't given one with `-c` and there is no
  system-wide `$XDG_CONFIG_DIRS/mako/config`; otherwise the page shows the line. The include line must be written
  `include=` without blanks and with a path that starts with `/` or `~/` (mako expands no variables); one written
  otherwise is reported, since mako refuses the whole config over it. When the folder of mako's config is a symbolic
  link (into a dotfiles repository), the page says where our file lands.
- **swaync** (`swaync::config`, `swaync::style`): `config.json` is swaync's own default (the installed
  `$XDG_CONFIG_DIRS/swaync/config.json`, else the one of swaync 0.12.6 bundled in the core), then the options an import
  passed through (`notifications.swaync.other`), then the stored settings; its first member `$comment` marks it as ours.
  With nothing stored it says what swaync's default says. `style.css` goes on top of swaync's packaged style sheet,
  which swaync always loads first, and only imports: `theme.css` (the look, only a comment with nothing stored), the
  user's own stylesheet (`notifications.swaync.extra_css`, never written) and `motion.css` (the slide). The colors are
  written as named colors (`@define-color`), which both GTK 3 and GTK 4 read, and for swaync 0.12 (GTK 4) also as its
  CSS variables with the corners and the frosted preset (`frosted.css`). swaync 0.11 is built with GTK 3, which rejects
  the whole style sheet over a CSS variable, so it gets the named colors only; the version is the one the running swaync
  reports, else `swaync --version`. The panel's widgets and the buttons of its button grid are lists of names; the
  buttons run `sway-things hook quick <switch>` or `sway-things hook panel screenshot-…`, so no shell code goes into the
  config. Those that fold out (`notifications.swaync.more_buttons`) are a `menubar` widget of swaync's after the grid.
  swaync's buttons only have a label, so their icons are backgrounds in `theme.css`, told apart by their place.
  `notifications::look` says what the panel looks like with the settings, for the picture on the page. _Import My swaync
  Config_ and `sway-things notifications import-swaync` read the user's config (only read) into the settings and pass
  the options without a setting through.
- **The panel that slides** (`notifications::panel`, `sway-things hook panel`): swaync shows and hides its panel at
  once. Sliding in is a CSS animation in `theme.css`. To slide out, the hook writes the animation into `motion.css`, has
  swaync read its style again, waits for it, closes the panel and puts the file back. swaync itself closes the panel at
  once on a click beside it, so while the slide is on, its window doesn't cover the display
  (`layer-shell-cover-screen`), and the hook binds `button1` and `Escape` in sway for as long as the panel is open and
  follows the focus. The bindings take themselves away before they close the panel, and the hook ends with it, so
  nothing stays running. The shortcut and the bar's bell run the hook. What runs `swaync-client -t` instead doesn't
  slide it out: the page finds such lines in the user's sway config (`starts::panel_lines`), but not in a bar of their
  own.
- **Starting a daemon:** `notifications.start` puts `exec_always sway-things hook notification-daemon` into
  `80-hooks.conf`; the hook starts the chosen daemon with an argument list unless one runs, and notes its process id in
  `$XDG_RUNTIME_DIR/sway-things/notification-daemon.pid`. It writes our files first where they are missing (mako's, and
  swaync's config and style each); swaync gets them with `-c` and `-s`, or, if they can't be written, starts with its
  own config, which the hook reports. Choosing one in a session starts it at once over IPC. A daemon that runs and isn't
  the chosen one is ended first only if its process id is the one the hook noted; one the user started (a line of their
  config, a systemd unit, D-Bus activation) is left alone, and the page says how to switch. While a swaync config of the
  user's own exists and nothing of swaync's settings is stored, the page offers its import before swaync runs with ours,
  and `doctor` hints at it.
- **A swaync with its own config** (`handover::Handover`): swaync's package has a user unit and D-Bus service files that
  name it, so after swaync ends, the next call on the bus (`swaync-client` in a bar, a notification) has systemd start
  it again without options. Where the user manager has `swaync.service`, a drop-in that starts it with our files is what
  lasts, also when a line of the user's config starts swaync at login; that line is to name our files too. Sway Things
  writes neither and ends nothing: the page and `doctor` show both to copy, with the command that restarts swaync.
- **Clicking a notification shows its app** (`notifications.click_focus`, off by default): swaync runs
  `sway-things hook notification-click` as an action script (`run-on: action`, with `SWAYNC_DESKTOP_ENTRY` and
  `SWAYNC_APP_NAME` in its environment) beside the action itself; mako binds `on-button-left` to the hook with the
  notification's id, and the hook invokes the default action and dismisses it, as mako's own click does. The hook only
  talks to a sway whose socket (`SWAYSOCK`) is in the session's `XDG_RUNTIME_DIR`, next to the Wayland display the
  daemon shows on (`click::session_socket`); the click itself runs in the core (`click::show`, which connects to that
  socket). It finds the window by comparing the desktop entry and the app name with each window's `app_id` and Xwayland
  class and instance, never its title (`click::find`: without case, also the last part of a reverse-DNS name and without
  `-desktop`; an exact name first, else one containing the other, four letters at least). Among several, the one on the
  focused workspace wins, then one on a visible workspace, then the others, the scratchpad last: sway keeps no history
  of focus. It focuses the window by its container id (`[con_id=…] focus`), reads the tree again and moves the pointer
  to the window's middle (`seat - cursor set`), not for one still in the scratchpad. The names are only compared, never
  put into a command. It closes swaync's panel and always exits 0, with the reason on stderr.
- **Not written for dunst yet:** dunst is asked and switched, but nothing is generated for it.
