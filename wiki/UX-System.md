# UX Concept: System

> Part of the [UX Concept](UX-Concept.md), which has what every page shares (window layout, rows, navigation, the apply
> model, indicators). How the pages of the sidebar's System group behave beyond the rows of their settings.

## Brightness & Night Light

The page has a live part and a part of settings: the brightness is set at once and nothing of it is stored, like the
Sound page; the night light is settings whose tool Sway Things starts (see
[Backends → Brightness and night light](Backends-Session-Tools.md#brightness-and-night-light)).

```text
BRIGHTNESS
Built-in display              ☀ ───────●──── 75 %
DELL U2720Q                   ☀ ────●─────── 40 %
DP-1
Keyboard backlight                [ Off | 1 | 2 ]
┌ ⓘ External monitors are set over their cable (DDC/CI), which needs   ┐
│   access to /dev/i2c-*. …   sudo usermod -aG i2c $USER       [Copy] │
└──────────────────────────────────────────────────────────────────────┘

NIGHT LIGHT
Night light                                              [  ●]
Runs with wlsunset.
Tool                                              [ wlsunset ▾ ]
Schedule                                 [ Sunset to sunrise ▾ ]
Location                                [ From the time zone ▾ ]
Time zone Europe/Berlin: 52.50° N, 13.37° E.
Night temperature    ───●──────────────  [ 4000 ]
Day temperature      ─────────────────●  [ 6500 ]
```

- **Brightness:** a slider for the screen's backlight (_Built-in display_; the one the firmware drives first, as systemd
  and GNOME prefer it) from 1 % to 100 %, never to black; a slider per external monitor that answers over DDC/CI, with
  its connector below its name, found in the background each time the page shows (_Looking for external monitors…_
  meanwhile) and set once the slider stood still for half a second; and the keyboard light as a button per step (_Off_,
  _1_, _2_), or a slider where it has more than three. While the keyboard light is in its automatic mode (Fn+Space on
  ThinkPads), _Auto_ shows after _Off_, in the order the key cycles: active, not clickable, with a tooltip that it is
  chosen on the keyboard and left by choosing a step (on a slider, _Auto_ in place of the percent). It shows only then,
  since whether a keyboard has the mode can't be told otherwise. The sliders follow the brightness keys and bars every
  second while the page is on screen; one just moved keeps its place. A change logind refuses shows its reason under the
  row.
- **Notes about external monitors** show only while an external display is connected: ddcutil missing (with the install
  command for the distribution's package manager and _Copy_), no access to `/dev/i2c-*` (the command that adds the user
  to the `i2c` group), the `i2c-dev` module missing (the command that loads it). Without a backlight and without
  monitors: "Nothing here can be dimmed".
- **Night light:** the switch, then _Tool_ only while both wlsunset and gammastep are installed (wlsunset is the
  default; the other one runs if the chosen one is missing), _Schedule_ (_Sunset to sunrise_, _Fixed times_, _Always
  on_), and only the rows of the schedule chosen: _Location_ (_From the time zone_, with the zone and its place below,
  or _Entered by hand_ with latitude and longitude as number fields), _From_ and _To_ (`HH:MM`), the night temperature,
  and the day temperature except while it is always on. The rows are locked while the switch is off.
- **Below the switch:** whether the tool runs (_Runs with wlsunset._), _Starts once you stop changing the settings._
  while a change waits 0.8 s, or why it can't run (no location for the time zone, fixed times that don't span midnight,
  gammastep's config written by someone else, the tool's own error).
- **Managed externally:** while a line of the user's config starts a night light (wlsunset, gammastep, its indicator,
  redshift, wl-gammarelay, sunsetr), a notice names it with file:line and the line, says that only one night light can
  change the colors, and how to hand over (remove the line, then switch it on here), with _Open config in editor_. A
  night light that runs and wasn't started from the config or by Sway Things gets the same notice with its process. The
  rows are locked meanwhile; the switch stays usable while it is on, so it can be switched off.
- **No tool installed:** the section is locked and a notice gives the command that installs wlsunset (zypper, dnf, apt
  or pacman, from os-release), with _Copy_; the page looks again every three seconds while it is on screen.
- From a key or a bar module: `sway-things night-light toggle`; no key is bound by default.

## Power & Lock

The page has the idle handling first, settings Sway Things stores (with indicators and the page's reset, see
[Backends → Idle and lock](Backends-Session-Tools.md#idle-and-lock)), then what logind does with the lid and the power
button, read only, and the live state of power-profiles-daemon and UPower, which Sway Things doesn't store either (see
[Backends → Power](Backends-Services.md#power)).

```text
LOCK AND TURN OFF
Lock and Turn Off Automatically                             [  ●]
After a while without input, with swayidle. …
Runs with swayidle.
Lock the screen                                             [●  ]
Lock after                                              [ 5 ] min
Turn the screens off                                        [●  ]
Turn off after                                         [ 10 ] min
Suspend on battery                                          [  ●]
Suspend on battery after                               [ 15 ] min
Suspend when plugged in                                     [  ●]
Suspend when plugged in after                          [ 60 ] min
Lock before sleep                                           [●  ]

LID AND POWER BUTTON
When the Lid Closes
    On battery                                                Suspend
    Plugged in                                Suspend (as on battery)
    With another display on                                Do nothing
When the Power Button Is Pressed                            Power off
    Held down                                              Do nothing
These are the system's settings, kept by logind. …
                                                            [Change…]

LOCK SCREEN
          ┌──────────────────────┐
          │   wallpaper   ◯      │    (the preview, 16:10)
          └──────────────────────┘
Look                                      [Follow the app's theme ▾]
Following the app's theme, the lock screen shows each display's wallpaper …
  (Custom: Background color, Picture, Fit, Show the indicator, Indicator size, Ring, Inside, Line, Text,
   Key press, Wrong password, Checking)
Try the lock screen                                     [Lock Now to Try]
Unlock it with your password

POWER MODE
Power mode
Standard performance and power use
  ●────────────────────────●────────────────────────●
Power Saver               Balanced            Performance
Save power on battery                                       [  ●]
Lowers the power use by itself while the computer runs on battery
Performance is reduced because the computer is on your lap.

BATTERY
Charge                                           ████████░░░
80 % · Plugged in, not charging
Health
102 % of its original capacity · 44 charge cycles · Lithium polymer
Limit charging to protect the battery          [Change…]  [  ●]
Stops charging at 80 % and charges again below 75 %
Set by /etc/tmpfiles.d/battery-charge-threshold.conf. Change it there or with Change…: …
```

- **Lock and Turn Off:** off by default, so nothing runs until the switch is on. Each step has a switch and its minutes
  (a timeout counts from the last input, so the order is free); suspending is per power source, both off by default;
  lock before sleep is on. While the switch is on, logind's lock (`loginctl lock-session`) locks too. The rows are
  locked while the switch is off; the minutes of a step are locked while its switch is off.
- **Below the switch:** _Runs with swayidle._, _Starts once you stop changing the settings._ while a change waits 0.8 s,
  or why it can't run (nothing set to happen, swayidle's own error). A change applies without a reload or a new login.
- **Requires swayidle / swaylock:** without swayidle the section is locked and a notice gives the command that installs
  swayidle and swaylock; without swaylock, a note below _Lock the screen_ gives the command that installs it, and the
  rows that lock are locked, while turning the screens off and suspending still work. The page looks again every three
  seconds while it is on screen.
- **Managed externally:** while a line of the user's config starts swayidle, a notice names it with file:line, says that
  a second swayidle would lock and turn off twice, shows what it does read-only (_After 5 min without input: swaylock
  -f_, _Before sleep: …_, from the line and the swayidle config it reads) and the steps of the handover, as on the Bar
  page: _1. Open ~/.config/sway/config at the line_ with _Open in Editor_, _2. Remove that line, or put # in front of
  it_, _3. Save the file, then log out and back in_ (a reload leaves the swayidle that runs). A swayidle that runs
  without our marker gets the notice with its process and what its arguments do. Sway Things never starts a second one.
  The rows are locked meanwhile; the switch stays usable while it is on, so it can be switched off.
- **Lid and Power Button** (after Lock and Turn Off; hidden without logind): what logind does _When the Lid Closes_, _On
  battery_, _Plugged in_ (_Suspend (as on battery)_ while nothing is set for it) and _With another display on_, and
  _When the Power Button Is Pressed_ and when it is _Held down_, in words, read only. A note says these are the system's
  settings. _Change…_ (only where systemd-logind runs; under elogind the note names `/etc/elogind/logind.conf.d/`
  instead) opens a dialog with a drop-down per event but holding the button down, offering do nothing, lock the screen,
  suspend, hibernate, hybrid sleep, suspend then hibernate, sleep and power off (only the sleep states the computer has;
  what logind does now stays a choice). Sway Things can't write the system's settings, so it shows the command that
  does, to copy: it writes `/etc/systemd/logind.conf.d/90-sway-things.conf` and has logind read it at once, keeping the
  session. Picking _Lock the screen_ while _Lock and Turn Off_ is off says that nothing would lock then. _Remove
  Drop-in_ (once that file exists) gives the command that removes it. The section reads logind again when the dialog
  closes and when the page comes back.
- **Lock Screen preview:** drawn in GTK above the rows, from the same look the hook writes for swaylock: the focused
  display's background (its color, its picture with the fit, blurred with swaylock-effects' blur) and the indicator as
  it shows while typing (inside, ring with a key press, lines, and the clock with swaylock-effects), at its size on a
  1920 px wide screen. It follows every change of this page, the Wallpaper page and the Windows page.
- **Lock Now to Try** (last row; locked without swaylock): locks the screen with the look shown, so the look can be
  tried; why it didn't lock shows below it.
- **Lock Screen:** swaylock's look. _Follow the app's theme_ (the default) shows each display's wallpaper with the
  Wallpaper page's fit (where the displays share one, else _Fill_) and the indicator in the window colors and the
  accent, so it follows the Wallpaper and Windows pages by itself. _Custom_ shows its rows: a background color, a
  picture for every display with its fit, the indicator on or off and its size (locked while it is off), and the colors
  of the ring, the inside, the line, the text, a key press, a wrong password and the check; they start as swaylock's
  own. With swaylock-effects (told apart from swaylock by its help), _Blur the background_ and _Show the clock_ show for
  either look; the clock is locked while the custom indicator is off. Without swaylock, a note gives the command that
  installs it, and the rows are locked.
- **Power mode:** a slider with a stop per profile the computer offers, from the least power on the left; it snaps to
  the stops while dragged and switches when it lands on another one. The stops' names sit under it (the first at the
  left edge, the last at the right), and the line above says what the profile at the slider does. A change made
  elsewhere (a key, a bar, `powerprofilesctl`) shows within a moment. _Save power on battery_ shows only with
  power-profiles-daemon 0.30 or later. Below the slider: why performance is reduced, and each app that holds a profile
  (_com.example.Game keeps Performance on: Playing_). Without the daemon, a line says that switching needs
  power-profiles-daemon or tuned-ppd; the slider comes once it starts.
- **Battery:** a section per battery of the computer (named by maker and model when there are several): the charge with
  the state and the time left or until full, the health (capacity against the design, the charge cycles, the technology;
  each only where the battery reports it), and the charge limit where the firmware has one, with its limits. On a
  computer without a battery, or without UPower, the section doesn't show.
- **The charge limit's switch** shows the limit the kernel has in effect. A limit set by a file of the system
  (tmpfiles.d, TLP) or by hand is locked here, with a note naming the file, because switching it through UPower would
  undo it until the next start.
- **Change…** (where the kernel has thresholds) opens a dialog with _Stop charging at_ and _Start charging again below_.
  Sway Things can't write the system's limits, so it shows the command that does, to copy: it writes
  `/etc/tmpfiles.d/sway-things-battery.conf` and applies it, now and at every start. Another file that sets the limit
  too is named with a warning; _Remove Limit_ (once that file exists) gives the command that removes it. The page reads
  the limit again when the dialog closes.
- **A refused change** (polkit, in a session that isn't the active one) shows its reason under the section, and the
  controls go back to what the daemon has.
- From a key or a bar module: `sway-things power-profile set power-saver`; no key is bound by default.

## Region & Time

The Region & Time page shows systemd-timedated's live state in its _Date & Time_ section; only the automatic time zone
is stored by Sway Things there, the rest has no reset and no indicators. Search finds the page by time zone, clock,
date, time and NTP.

- **Time zone:** the zone as city and region, its abbreviation and offset ("Berlin, Europe · CET (UTC+01:00)") and
  _Change…_, which opens a dialog with a search field (every word of the search in the name, city or region) and the
  zones timedated knows: city above region, the current offset and the local time on the right. The current zone is
  selected; activating a zone (or Enter in the search field, for the first that matches) sets it and closes the dialog;
  _Cancel_ and Escape close it.
- **Automatic time zone** (off by default): a switch below the time zone, stored by Sway Things
  (`region.automatic_timezone`, with reset and indicators like any stored setting), whose explanation says that geoclue
  finds the city through an online service that sees the IP address and may see the Wi-Fi networks nearby. While it is
  on, the zone where the computer is gets set at each login and when the page opens or the switch is turned on; polkit
  asks for the password only when the zone differs. When geoclue refuses Sway Things or waits for an agent to allow it
  (sway has none), the section shows the command that creates the drop-in allowing it, with _Copy_. Turning the switch
  off stops a lookup silently and hides that help; leaving the page stops it until the page is shown again.
- **Set time automatically:** a switch for NTP, its subtitle _Synchronized with a time server_, _Not synchronized yet_
  or _Off_. Without a time service (systemd-timesyncd, chrony) it is insensitive and says so. Until timedated has
  answered a change, the switch keeps its new position and the section's controls are insensitive.
- **Date & time:** the date and time in the system's zone, in the user's formats, updated every second while the page is
  on screen, and _Set…_ while automatic time is off (the tooltip says to turn it off first otherwise): a dialog with a
  calendar, the hour and the minute, starting at now, with _Set_ and _Cancel_.
- **Password:** every change goes through polkit, whose agent asks for an administrator's password. When polkit refuses,
  the section says why (no agent may be running: start one with sway) and shows the `timedatectl` command that does the
  same in a terminal, with _Copy_.
- **Not available:** without timedated (a system without systemd), a placeholder takes the section's place and says what
  is missing; the section looks again every 5 s. A change made elsewhere (`timedatectl`) shows at once.

The _Language & Formats_ section below it holds two stored settings, for the user only, which apply after the next login
(rows with reset and indicators like any stored setting). Search finds them by language, locale, `LANG`, `LC_*`, date
format, currency, paper size and units.

- **Notice:** at the top, the Environment page's notice when the session doesn't read environment.d, with the line to
  copy.
- **Language:** a drop-down with a search of the installed UTF-8 locales by their names in the user's language and how
  they are written ("German (Germany) · de_DE.UTF-8"); the first entry, _System default (…)_, names the system's
  language.
- **Formats:** the same list, its first entry _Same as language (…)_; set apart, it sets every category of formats but
  the messages.
- **Set again elsewhere:** below the language or the formats, a note names the later environment.d file and line that
  sets one of their variables again, as below the switches of the Environment page; hidden while none does.
- **Preview:** the formats in effect after the next login (the formats, else the language, else the system's): a date
  and a time of now, a number, an amount of money, the paper size and the units.
- **Missing a language:** an info notice below the list says that only installed languages are listed, with the command
  that adds more on the distribution on a line of its own and _Copy_ (zypper, dnf, apt's `dpkg-reconfigure locales`,
  Arch's and Void's lists of locales); elsewhere it points to the distribution's documentation.
- **System Default…:** a flat button in the section's heading opens a dialog with the system's language and formats
  (every user, the login screen, the console) and _Set_, which goes through localed and polkit. A refusal shows below
  the section with the `localectl set-locale` command and _Copy_. Without localed the button is insensitive and its
  tooltip says why.

## Environment

The Environment page sets environment variables for the whole session. They go into Sway Things' own environment.d file
(see [Backends → Environment](Backends-Desktop-Integration.md#environment)); its rows say "Applies after re-login".

- **Notice** at the top, only after a login where the session didn't get a variable of ours although the file is older
  than sway: the session doesn't read environment.d. It gives the line to run before sway starts, with _Copy Line_, and
  says that uwsm, openSUSEway and Fedora's start-sway do it already.
- **Wayland for older apps:** a switch each for Qt 5 apps, SDL 2 games, Java apps and Electron 28 to 37 apps, off by
  default. Each subtitle names the variable, its value (which falls back to X11 where an app has no Wayland support) and
  which programs still need it. A note below a switch says when a later environment.d file sets its variable again.
- **Environment variables:** _Add Variable…_ and a list of the user's own variables, a line each with the name, the
  value as written and what it expands to, a warning sign where another file overrides it or where every program depends
  on the variable (`PATH`, `LD_PRELOAD`), and a ⋮ menu with _Edit…_ and _Remove_. The dialog of _Add_ and _Edit_ checks
  the name and the value as they are typed: _Save_ stays insensitive with the reason (the session's own variable, the
  switch or page that owns it, a quote left open, a `PATH` that loses the system's programs), and shows the expanded
  value. Below, under "Set elsewhere", the variables of the other environment.d files, read only: the value, file:line,
  "Overrides yours" or "Overridden by …", and _Open in Editor_ for the user's own files, a lock for the system's.
- **Screen sharing & portals:** a _Portals_ row whose line says what the check of the XDG desktop portals found ("Ready
  for screen sharing, screenshots and file pickers", or what is wrong), checked again after each change, and _Details_.
  The dialog shows four steps, each with a sign: _Installed_ (xdg-desktop-portal, -wlr, -gtk; a missing one with the
  install command of the distribution to copy), _Configured_ (the backend of `ScreenCast`, `Screenshot`, `FileChooser`
  and `Settings`, and the file that decides; _Create Configuration_ where the user has no configuration of their own in
  `~/.config/xdg-desktop-portal`, _Remove Configuration_ for ours, else _Open in Editor_ for the user's file and the
  lines to copy), _Session variables_ (`WAYLAND_DISPLAY` and `XDG_CURRENT_DESKTOP` in the systemd user manager; _Switch
  On_ for the switch below) and _Running_, then _Check Again_. Below the row, the switch _Pass session variables to
  systemd and D-Bus_, which applies at once and at each login. Nothing is installed.
- **Output chooser:** a drop-down of how an app that shares the screen asks which display: _xdg-desktop-portal-wlr's
  own_ (it picks a tool), _Ask by clicking a display (slurp)_, _Pick from a menu_, _Always share one display_. An option
  whose tool isn't installed is insensitive with the reason below its label, and the note below the row gives the
  install command to copy. _Display to share_, greyed out until the chooser shares one display, picks from the connected
  displays. While a file of the user's in `~/.config/xdg-desktop-portal-wlr` decides, the row is read only and the note
  names it with _Open in Editor_; it also says when ours replaces a file of the system, or when `XDG_CURRENT_DESKTOP`
  doesn't name sway.
