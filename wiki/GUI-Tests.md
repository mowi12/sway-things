# GUI Tests

> Part of [Testing](Testing.md). The tests of the app's window on a display, which run in the sway containers.

## GUI

`crates/gui/tests/gui/` (`main.rs` and a module per area, sharing the fixtures of `common.rs`), run by
`scripts/check-integration.sh` on the headless sway of the sway containers (skipped by a plain `cargo test`; SwayFX
draws no frames in a container): the window with each page open (config lines shown, groups expanded), drawn in light
and dark and scrolled through a window height at a time, must reach WCAG AA contrast (4.5:1, large text 3:1). The check
reads what GTK draws: the render nodes say where each text is and which colors are painted under it (after opacity; the
worst stop of a gradient), and the rendered pixels give the text color as the user sees it. Lone characters, such as
those on the keys of the keyboard layout's picture, count together by color, font and background, since a stroke can be
thinner than a pixel. The same check runs on a gallery that only the tests build (`gallery.rs`): every kind of message
inline and framed, and every block of one, so a message a page shows only in a rare state is checked too.

GTK runs on one thread, so the tests are a plain program (`harness = false`) that runs its checks group by group
(`links`, `bluetooth`, `contrast (dark)`, …) and reports every check at the end. A check that panics fails its group
with the panic's message, and the next group still runs; a panic inside a callback GTK calls still ends the program,
since it can't unwind through GTK. `-- --list` prints the groups, one test each; a name after `--ignored` runs only the
groups whose name contains it (`--exact` for the group of exactly that name, `--skip NAME` leaves some out), so one
group can be rerun in a container: `cargo test -p sway-things-gui --test gui -- --ignored bluetooth`. A single check
can't be selected: a group's checks share its windows and stand-ins, and their names are known only once it runs.

GTK only prints a warning when a layout measures a widget below its minimum
(`Trying to measure … but it needs at least …`), so `measured.rs` collects these warnings with a GLib log writer, and
each group of checks gets one more check that fails on the ones it caused.

A blocking call on the main context that the static analysis misses (R5 can't follow a method call on a value, and its
`std::process` check guesses) shows at run time: the checks run the main loop one dispatch at a time (`run_until`), and
`stalls.rs` times each `context.iteration(false)`. One dispatch is one source's callback, so a slow one is a blocking
call on the main context; the checks' own code runs between the dispatches and is never blamed (a free-running timer
that measured its own lateness would blame it). The dispatches while a shown window hasn't painted its first frame don't
count, since GTK lays out and draws the whole window then. Each group of checks prints its slowest dispatches on stderr
(`main context: the slowest dispatches of …`) and gets a check of its own, `no callback blocks the main context`, which
fails on a dispatch longer than 250 ms (debug builds drawing with the CPU; 100 ms would fail now and then). It runs
wherever the GUI tests run: in the two sway containers (SwayFX draws no frames in a container). The static analysis gets
no new patterns for blind spots this watch covers.

The watch never times what a check does itself, such as setting a value or opening a page. The group `performance` does:
each step runs inside a dispatch, as an event handler would, and every dispatch until the main loop has been quiet for
300 ms is timed. Its steps are the start of the window, opening every page twice and again after the text size changed,
the text size (through GTK's `gtk-xft-dpi`, as a change of the desktop's text scaling does), the gaps, the opacity, the
focus color, the wallpaper's color and a collection of 30 pictures. It prints a table of the steps, the slowest first,
with the longest dispatch, the time blocked in all and the major page faults (pages of mapped files read from disk), and
fails on a dispatch longer than 500 ms. With `SWAY_THINGS_MEASURE_CHANGED` set it marks where each step starts in that
measurement's lines.

- Keyboard: arrow keys move through the sidebar without opening pages, Enter opens one, Esc goes back from the content.
- The window at rest: a page comes in when another one is opened, also while the one before is still on its way, sway
  draws the title bar, and with the animations on the window draws no frames once everything has arrived, on a page,
  beside the icons and with the list open.
- Narrow mode: each of the pages whose widths decide the threshold (Mouse & Touchpad, Keyboard, Windows, Window
  Behavior), groups expanded, fits next to the sidebar at the threshold with every row's controls beside its text
  (measured from each row's width beside, since a tiled window can't be resized) and the window can get narrower; every
  page fits beside the icons in 544 px (a third of a laptop screen) and scrolls sideways when narrower; a slider row
  shrinks its slider first, then moves its controls below its text and gets higher; a row whose text can't wrap (the
  tabs of the Wallpaper page) keeps its controls beside it only while it gets its minimum width; narrow (the tests move
  the threshold, since a tiled window can't be resized), only the icons stay beside the page, one of them opens the list
  over it, opening a page closes the list and moves the focus to the page, Esc goes to the icon of its group, switching
  keeps the page, the focus and the list for whoever is in it, a search on the page opens the list with the results and
  the focused field, a result and a deep link show their page and focus their row, and the sidebar is checked for
  contrast in each of its states, light and dark.
- Deep links: a link opens its page, a link to a setting tints its row, focuses its control and the tint goes again, one
  to a member of a folded group unfolds the group first, and one to a row hidden for want of devices only opens the
  page.
- Welcome: without the include line the window opens on the welcome screen with the line, _Look Around First_ and
  opening a page lead to the pages with the banner, whose button leads back, its spinner turns again after coming back
  (compared on the drawn pixels, with animations on: a spinner's animation doesn't restart by itself, so the screen puts
  in a new one each time it is shown), the welcome screen and the banner go away once the line is there, and a banner
  tells about lines after the include until dismissed; the welcome screen and a read-only page are checked for contrast
  in light and dark. Text inside insensitive widgets is left out of the contrast check: WCAG exempts inactive controls,
  and GTK draws their text faint on purpose. Animations are off, so screens are checked as they end up.
- Components (`components.rs`): the switch and the button of `crates/ui` on a window of their own. The switch has its
  role, looks on only once the answer is there, goes back after a failure, takes a change back on a second click, and
  with animations on asks for frames while it waits but for none once it rests, also after a burst of clicks and a
  hidden window. The button keeps its width while it waits. A wait that began before either was on screen shows once it
  is. A message can't be reached while it is folded away, unfolds, and gives the focus back when it is closed. The
  highlight of a row of options reaches the picked one, also after it was hidden. The others are what
  [UI Components](UI-Components.md#controls-that-wait) says about them: with the keys, a click or a drag, at the edge of
  the window and for screen readers. The stylesheet loads without an error in light, dark and high contrast.
- Sections: a title folds its section with a click or Enter and unfolds it again, `ui.toml` follows, a section folded in
  the file starts folded, with the preference off none does and nothing is written, and a deep link into a folded
  section unfolds it without storing that.
- Rows: every page shows a row per setting in registry order, each control takes the focus, a change reaches the
  settings, a value typed on a slider is stored as typed and makes the track longer if it is beyond it, a slider keeps
  its place when the reset buttons appear, a SwayFX setting on sway is locked and says why, a setting that applies after
  a reload has that badge and one that applies after a re-login its own, a change without the include line shows its
  error, and the config line shows only while `app.show_directives` is on, in rows of every page, and follows a switch
  at once.
- Groups: the colors of `client.focused` are the members of one folded group row, which shows a swatch per color and the
  line once (not in the members), follows a change, and unfolds and folds with `Enter` and `Space`.
- Safety net: switching pointers off shows the banner with _Revert_ focused and the tried value in the row, _Keep_
  stores it, _Revert_, the countdown, closing the window and quitting (`app.quit`, the action of `Ctrl+Q`) put the old
  value back, the only pointer can't be switched off, the note of a page reset goes when a risky change begins to wait,
  _Reset Page_ is greyed out until it is decided and says why, and the page with the banner is checked for contrast in
  light and dark.
- Saving, with the automatic save on as in the app (`autosaving_fixture`): a change is saved by itself, and closing
  right after a change saves it first.
- Indicators: a stored value has a reset button and a machine toggle (which moves it to the host overlay; the reset
  removes it), a line before the include shows _Overridden_ and one after it _Your config wins_, both with the ⋮ menu
  showing file:line and the line, _Let My Config Win_ hands the setting back to the config, a risky reset shows the
  safety-net banner and is removed on Keep, a device's own value resets to the value of all mice, _Reset Page_ removes
  all but risky values, names those in its note, and _Undo_ puts the others back, an unsupported setting shows its
  requirement as a badge, and the page with the indicators is checked for contrast in light and dark.
- Keyboard page: the row of a layout takes the focus, a layout moved with its variant is one change with one banner and
  Keep stores both, a layout added is stored at once, none is there twice and no fifth one can be added, another change
  keeps the one that waits, a leftover variant is dropped, the last layout can't be removed, the search has the best
  layout first and doesn't add one that is there, the picture shows an added layout and the one that is picked, the swap
  switch and an option of the browser try the options through the safety net, the model is a drop-down, and _Active
  layout_ lists sway's layouts and switches them.
- Keyboard Shortcuts (`shortcuts.rs`): every binding of the config and of Sway Things is listed and found by keys (also
  typed as _super+shift+q_) and command; the ⋮ menu offers the cheat sheet, which has every binding in effect and is
  exported as a PDF with no file left beside it; a click on a row opens its dialog, a click on the field listens,
  holding Super lists the keys taken with it, Super+P is free and saved in place of the user's binding, Esc stops
  listening and then closes the dialog, _Remove_ stores an unbind and the row's ↶ button takes it back, _Add Shortcut…_
  listens at once; a line after the include line has a lock with its reason and opens read only, and a key of the volume
  keys links to their switch. The dialog adds a binding and changes one of the user's through the items of
  `shortcuts.bindings`, refuses a bare letter and a sway command sway doesn't know, warns of keys in use and refuses
  keys of a line after the include line or of the volume keys. The page (with a realistic config of over 30 bindings,
  clashes, a mode, the volume keys, a removed and a changed binding and a line after the include line) and the dialog
  (keys in use, a clash with its details, listening with Super held, free keys, read only) are checked for contrast in
  light and dark.
- Keeping the place (`place.rs`): with the realistic config scrolled down, removing a binding in its dialog, putting it
  back with its ↶ button and changing its keys leave the scroll position as it was and the focus on its row; removing a
  binding of Sway Things moves the focus to the row after it; switching off the volume keys and changing the main
  modifier leave the focused control where it was on screen. The Workspaces map keeps the focus on the number clicked,
  on its new card.
- SwayOSD (`swayosd.rs`): the switch of the volume keys' display is locked without stand-ins for SwayOSD in the model's
  search path, but can be switched off while it is stored; switched on, the volume keys run `swayosd-client` and their
  rows say _with an on-screen display_. Its note says how to start `swayosd-server` while nothing does, where the config
  starts it with an `exec` line, and goes away while a stand-in process named `swayosd-server` runs.
- Apps & Autostart (`apps_autostart.rs`): Sway Things' entries, the user's `exec` and `exec_always` lines and the XDG
  autostart entries are one list, a line each with where it comes from; a switch stores the entry with `#` in front, a
  line of the config has a lock instead, and the lists of entries have no rows of their own. A click on a line opens its
  details: a config line's file and line with _Open in Editor_, Sway Things' entry with _Start Now_ and _Remove_, which
  removes it. _Add App…_ lists the apps with a search, and its first item asks for a command, which is stored. The
  terminal shows the config's binding of its keys without a choice, its keys are keycaps on a row that opens Keyboard
  Shortcuts, and a terminal chosen takes the place of the config's binding and is bound. The page with entries from
  every source (with the entries that don't start unfolded) and its dialogs are checked for contrast in light and dark;
  with the XDG directories of a desktop (`XDG_DATA_HOME`, `XDG_CONFIG_HOME`, `XDG_CONFIG_DIRS`) they show its apps and
  entries.
- Environment (`environment.rs`): the four switches have rows and the variables have none, but a list, which shows a
  stored variable; switching SDL 2 on puts its variable before the user's in the file. _Add Variable…_ opens a dialog
  whose _Save_ stays insensitive for `HOME` (with the reason) and for a `PATH` without `/usr/bin`, and stores a `PATH`
  that keeps `$PATH`, which the list then shows. The portal configuration has no row but the _Portals_ row, whose line
  says what the check found and whose _Details_ dialog shows the four steps with the backend of each interface. The
  output chooser has its four choices, and _Display to share_ lists the connected displays after _None chosen_ and
  becomes sensitive once the chooser shares one display.
- Devices: the selectors list the devices of their type (one with stored values only as "not connected"), picking a
  mouse points the rows at it and a change is stored for it in the host overlay, a type without devices and without
  stored values shows its hint (checked for contrast in light and dark), a value stored for the type brings the rows
  back, a touchpad that is plugged in and a mouse that is unplugged (the stand-in sends `input` events) change the page
  live, and the test area names a click and scrolls.
- Displays (against a stand-in that reports outputs): the canvas shows the outputs that are on at their places and the
  one that is off, the picker lists them all with the one with the focus picked, a tile clicked picks its output for the
  rows and the mode row offers its modes, _All displays_ stays picked through a change, an output moved onto another is
  settled next to it with every position stored and sent and Ctrl+Z puts it back, a gap is reported and _Arrange Side by
  Side_ closes it, a monitor plugged in shows up, the last output that is on can't be switched off, without a session
  the canvas gives way to a hint, _Identify_ (the stand-in's output named like the headless sway's own) shows one window
  with the number on the overlay layer and takes it away after three seconds, and the page with the canvas is checked
  for contrast in light and dark.
- Wallpaper: the preview shows the session's display, the pictures of the folder and its subfolders (as chips) are
  offered, and one picked for one display is stored, sent and selected; a picture the user's config sets outside the
  folder (a PNG, and a WebP that can't be read, which gets its warning) is the selected _Default_ with where it comes
  from, and after another picture is picked, the _Default_ tile, _Use Default_ and a page reset each bring it back and
  send the user's line; a wallpaper tool the config starts gets its notice. The preview places the displays as the
  Displays canvas does, side by side with one that is off (not shown), and one above another, turned and at other
  scales: the same places and sizes relative to each other on both pages.
- Notifications (against a stand-in swaync on a private bus, `notifications.rs`): the Do Not Disturb switch becomes
  usable, switches swaync's Do Not Disturb and follows a change made elsewhere, _Send Test Notification_ reaches the
  daemon, and only swaync's sections show.
- Sound: the page against the stand-in sound server shows the outputs, the input and the apps, choosing an output makes
  it the default, the volume slider and mute reach the server, an app's volume too, the server's own changes move the
  slider, the slider goes to 150 % only with `app.sound_above_100`, a server that goes away gives way to the placeholder
  and comes back, and without one the page says how to start it.
- Region & Time (against the stand-in for timedated, `region.rs`): the time zone shows as city and region, the clock
  can't be set while automatic time is on, turning it off reaches timedated and frees the clock, polkit's refusal shows
  the `timedatectl` command and puts the switch back, a change made elsewhere shows, and without timedated the
  placeholder takes the section's place. Language & Formats (against the stand-in for localed): the stored language in
  its row, the preview of the C locale, polkit's refusal of the system's locale with the `localectl` command, and
  without localed _System Default…_ insensitive with the reason.
- Power & Battery (against the stand-ins for power-profiles-daemon and UPower, `power.rs`): the profiles offered with
  _Balanced_ active, a move reaching the daemon, a change made elsewhere, _Save power on battery_ only once the daemon
  has it, a reduced performance explained, polkit's refusal putting the picked profile back; the battery's charge, time
  left, health, cycles and limit in its rows, the limit switched on through UPower, a change of the charge shown in
  place; logind's actions for the lid and the power button in words, plugged in _(as on battery)_ while unset, and held
  down; and without the daemons, the line about power-profiles-daemon, no Battery section and no Lid and Power Button
  section.
- Brightness (a keyboard light in a fake sysfs and the stand-in for logind's session, `brightness.rs`): a light that
  reads 3 of 2 shows _Off_, _Auto_, _1_, _2_ with _Auto_ active, not clickable and with its hint; choosing _1_ reaches
  logind, and once the light reads 1, _Auto_ hides again.
- About: About & Maintenance shows the system details (Sway Things, the compositor with SwayFX's sway base, GTK, the
  distribution, NetworkManager, UPower and CUPS as not running, whether cups-pk-helper is installed, the kernel and the
  helper programs), _Copy System Details_ copies them as the block `doctor` starts with and says _Copied_ for a moment,
  and the links go to the website, the repository and its issues.
- Helper Programs (with a search path of its own, `helper_programs.rs`): with nothing installed every program and job
  says so, with some installed the others of a job are folded away, a link opens its page, and the checkup's _Go to
  Setting_ leads to a setting whose program is missing. A setting without its program is locked, links to it and is
  unlocked once it is there; a program every row of a section needs is said above them, one that some need by the first.
- Generated config: a footer's _Show_ opens the window at its file without writing it, a second one switches the same
  window, it follows a change, About & Maintenance opens it, it closes with the main window; a file changed outside has
  its banner, its content on disk on request and is replaced by Overwrite; a foreign file and, without the include line,
  an edited one can't be overwritten; the window with a banner is checked for contrast in light and dark.
- Reload: a change of a setting for the config only shows the reload banner with the count, a change for the next login
  doesn't add to it, and the reload saves the generated file, sends `reload` and hides the banner; the page with the
  banner is checked for contrast in light and dark.
- Theme: the look carries the stored focus color, follows a change of it and takes its own blue once `app.accent_source`
  asks for it. It follows what GTK knows of dark and of more contrast, and a new window has it too. A `gtk.css` that
  paints everything red and blue changes not one pixel. Apps Look & Feel, with GSettings in memory: a theme set with
  another tool shows in its row as GSettings', _Dark_ goes to `color-scheme` as `prefer-dark` and a reset resets the
  key, and a font row shows the stored font in a button. _Automatic_ shows its schedule and two GTK themes in place of
  the one, says until when it stays and that two equal times are a problem, and _Light_ hides all of it.
- Bar: with Waybar the page says the bar in words and shows three lanes in Waybar's default layout; Alt+↓ moves a row
  within its lane and keeps the focus on it, Alt+→ to the next lane, Ctrl+Z takes the move back, the ⋯ menu and a drop
  move rows too, Delete removes one and the note's _Undo_ brings it back; the picker's search finds an item and Enter
  adds it; the clock's dialog stores a picked format with an update every second; a command of the user's is tested
  without a shell (`$USER` stays as typed) and stored as a quoted `exec`; a look's card sets the style, not the items,
  is marked in use and its _Undo_ takes it back; _Change…_ says what swaybar can't show and switches, and the lanes
  stay, greyed. A group folds with its keys and a lane with its heading, `ui.toml` follows, a drag that rests on a fold
  opens it until it leaves, a drop leaves a folded group folded, a move from a menu opens only the group it goes to, a
  group from another lane lands beside a group, _Find an Item_ opens what it finds without storing it, also when an item
  is removed meanwhile, and a renamed group keeps its fold. With a drawer, a long name, a group in a group, an empty
  group and an item that can't work, the page fits 544 px, folded and unfolded. Each part is shot in light and dark.
- Editor: _Open Config in Editor_ in the ⋮ menu runs the editor command with the file and the line filled in (a quoted
  argument with a space stays one), the welcome screen's runs it with the config, a command with a quote that isn't
  closed isn't stored and its row says why, and an editor that ends with an error shows it, under the row and on the
  welcome screen, until an open works.
- Bluetooth: the page against the BlueZ stand-in shows the paired and the other devices with their state and battery,
  the adapter choice for two adapters, looks for devices while shown, cancels a slow connection and a slow pairing
  (_Cancel_ on the row, `Disconnect` or `CancelPairing` sent, no error, the row back as it was), connects, pairs through
  the agent's dialog and connects, shows no _Search_ button, with searches only on request no discovery runs until
  _Search_, which reads _Stop_ and ends it, and switching back to automatic hides the button and looks for devices
  again, and it stops looking once the radio is off, which, turned off while the headset connects slowly, cancels the
  connection first and keeps the knob off until BlueZ answers; with UPower's stand-in a charging, a fully charged, a
  discharging and a BlueZ-only device say so with their icons and the note on estimated levels, the page follows the end
  of charging, and it reaches AA contrast in light and dark; test windows reach no Bluetooth but the stand-in.
- Network: the page against the NetworkManager stand-in shows the known networks (also one out of range) and the other
  networks with their state and security, the wired device and the VPN, asks for scans with the spinner and registers
  the agent while shown, shows no _Search_ button, with scans only on request none runs until _Search_ and one does
  after it, which ends with the new list, and switching back to automatic hides the button and scans again, connects to
  a saved network, asks for the password of a new one (refusing a short one) and sends it, answers the agent's "Wrong
  password" question and the fields of a fake VPN plugin's dialog, walks through a fake openconnect's sign-in (username,
  password, the server's TOTP question) in one dialog, offers to remember the user name (off until chosen) but not the
  TOTP and keeps the sign-in for when the VPN is up, shows _Forget Sign-In_ for a VPN with a remembered sign-in, offers
  the installed VPN plugin only, adds an OpenVPN connection once its authentication's fields are filled in, imports an
  OpenVPN file through a fake nmcli and names a missing plugin and an unknown file, switches the cable and the VPN on,
  shows an unplugged cable without a switch, shows the captive portal note with its button, and stops scanning once
  Wi-Fi is off; test windows reach no NetworkManager but the stand-in.
- Printers: without rights and without cups-pk-helper, the error names cups-pk-helper and the group; _Add Printer…_
  checks the address and adds the fake printer by it, and closes by its button, Escape and the window's close request
  and opens again with its content; without CUPS the page shows its placeholder.
- Printers & Scanners: the lines of the printers (state with the jobs, the default's badge, the ink as a tooltip,
  _Resume_ where it belongs); the details with the job, the supplies and the right buttons; _Cancel_, _Resume_, _Pause_,
  _Print Test Page_ and _Set as Default_ in the details reach CUPS, and a description changed there is saved when they
  close; the default options show what the driver has, one is saved, one CUPS refuses goes back with the reason below
  its row, and all are locked while the printer prints; the details close by _Close_, Escape and the close request. The
  scanners against scanimage with SANE's test backend and Avahi's stand-in: the two test devices and a driverless
  scanner SANE doesn't list, with the sane-airscan hint; none found; scanimage missing, with Debian's package. The scan
  dialog against the test backend: the options it offers, a preview, a scan into PNG, a feeder into a PDF of ten pages
  plus one from the glass, a cancel mid-scan, a scanner that is gone, and the files written (only the one picked).
  Screenshots of the page, the details, _Add Printer…_ and the scan dialog, light and dark.

The window works on settings files in a temporary directory and a sway config in memory, without a session or in the
session of the stand-in for sway (the safety net, the devices, the reload). It never saves by itself, and the files of a
reload are validated with `true`, so nothing runs sway. `scripts/gui-screenshots.sh` runs the same tests on a private
Broadway display and keeps a PNG of the window with each page, light and dark, in the frame sway would draw; the names
of groups after the directory run only those. It builds them first, then runs them with an empty environment and an
empty home of their own, as the integration containers have: no session bus, sway or display, none of the user's files
(enabled systemd user units, `environment.d`, GTK settings, fonts), and a search path of the system's programs only. The
language passes through, so the website's screenshots can set it.

On a desktop some tests still fail where CI passes them, and these failures say nothing about the app:

- The printer tests need `cupsd` to run as the user, which Arch, Void and openSUSE install for root only (the containers
  open it up), and the scanner tests need `scanimage` (SANE).
- The contrast check measures the text of the system's default font, and the containers have DejaVu Sans.
- Broadway behaves unlike Wayland in places: a large page takes longer than the stall limit to draw in a debug build,
  and removing a binding scrolls the Keyboard Shortcuts page there.

`scripts/update-website-screenshots.sh` therefore only warns when tests fail, and stops if a screenshot it copies is
missing. Keys the tests press get their hardware code from the display's keymap, since the codes differ between the
backends.

`crates/gui/tests/gui_pseudo.rs` opens every page, the welcome screen and the live pages against their stand-ins in a
pseudo-translation and fails on an English word that isn't data, so a string that misses the catalog shows; it needs a
display too and runs with the GUI tests ([Internationalization](UI-Architecture.md#internationalization)).
