# Backends: Desktop integration

> Part of the [backends](Backends.md). What makes the apps fit the session: GSettings, the wallpaper collections and
> photos, desktop entries, default apps and autostart, the environment and the XDG desktop portals.

## GSettings

Some apps don't ask sway: GTK apps take their cursor theme and size from `org.gnome.desktop.interface`, and GTK,
libadwaita and the browsers their theme, icons, fonts, text size and light or dark style. A setting with a GSettings key
(`Setting::gsettings`) is copied there by `crates/core/src/gsettings.rs`, through GIO, so the schema and the backend
(dconf) are the desktop's. The schema is looked up first, so a missing one is an error, not an abort. A text or a choice
goes to a string key (an enum key takes the choice's id), a whole number to an integer key, a decimal to a double key. A
setting takes its key as it is: its name says what the key turns on, and its default is the schema's. A key that is on
by default is a switch that starts on (`enable-animations` is _Animations_, not _Reduce animations_), so the row,
`sway-things get` and `gsettings get` always say the same.

- **Only in GSettings:** the settings of Apps Look & Feel (`look.*`, except the look of Qt apps, which is environment
  variables, see [Environment](#environment)) and Accessibility (`accessibility.*`, also in
  `org.gnome.desktop.a11y.interface`) have no sway directive. Without a stored value, their row and `sway-things get`
  show what GSettings has now (`SettingView::with_desktop`, source _GSettings_), so a theme picked with another tool is
  what the page says; the app follows changes of the schema while it runs. A change of the cursor theme shows sway's
  value, not GTK's, since sway draws the cursor. GTK 4, libadwaita and the browsers learn the style only from the
  Settings portal, so the page tells to install xdg-desktop-portal-gtk when no portal reports
  `org.freedesktop.appearance` `color-scheme` ([XDG desktop portals](#xdg-desktop-portals)), and when the schema itself
  is missing. GTK 4.22 and later read every key only from the portal, so Accessibility shows the same note, worded for
  its settings; libadwaita still reads high contrast from GSettings without one.

- **After each change** (set, reset, "Let My Config Win", a settings file changed on disk) the `Applier` copies the
  settings of the changed directive: a stored value is written, and once nothing is stored the key is reset to its
  schema default. A key that can't be written (no schema, locked) is reported with the change (`not_copied`), which is
  made anyway; the CLI prints a warning.
- **At login and each reload** `80-hooks.conf` runs `sway-things hook gsettings` while such a value is stored. It writes
  the stored values again and leaves the other keys alone, so a `settings.toml` from another machine reaches dconf too,
  and a cursor set with another tool stays while Sway Things stores none.
- **A stored value changed elsewhere** (nwg-look, a day/night script): the row keeps showing the stored value and says
  what apps use now (`SettingView::changed_elsewhere`); Sway Things writes its own again when sway starts or reloads. A
  setting another one depends on is read the same way, so subpixel smoothing set elsewhere unlocks the subpixel order.
- **Nothing that keeps values:** without dconf, GIO keeps values in memory, so a write works and is lost. Such a write
  is reported like a missing schema (`GSettingsError::NotKept`), and the page says to install dconf.
- **`doctor`** checks every stored value with a key without writing it, against the key's type and range (an enum's
  values), and warns about one GSettings can't take (no schema or key, locked, out of range, nothing keeps it), with a
  hint for each: apps that read it there don't get it.
- **Tests** never touch the user's dconf: `Applier::with_session` and `without_session` copy nothing until
  `set_gsettings` names a store, and the tests use `MemoryGSettings`. Only `Applier::connect` (the app and the CLI) uses
  GIO.

Planned with the trait: if an unknown tool or a custom script is in charge (e.g. an `exec ~/.local/bin/my-wallpaper.sh`
line), `detect()` reports **managed externally by file:line**. The page explains this and offers a handover. It never
fights the script.

For wallpapers, `wallpaper::starters` lists the `exec` and `exec_always` lines of the user's config that start a known
wallpaper tool (swaybg, swww, wpaperd, hyprpaper, mpvpaper, waypaper, azote, …) or a program whose name contains
"wallpaper", also inside a shell command. Such a tool draws a layer of its own over or under the background of
`output … bg`, so the Wallpaper page names them, one notice per program with its lines, and a button that opens the
first in the editor. A line that runs `sway-things` itself isn't one.

## Automatic style

`look.style` set to `auto` is light by day and dark at night (`crates/core/src/look/schedule.rs`). GSettings has no such
value: it gets `prefer-light` or `prefer-dark` and, for GTK apps that don't follow the style, the GTK theme picked for
each (`look.gtk_theme_light`, `look.gtk_theme_dark`), always both together. While it is on, the stored `look.gtk_theme`
isn't used, `hook gsettings` leaves both keys alone, and the row doesn't call them changed elsewhere. A style that
doesn't turn brings the stored GTK theme back; without one, the key keeps the theme of the last turn.

- **When it turns:** from sunset to sunrise, or at two fixed times. The sun's times are worked out on the computer
  (`look/sun.rs`, within a minute or two of the published ones), for the location entered by hand for the night light,
  else for the place of the time zone. Where the sun doesn't set or rise that day, the style stays and is looked at
  again a day later. A time zone without a place (UTC) and two equal times are reported, and nothing is written.
- **What turns it:** `sway-things hook style`, run by `80-hooks.conf` at every start and reload of sway and by a
  transient timer (`systemd-run --user`, no unit file). Fixed times are one timer that comes back every day in local
  time; for sunset and sunrise the hook starts the timer for the next one each time, in full seconds and never before
  the turn. The style and the timer go by one look at the clock, so a turn between them isn't missed. A turn missed
  during suspend happens on waking up. Each timer is `sway-things-style-<milliseconds>`, since the hook starts the next
  one while its own service still has its name. A change of a setting writes the values at once, and the timer follows
  once the settings stood still.
- **When it stops:** the hook ends the timer once the style is another one, or the sway that started it is gone, so it
  never changes the style of another desktop.
- **Without systemd** the style turns only when sway starts or reloads, which the page says.
- **darkman** does the same job. While it runs (its control socket takes a connection, or its name is on the session
  bus), the hook changes nothing and starts no timer, and the page says so. darkman isn't the backend, since it has no
  fixed times and Debian and Ubuntu don't package it
  ([Sway Reference](Sway-Reference-Desktop-Integration.md#environment-and-portals)).

## Wallpaper collections

`crates/core/src/wallpaper/` holds the collections: named sets of pictures and folders (a folder adds the pictures in
it, read each time) with when the picture changes (`login`, `daily`, `interval` with the minutes, `never`), the order
(`shuffle` never shows the same picture twice in a row; `in_order`) and the pictures it leaves out
(`collection.left_out`), which stay in it but don't take turns. Sorting (`Collection::sorted_as`) stores every picture
on its own before the folders, so a picture that comes later is the last one. A folder that is removed
(`Collection::without`) takes its pictures along, but not a folder in it that was added too. An output shows one when
`wallpaper.collection` names it.

- **The link:** the `bg` line of such an output names a symbolic link in `$XDG_STATE_HOME/sway-things/wallpaper/`
  (`all`, or `output-<identifier>` with the identifier escaped like `systemd-escape` does, since it comes from the
  screen and may hold anything; `Paths::wallpaper_link`), which points at the current picture. The `bg` setting renders
  the link through `Values::wallpaper_picture`, which `State` answers from its `Paths`, so the registry reads neither
  the environment nor the disk. The generated config stays the same while the pictures change, and sway shows the
  current one at login and after a reload. The link is replaced atomically, and its own modification time is the time of
  the last change. Before a `bg` line naming it is applied or written, `prepare` makes the links that are missing or
  point outside the collection; a collection without pictures gets a color line.
- **Changing:** `wallpaper::next` moves the link on and sends the output's `bg` command again; for every output it sends
  the commands of the outputs with a background of their own after it, since `output *` at runtime replaces theirs.
  `wallpaper::show_picture` does the same for a chosen picture of the collection, or the first picture of one of its
  folders by name (`first_picture`), read on the blocking pool; the collection goes on from there, at the time it would
  have. `previous` goes back: in order to the picture before, shuffled to the one shown before, from a list of the last
  50 in `wallpaper/before/` (`before.rs`). The front ends reach them and `wallpaper::login` through the applier's
  session (`sessions_mut().wallpaper()`, a `wallpaper::Cycle`).
- **What comes next:** `wallpaper::outlook` says when the next picture comes (for an interval, from
  `systemctl --user list-timers`) and whether there is one to go on or back to.
- **No daemon:** while any output shows a collection, `20-output.conf` ends with one `exec sway-things hook wallpaper`,
  which names no output, so no identifier of a screen reaches the shell that runs the line. For each output with a
  collection, it changes the picture if its time has come (at every login for `login`; for `daily` once the local date,
  in the system's time zone read by `jiff`, differs from the date of the last change; for `interval` when it has passed
  since the last change) and starts a transient systemd user timer, `sway-things-wallpaper[-<identifier>]` (escaped like
  the link; `systemd-run --user`, no unit file), that runs `sway-things wallpaper next --due` (with
  `--device <identifier>` as an argument of its own for one output) with the session's `SWAYSOCK`: for `daily` at the
  start of every local hour (`--on-calendar=hourly`), so the first run after midnight changes the picture, also after a
  suspend or a change of the time zone; else at the interval. After a change of a wallpaper setting, the applier starts
  the timers again (`FollowUp::RescheduleWallpaper`, [Applying Settings](Applying-Settings.md)) unless they are those it
  last started. A timer whose session ended stops itself. Without a systemd user manager, pictures change at login only,
  and the app offers only that.

## Wallpaper photos

The Sway Things wallpaper photos are by the people behind Sway Things and photographer friends, kept in their own
repository, [mowi12/sway-things-wallpapers](https://github.com/mowi12/sway-things-wallpapers). Their license allows only
their use as a wallpaper with Sway Things, so no package carries them, and the app downloads them when the user asks.
This is the one network access of Sway Things ([rule 7](../CONTRIBUTING.md#engineering-rules-non-negotiable)).

- **The index:** `crates/core/src/wallpaper/photos/wallpapers.toml` (in the crate, so it builds on its own) is a copy of
  the photo repository's index at one tag, with the tag added: per photo its path, title, photographer, copyright,
  license, width, height, bytes and SHA-256. `scripts/update-wallpapers.sh TAG` writes it; the core embeds it
  (`wallpaper::photos::Index::builtin`) and checks every entry, and a unit test makes sure the built-in one passes. A
  path is a relative path of lowercase letters, digits, dashes and dots ending in a picture, and no two photos share a
  file name.
- **The download** (`wallpaper::photos::download`, blocking): curl as an argument array
  (`--fail --proto =https --tlsv1.2 --max-filesize <bytes>`, no `--location`; it gives up when the server doesn't answer
  for 30 s or sends less than 1 kB/s for 30 s) fetches
  `https://raw.githubusercontent.com/mowi12/sway-things-wallpapers/<tag>/<path>` into a hidden `.part` file in
  `$XDG_DATA_HOME/sway-things/wallpapers/`. The file is renamed into place only if its SHA-256 matches; otherwise it is
  removed. A failure says what it was: curl missing, the network (curl's message), the server's limit (HTTP 429 or 403),
  a wrong file, or the disk. A photo counts as downloaded when its size and SHA-256 match, so the photos of a new tag
  are found as missing. `remove` takes away only the index's files, and the folder once it is empty.
- **The CLI:** `sway-things wallpaper download` needs neither the settings nor sway. It says how many photos and
  megabytes it fetches to which folder and asks on the terminal, unless `--yes`; without a terminal it refuses. It names
  each photo that failed and keeps the others.
- **The page:** until the collection _Sway Things_ exists, the Collections tab ends with a row that offers it, with the
  number and size of the photos. _Download…_ opens a download panel, which takes the place of the collections: how many
  photos there are and their size from github.com, or how many are on disk, the folder they are saved in, _Download_ and
  _Remove Downloaded Photos…_ (asks first). Which are on disk is checked off the main context. _Download_ shows the
  progress per photo in the panel, then adds the collection _Sway Things_ with the download folder as its member and
  opens it, unless a collection by that name exists; the folder is read each time, so photos of a later tag join it. The
  folder stays in the collection _Sway Things_ (`photos::is_fixed`, by its path, with `~/` or without): it has no button
  there that takes it out, while the user's own pictures and folders in it can be removed as in any other. _Remove
  Downloaded Photos…_ is the way to take the photos away. Nothing is shown as a wallpaper until the user picks the
  collection. Photos that failed are named in the panel, and _Download_ tries them again. When a later release brings
  photos that aren't on disk, the open collection offers _Download N New Photos_. A downloaded photo shown on a display
  names its title and photographer in the lines below, and so does its tooltip. Without curl, _Download_ is off and its
  tooltip says it needs curl.

## Apps and autostart

`crates/core/src/apps/` serves the Apps & Autostart page. The facts behind it are in the
[Sway Reference](Sway-Reference-Desktop-Integration.md#apps-and-autostart).

- **Desktop entries** (`entry`): the `[Desktop Entry]` group of a `.desktop` file, read no larger than 256 KiB; strings
  with their escapes (`\s`, `\n`, `\t`, `\r`, `\\`), lists split at `;` (`\;` is part of an item), booleans, localized
  strings looked up for each language as `ll_CC@mod`, `ll_CC`, `ll@mod`, `ll`, then the key without a locale. `Exec` is
  split into arguments as the spec quotes it (double quotes with `\"`, `` \` ``, `\$`, `\\`; single quotes and a
  backslash outside quotes as GLib and systemd read them) and its field codes are filled in for a start without files:
  `%f %F %u %U` and the deprecated codes go, `%i` becomes `--icon <Icon>`, `%c` the name, `%k` the file, `%%` a `%`.
  Names, icons and command lines are someone else's data: they become label text, an icon name or image file, or an
  argument array, never a shell string.
- **Installed apps** (`installed`): the entries below `applications/` of `$XDG_DATA_HOME` and `$XDG_DATA_DIRS`, each
  under its desktop file ID (the path with `/` as `-`). The first directory with an ID wins; `Hidden=true` there hides
  the ID, a `TryExec` program that isn't installed too. `OnlyShowIn`/`NotShowIn` decide by the first desktop of
  `XDG_CURRENT_DESKTOP` either names, as `systemd-xdg-autostart-condition` does.
- **Terminal and launcher** (`launchers`, settings `apps.terminal`, `apps.launcher` and their `…_keys`): a command line
  each, empty while the user's own binding is kept. The page offers the known terminals and launchers in `PATH` (foot,
  Alacritty, kitty, …; fuzzel, `wofi --show drun`, `rofi -show drun`, …) and other `TerminalEmulator` entries by their
  program. The bindings go to `50-bindings.conf` (see [Key bindings](Reading-Sway.md#key-bindings)) and change live like
  the page's other bindings. The user's `$term` and `$menu` can't be changed for their lines, since sway replaces a
  variable when it reads a line; the page shows them and what the user's config binds to the keys.
- **Default apps** (`mime`, settings `apps.default.*`): web browser, file manager, mail, image viewer, PDF viewer, video
  and music player, text editor, terminal, each with its MIME types (`x-scheme-handler/https`, `inode/directory`,
  `application/pdf`, …). Candidates are the installed apps whose `MimeType` has the kind's main type (for the terminal
  also `TerminalEmulator` entries), `NoDisplay` ones included. `sway-mimeapps.list` names the chosen app in
  `[Default Applications]` for the types of its kind that it opens (all of them for one that isn't installed);
  `sway-xdg-terminals.list` names the terminal for `xdg-terminal-exec`, which GLib 2.76+ and the
  [editor](Reading-Sway.md#editor) start `Terminal=true` apps with. What opens a type now follows the spec: the lists in
  order (`$XDG_CONFIG_HOME`, `$XDG_CONFIG_DIRS`, then `applications/` of the data directories; in each the
  `<desktop>-mimeapps.list` of every desktop of `XDG_CURRENT_DESKTOP`, lowercase, then `mimeapps.list`), the first
  installed ID of `[Default Applications]` winning; without one, the first installed app of `[Added Associations]`, else
  the first that opens the type, in both cases not one in `[Removed Associations]`. A row says whether Sway Things' list
  wins, and which list does instead.
- **Autostart entries** (`autostart`, setting `autostart.entries`): `exec <command line>` or `app <desktop file ID>`,
  switched off with `#` and a space in front. `70-autostart.conf` has an `exec` line for each one switched on, the
  command line as one quoted argument (`SwayCmd::exec`): sway defers `exec` while it reads the config and runs the line
  through `execute_command` later, which replaces `$$` once and hands a single quoted argument to `sh -c` without its
  quotes, so the shell gets exactly the command line (a test runs both renderings through the port of sway's parser). An
  app runs `sway-things hook launch <ID>`, which reads its desktop entry when it starts (an update of the app changes
  nothing here) and starts its arguments with `Path` as the working directory, in a terminal for `Terminal=true`
  (`xdg-terminal-exec` first, so the terminal chosen on the page counts only where it is installed; else a known
  terminal whose option takes the command as separate arguments: `-e` of Alacritty, Ghostty, Konsole and xterm, `--` of
  Console and GNOME Terminal, `-x` of Xfce Terminal; not Tilix, whose `-e` takes one string). An app with
  `DBusActivatable=true` and no `Exec` is activated over the session bus (`org.freedesktop.Application.Activate` on the
  ID's bus name and object path). A hidden app or one whose `TryExec` program is missing is reported as such. The ID
  consists only of letters, digits, `-`, `_` and `.` (no `/`, so nothing leads out of the directories), and an entry's
  command line can't start with `-`: an option of sway's `exec` (`--no-startup-id`) would reach the shell as its
  command. _Start Now_ and _Start Them Now_ save what isn't saved yet (the systemd unit, an entry just changed), then
  send the same `exec` over IPC, built by the core (`Entry::command`, `Runner::command`).
- **The user's `exec` lines** (`hand_written`): every top-level `exec` and `exec_always` of the user's config with file
  and line, and the runner of XDG autostart entries one starts (`dex` with `-a`/`--autostart`, or a line naming
  `xdg-desktop-autostart.target` or Sway Things' unit; a session target such as `sway-session.target` counts only
  through `xdg-desktop-autostart.target` being active).
- **XDG autostart entries** (`xdg_entries`): `$XDG_CONFIG_HOME/autostart`, then `autostart/` of `$XDG_CONFIG_DIRS`; the
  first file of a name counts, as for the runners. Each says whether it starts in this session: `Hidden=true`,
  `OnlyShowIn`/`NotShowIn`, a missing `TryExec` program, an `Exec` program that isn't installed, no `Exec`.
  `X-GNOME-Autostart-enabled=false` is only read by GNOME's session; dex and systemd start such an entry, and the page
  says so. A file of the user's is theirs (Open in Editor); one that starts with the header of the generated files is
  Sway Things' override and shows the system entry it switches off.
- **Switching off a system entry** (`autostart.hidden`): Sway Things' own `~/.config/autostart/<ID>.desktop` with
  `Hidden=true`, written only where no file of that name exists; switched on again, the file is deleted.
- **The runner** (`autostart.runner`: `none`, `systemd`, `dex`): sway starts no XDG autostart entries itself.
  - `dex` becomes `exec dex --autostart --environment sway`. Its apps inherit all of sway's environment.
  - systemd's `xdg-desktop-autostart.target` refuses a manual start (`RefuseManualStart=yes`), so `systemd` has Sway
    Things write its own user unit `sway-things-autostart.target` (`Wants=` and `Before=` the target) and
    `exec sway-things hook autostart`. At each start of sway the hook hands the session's variables to the user manager
    (`systemctl --user import-environment`: `WAYLAND_DISPLAY`, `DISPLAY`, `SWAYSOCK`, `I3SOCK`, `XDG_CURRENT_DESKTOP`,
    `XDG_SESSION_TYPE`, `XCURSOR_THEME`, `XCURSOR_SIZE`, those that are set, as sway's own `50-systemd-user.conf` and
    sway-systemd do), runs `daemon-reload` (the generator reads the autostart entries again, and a unit written since is
    known), stops Sway Things' unit and `xdg-desktop-autostart.target` and waits, then starts the unit. The stop is what
    makes it robust: the user manager can outlive a sway session (lingering, a login on a TTY or over ssh, a second
    session), and starting a target that is still active can't be relied on to start anything anew. It ends no app,
    since `Wants=` carries no stop and the entries' services aren't part of the targets; an entry whose service still
    runs isn't started twice. The alternative of binding the unit to the session needs a unit that ends with it, which
    nothing provides without a session manager.
  - Apps started by systemd get the user manager's environment plus the variables imported, not sway's whole
    environment: `PATH` stays the user manager's (a login shell's `PATH` would change every service of the user), and
    secrets such as `SSH_AUTH_SOCK` aren't copied. The user manager is shared by all sessions of the user: a second or
    nested sway that starts the hook points the variables, and so apps started later through systemd, at its own
    display.
  - The page and `doctor` tell what runs the entries now: the target active in this session (a systemd session such as
    uwsm or sway-systemd), a line of the user's that runs `dex` with `-a`/`--autostart` as an argument or starts
    `xdg-desktop-autostart.target` or Sway Things' unit, or Sway Things. With none, the offer is systemd if the target
    is known (`systemctl --user show`), else dex if it is installed. With two (dex next to dex or systemd; whatever
    starts systemd's target counts once, since starting it again does nothing), a warning that each entry may start
    twice. While the target runs only because Sway Things' unit started it before the runner was changed, the page says
    the change applies at the next login instead.
- **Files of other programs** (`files`): `sway-mimeapps.list`, `sway-xdg-terminals.list`, the overrides and the systemd
  unit start with the header of the generated files and are recorded in `manifest.toml` with their hash, like the sway
  files. `Applier::persist` writes them after the sway files, for the user's directories (`Applier::set_apps_dirs`;
  appliers made for tests write none): a missing one is created without replacing anything (`atomic::create_new`:
  written next to its place, then linked there, which fails if a file appeared meanwhile), one of Sway Things as it
  wrote it is replaced (through a symbolic link, like the sway files), and one no longer needed is deleted, only then (a
  link to it stays); someone else's file, a dangling link, or a file of Sway Things changed since, is left alone and
  reported (`Persisted::others`, kept by `manifest::keep`). For the default apps only the chosen apps are looked up, not
  every installed one, so a save stays cheap.

## Environment

`crates/core/src/environment/` writes Sway Things' environment.d file for the Environment page and every other page
whose settings are environment variables. The facts behind it are in the
[Sway Reference](Sway-Reference-Desktop-Integration.md#environment-and-portals).

- **Variables from the registry:** a setting declares the names it owns and a function that makes its variables from its
  value (`SettingBuilder::environment`; a name ending in `*` owns every name it starts, for `LC_*`).
  `environment::variables` collects them in the order of the registry; a name written twice keeps the later value, and a
  variable with a name environment.d can't take or a value with a control character is left out. A value is written as
  it is where that is unambiguous, else in double quotes with `"`, `\` and `` ` `` escaped and `$` doubled
  (environment.d expands variables after taking the quotes away); a setting that checked a value in environment.d's own
  syntax can mark it to be written as it is.
- **The file:** `$XDG_CONFIG_HOME/environment.d/50-sway-things.conf`, with the header of the generated files, kept like
  the files of the Apps & Autostart page (created where none is, replaced while it is ours, deleted once no setting
  writes a variable; someone else's file is never touched). After it changed, `Applier::persist` runs
  `systemctl --user daemon-reload`, so the user manager reads environment.d again for the services it starts from then
  on and doesn't keep the old variables when it outlives a quick logout. sway and the apps it starts get them at the
  next login, so the settings apply after re-login.
- **Wayland for older apps:** four switches, off by default, each one variable whose value falls back to X11 where an
  app has no Wayland support: `QT_QPA_PLATFORM=wayland;xcb`, `SDL_VIDEODRIVER=wayland,x11`,
  `_JAVA_AWT_WM_NONREPARENTING=1`, `ELECTRON_OZONE_PLATFORM_HINT=auto`. Firefox, Chromium 140 and Electron 38 need
  nothing.
- **The look of Qt apps** (`look.qt_theme` on Apps Look & Feel, owns `QT_QPA_PLATFORMTHEME` and `QT_STYLE_OVERRIDE`):
  `default` writes nothing, `portal` writes `QT_QPA_PLATFORMTHEME=xdgdesktopportal` (Qt 6 apps follow the style, live
  from Qt 6.7 on), `gtk` writes `gtk3` (the colors of the GTK theme in Qt 6.5 and later), `qtct` writes `qt5ct`, which
  qt5ct and qt6ct both answer to, and `kvantum` writes `xdgdesktopportal` and `QT_STYLE_OVERRIDE=kvantum`. Kvantum's
  theme, and with it whether apps are dark, is the one picked in Kvantum Manager; qt5ct's and qt6ct's palette is their
  own. Sway Things writes neither program's file. `look::qt` tells which Qt finds the plugin of each look in the
  distributions' plugin directories (`platformthemes/`, `styles/`), the packages that install it and the program that
  sets it up (qt6ct before qt5ct, Kvantum Manager); the app reads them once at startup (`themes::preload`).
- **The user's own variables** (`environment.variables`, a list of `NAME=value`): written after the variables of every
  other setting, as typed. `environment::syntax` (defined in `registry::environment::syntax`) reads environment.d's
  syntax as systemd's generator does (comments, quotes only at the start of a value, backslashes, lines that go on after
  a `\`, invalid names and empty values ignored) and expands `$NAME`, `${NAME}`, `${NAME:-default}`,
  `${NAME:+alternate}` and `$$`. A typed value is held to more: one line, quotes closed, no `\` at its end, not empty,
  and every `${…}` closed and of those forms (`syntax::check_value`). The name is refused where the session sets it
  itself (`HOME`, `USER`, `LOGNAME`, `SHELL`, `XDG_RUNTIME_DIR`, `XDG_SESSION_*`, `XDG_CURRENT_DESKTOP`,
  `WAYLAND_DISPLAY`, `DISPLAY`, `SWAYSOCK`, `I3SOCK`, `DBUS_SESSION_BUS_ADDRESS`) and, in the editor, where a setting
  owns it (a switch of the page, `LANG` and `LC_*` of Region & Time, `QT_QPA_PLATFORMTHEME` and `QT_STYLE_OVERRIDE` of
  Apps Look & Feel); `PATH` must keep `$PATH` or `/usr/bin`. A stored item with an owned name stays valid
  (`check_stored`, set before the setting took the name, or through the CLI): it is written while the setting writes no
  variable of that name, and left out once it does (`environment::written_instead`), with a warning on its line. `PATH`,
  `LD_PRELOAD`, `LD_LIBRARY_PATH`, `XDG_CONFIG_HOME`, `XDG_DATA_DIRS` and `XDG_CONFIG_DIRS` are taken with a warning.
  The stored check is the setting's `check_text`, so the CLI and a hand-edited `settings.toml` are held to it too; the
  CLI splits a list at commas, so a value with a comma is set in the app.
- **Variables set elsewhere** (`environment::files`): every `.conf` file of `~/.config/environment.d`, `/etc`, `/run`,
  `/usr/local/lib` and `/usr/lib/environment.d` in systemd's order, with what Sway Things will write in place of its own
  file. For each line, the later line that replaces it (one that sets the name again without referring to it; one that
  refers to it, `PATH=$PATH:/x`, builds on it), and its value expanded in order from the user manager's environment
  (`systemctl --user show-environment`). The page shows them read only, with file:line, _Open in Editor_ for the user's
  own files, "Overrides yours" and "Overridden by …"; a row of a setting that writes variables (the switches, Region &
  Time's) says when a later file sets one of them again.
- **Does the session read it?** (`environment::session`) Only the user manager reads environment.d by itself; sway gets
  the variables only if whatever starts it runs the environment.d generator first. The page reads the environment of the
  sway that runs the session from `/proc/<pid>/environ` (the pid is in the name of `$SWAYSOCK`, the start is the
  socket's time) and, when a variable of the file is missing there although the file is older than sway, shows a notice
  with the line to run before sway starts (`set -a; eval "$(<generator>)"; set +a`, with the generator of the system) to
  copy. Variables in environment.d's own syntax aren't compared, since only the generator knows what they expand to.

## XDG desktop portals

`crates/core/src/environment/portals/` checks what screen sharing, screenshots of other apps, the file pickers of
sandboxed apps and the dark style need on sway, for the Environment page and `sway-things doctor`. The facts are in the
[Sway Reference](Sway-Reference-Desktop-Integration.md#environment-and-portals).

- **Installed:** xdg-desktop-portal by its D-Bus service file (`$XDG_DATA_HOME`, `$XDG_DATA_DIRS`) whose `Exec` program
  exists, and xdg-desktop-portal-wlr and -gtk by their `.portal` file and their service. A missing one is shown with its
  package and [how to install it](Backends.md#installing-what-is-missing).
- **Configured:** the backends from the `.portal` files of `$XDG_DATA_HOME`, `$XDG_DATA_DIRS` and `/usr/share`, sorted
  as xdg-desktop-portal sorts them; the configuration that wins, searched as it searches; and the backend of
  `ScreenCast`, `Screenshot`, `FileChooser` and `Settings` under it, with the `UseIn` and gtk fallbacks. It needs a fix
  when `ScreenCast` isn't wlr or nothing serves `FileChooser`. `XDG_DESKTOP_PORTAL_DIR` narrows the search to one
  directory, as for xdg-desktop-portal.
- **The fix in our own file:** `environment.portal_config` writes `~/.config/xdg-desktop-portal/sway-portals.conf` with
  the header of the generated files and the choices Arch and Fedora ship with sway (`default=gtk`, wlr for `ScreenCast`
  and `Screenshot`, `Inhibit=none`), kept like the other files of other programs. It is only written where the user has
  neither a `sway-portals.conf`, nor the `<desktop>-portals.conf` of a desktop of `XDG_CURRENT_DESKTOP`, nor a
  `portals.conf` there: in that directory ours would win over them. With such a file, the page shows it read only with
  _Open in Editor_ and the lines to copy. After the file changed, `Applier::persist` runs `systemctl --user try-restart`
  of xdg-desktop-portal, -wlr and -gtk, so the running portals read it; those that don't run read it when they start.
- **Session variables:** `systemctl --user show-environment` must have `WAYLAND_DISPLAY` and `XDG_CURRENT_DESKTOP`,
  since the user manager starts the portals. `environment.pass_session_variables` generates
  `exec systemctl --user import-environment …` and `exec dbus-update-activation-environment --systemd …` into
  `70-autostart.conf`, with the fixed names `sway-things hook autostart` hands over too
  ([Apps and autostart](#apps-and-autostart)), written as keywords without quotes; applied live, sway runs them at once.
  A line of the user's config that runs `systemctl --user import-environment` reads as the switch on.
- **Running:** `org.freedesktop.portal.Desktop` has an owner on the session bus (`NameHasOwner`, which starts nothing).
  The portal is D-Bus activated, so not running is a warning: it starts when an app asks.
- **Light/dark and contrast preference** (`environment::portals::appearance`): `Appearance` reads the Settings portal's
  `org.freedesktop.appearance` `color-scheme` and `contrast` over zbus on the session bus, with `ReadOne` (portal
  version 2) and else the older `Read`, which wraps the value in one more variant; `None` without a portal or a backend
  that has the setting. A `contrast` other than 1 counts as the usual one. `Appearance::changes` follows
  `SettingChanged`. Apps Look & Feel asks it whether a portal reports the style, and the app follows it on GTK before
  4.20. The tests run it against a stand-in portal on a private bus (`environment::portals::stand_in`), version 2 and
  older.
- **Output chooser** (`environment::screencast`): how xdg-desktop-portal-wlr asks which display to share,
  `environment.screencast_chooser`: _Default_ writes nothing, so xdpw picks the first chooser it finds; _slurp_ writes
  `chooser_type=simple` and `chooser_cmd=slurp -f %o -or`; _menu_ `chooser_type=dmenu` with the fixed command of the
  first launcher installed (`fuzzel --dmenu`, `wofi --dmenu`, `rofi -dmenu`, `bemenu`, `wmenu`); _output_
  `chooser_type=none` and `output_name` from `environment.screencast_output`, which takes only letters, digits, `.`, `_`
  and `-`. xdpw runs `chooser_cmd` through `sh -c`, so only these fixed commands are written. Where the tool isn't
  installed or no display is chosen, no file is written and xdpw picks itself; the page shows such an option insensitive
  with its reason and the install command to copy. The file is our own `~/.config/xdg-desktop-portal-wlr/sway`, kept
  like the other files of other programs and only written where the user has neither a `sway`, nor the file of another
  desktop of `XDG_CURRENT_DESKTOP`, nor a `config` there; with one, the row is read only and names it with _Open in
  Editor_. The page says when ours replaces a file in `/etc/xdg/xdg-desktop-portal-wlr`, and when `XDG_CURRENT_DESKTOP`
  doesn't name sway, so xdpw wouldn't read it. After the file changed, `Applier::persist` runs
  `systemctl --user try-restart xdg-desktop-portal-wlr`.
