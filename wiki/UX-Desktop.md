# UX Concept: Desktop

> Part of the [UX Concept](UX-Concept.md), which has what every page shares (window layout, rows, navigation, the apply
> model, indicators). How the pages of the sidebar's Desktop group behave beyond the rows of their settings.

## Workspaces

The numbered workspaces you reach with `$mod+1` … `$mod+0`, and where they are.

- **Place workspaces:** a choice for the whole page.
  - _Off (sway decides)_, the default: sway's own behavior, a new workspace on the display with the focus. Nothing is
    placed, and the map is hidden.
  - _Round robin, left to right_: 1 on the first display, 2 on the second, … (1 3 5 · 2 4 6 with two).
  - _A block per display_: 1–5 on the first of two displays, 6–10 on the second.
  - _All on one display (the laptop's, or the leftmost)_.
  - _Fixed, as you arrange them_: remembered for each combination of displays; one seen for the first time starts round
    robin.

  A rule is worked out again for whatever displays are connected, so it fits at home, at the office and on the laptop
  alone without any setup per combination. A display that shows another one's picture takes no workspaces: while a rule
  places them, starting or ending a picture places them anew and reloads sway at once, without asking (sway keeps the
  displays it was told for each workspace until it reloads, and a number that still led onto the picture would hide it),
  so no number leads onto the picture and every number is back on its display when the picture ends. After placing,
  every display shows one of its own workspaces, so the number of another display's workspace never leads there.
- **Workspaces placed:** how many, from 1 (default 10, up to 20). sway's own keys reach 1 to 10; keys for more can be
  added on Keyboard Shortcuts.
- **The map:** below the rows, a card per display from left to right (two displays of one brand with their connector)
  with the numbers it holds. A click on a number sends it to the next display, dragging puts it on another card; either
  makes the placement _Fixed_, starting from what the rule gave. With one display there is nothing to arrange, and the
  map says so.
- **Applied:** open workspaces move at once. sway only adds to the displays it knows for a workspace, so the ones that
  aren't open follow with the next reload: the change waits for it like other settings, with the reload banner.
- **When displays come and go:** every workspace gets the other displays after its own, from left to right
  (`workspace 3 output DP-1 eDP-1`). Unplugging a display moves its workspaces to the next one; plugging it back in
  moves them back. With kanshi, each combination places the workspaces again as the rule says; every start and reload of
  sway does too. Without kanshi, a combination seen for the first time is placed at the next start or reload.
- **New workspaces:** _Layout of new workspaces_, _Split of new workspaces_ and _Back and forth_, which were on Window
  Behavior.
- **Names:** a row per number, 1 to 10 or as many as are placed, with a name field and an emoji button (GTK's emoji
  chooser) that puts the emoji in front of the name or in place of the one there; any text works, a Nerd Font glyph too.
  The bar then shows _🌐 web_ in place of _1_, still in the order of the numbers, and the map shows the name under the
  number. A named workspace keeps its name through `$mod+N` and `$mod+Shift+N`, which Sway Things then binds itself; a
  key of the user's own that reaches it by number only (`$mod+F1` to `workspace 1`) is named in a warning above the
  rows, since it would open the workspace without its name. A name the user's config gives through its keys shows as
  _Named “web” in your config_ until it is changed here. Applied at once: open workspaces are renamed. With the user's
  own waybar, whose files Sway Things never changes, a format that shows the numbers only (`{index}`) gets a note with
  its file and line and what to put there (`{name}`, or `{index} {name}`).

## Keyboard Shortcuts

GNOME Settings' _Keyboard Shortcuts_ is the model: a quiet list to find a key and what it does, with everything else one
click away in the binding's dialog.

```text
 SHORTCUTS                                                             ⌄
 ┌ 🔍 Search by action or keys ────────────┐ ┌ + Add Shortcut… ┐ ┌ ⋮ ┐

 Windows
 ┌──────────────────────────────────────────────────────────────────┐
 │ Close the window                          [Super] + [Shift] + [Q] │
 │ Split horizontally            Removed  ↶        [Super] + [B]     │
 │ Toggle fullscreen                       ⚠     [Super] + [F]       │
 └──────────────────────────────────────────────────────────────────┘
 Media
 ┌──────────────────────────────────────────────────────────────────┐
 │ Raise the volume                         🔒       [Volume Up]     │
 └──────────────────────────────────────────────────────────────────┘
```

- **One list of every binding, one line each:** the user's and those of Sway Things, in few groups by what they do
  (_Windows_, _Workspaces_, _Apps_, _Media_, _System and Other_) and then one per mode (_Mode “resize”_); empty groups
  are left out. A row says what the binding does in words on the left (_Close the window_, _Raise the volume_, _Lock the
  screen_, _Take a screenshot of an area_; a command without words shows as it is, in monospace, cut off with its whole
  text as the tooltip) and its keys as keycaps on the right, right-aligned so they form a column, the way people read
  them (`Super` + `Shift` + `E`, `Enter` for `Return`, `Volume Up`, `−` for `minus`, a keycode by the key the keyboard
  gives it). Nothing else is on the row unless there is something to say, and then only as a small sign before the keys,
  with the reason as its tooltip (and its accessible description):
  - a **warning sign** when the binding isn't in effect, or only on the lock screen: a later line on the same keys takes
    its place, an unbind of the user's removes it, a keycode binding of the same key wins (the keyboard's keymap tells),
    or a `--locked` binding runs only on the lock screen next to one without it;
  - a **lock** when it can't be changed here: a line read after Sway Things' file, a mode whose name can't be written
    back, keys that need quotes, a key of a media key group (_Part of the volume keys, switched on below._);
  - _Removed_ and the keys struck through for a binding of the user's that Sway Things removes;
  - a round **↶ button** (_Back to Your Config's Binding_) on a binding of the user's that Sway Things changed or
    removes, which puts it back at once, like GNOME's reset of a changed shortcut.
- **Search** sits above the list, as wide as it: it matches what a binding does (in the user's language and in English),
  its command, its mode and its keys, as written and as shown, so _super enter_, _super+shift+q_ and _Super + Shift + Q_
  all find theirs; every word must match. Without a match the list gives way to _No Shortcuts Found_ with a hint (_No
  Shortcuts Yet_ when nothing binds any key).
- **A cheat sheet to print or keep:** the ⋮ menu next to _Add Shortcut…_ (_Add a mode, print or export the shortcuts_)
  has _Add Mode…_ (see below) and, in a section of their own, _Print…_, which opens GTK's print dialog, and _Export as
  PDF…_, which asks where to save it (_Keyboard Shortcuts.pdf_ in _Documents_). The sheet has the bindings in effect, in
  the groups of the list and with their keys as it names them, whatever the search shows: keys on the left, what they do
  on the right, the groups flowing over two columns on portrait pages of the print setup's size, a heading never alone
  at the end of a column, and the columns of a one-page sheet about as long as each other. _Print…_ and _Export as PDF…_
  are off while no binding is in effect.
- **A click on a row opens its dialog** (Enter and Space too: the rows are activatable). _Add Shortcut…_ opens the same
  dialog empty. It shows, from top to bottom:
  - the **keys** as large keycaps in a field; a click (or, for a new shortcut, opening the dialog) makes it listen:
    outlined in the accent, _Press the new shortcut…_ with _Esc to cancel · Backspace to clear_. Sway passes every key
    to it meanwhile. While modifiers are held, a box below the field lists the **keys taken** with exactly those
    modifiers, as small keycaps with what each does as its tooltip (_Taken with Super:_ `1` `2` `D` `Space` …), so a
    free key is easy to pick; without a modifier held it says to hold one;
  - once keys are pressed, a line says whether they are **free** (a check, _These keys are free._), **in use** (a
    warning sign, _In use by “Close the window” (file:line). Saving puts this in its place._) or **taken** by a binding
    that can't be replaced here (an error sign; Save stays off). The binding's own keys say nothing;
  - the binding's **clashes** in words, each with a warning sign (_Takes the place of fullscreen at file:line_);
  - _Mode_, shown only while there is a mode besides the default one: _Default_ or the name of a mode. It selects the
    mode of the row, and changing it moves the binding to that mode. In a mode, a key alone is fine (what a mode is
    for), and without a modifier held the box of the keys taken lists the keys of that mode;
  - _Action_: what the binding does (open an app, run a command, focus or move a window, go to or move to a workspace,
    close, fullscreen, floating, or a sway command, which must start with a command sway knows), _Also on the lock
    screen_ and _The same key in every keyboard layout_. A key that types (a letter, Enter) needs Super, Ctrl or Alt;
    F1, Print and the media keys work alone. AltGr counts as `Mod5`. Why it can't be saved shows in the line below the
    keys, with an error sign;
  - _Details_, collapsed: the command (monospace, selectable), its options in words (_also on the lock screen_, _the
    same key in every layout_, _by keycode_, _on release_), _Defined in_ with the file and line and _Open in Editor_,
    and what Sway Things made of it (_Added here_, _Changed here; your config binds …_, _Removed here_). For a binding
    of the user's, a note says their config stays as it is;
  - the buttons: _Remove_ and _Back to Your Config's Binding_ at the start, _Cancel_ and _Save_ at the end. Enter saves,
    Esc closes (while the field listens, Esc only stops it). The change applies at once, without a reload.
- **A binding that can't be changed here** opens the same dialog to look at: its title is what it does, the keys show
  without listening, a lock says why (_Read after Sway Things' file, so it can only be changed in your config._), the
  details are expanded with _Open in Editor_ as the main button, and _Close_. A binding of another setting links to it:
  a key of a media key group has _Show Switch_, which closes the dialog and points to its switch; a key that a setting
  of another page owns gets _Open_ and the name of that page, which opens it at the setting.
- **Add Mode…** opens a small dialog: _Name_, _Enter with_ (a field that takes keys like the binding dialog's, with the
  same line about keys in use), _Leave with Escape and Enter_ (on), and _Start with_: _Nothing_ or _Resize keys: H, J,
  K, L and the arrows_. While there is no mode called `resize`, it opens as sway's sample config has it: `resize`,
  Super+R, the resize keys, so one click on _Add_ gives the usual mode. A name that is `default`, that a mode has
  already, or that has a quote, backslash or `$` is refused with the reason below the keys. _Add_ stores the binding
  that enters the mode and those of the mode at once, applied without a reload; more bindings go into the mode with _Add
  Shortcut…_ and _Mode_.
- **Remove Mode…** sits at the end of the heading of each mode's group, while something of it can be removed. It asks
  first (_Remove the mode “resize”?_) and says what goes: the mode's shortcuts and the keys of the default mode that
  enter it (_Super + R_), which would otherwise switch into a mode with no way out, and which keys stay because they
  can't be changed here. Bindings of Sway Things go; the user's are removed with unbinds, so their config stays as it is
  and each row can be put back. sway has no command that deletes a mode: one is gone with its bindings.
- **Never in the user's file:** a binding of the config is removed with `unbindsym` in Sway Things' file and, for a
  change, bound again there; _Back to Your Config's Binding_ undoes it.
- **Main modifier:** _Super_ or _Alt_ for what `$mod` means in the bindings Sway Things writes. The user's own lines
  keep the `$mod` they were read with, since sway replaces a variable when it reads a line; the row says so.
- **Media keys:** a switch each for the volume (`wpctl`), brightness (`brightnessctl`) and media player keys
  (`playerctl`), shown only while the program is installed (or the switch is on, so it can be switched off). Below a
  switch, what its keys replace of the user's config or what wins over them.
- **On-screen display:** below each of those switches, _Show an on-screen display (SwayOSD)_: its keys run
  `swayosd-client` instead, which changes the value and shows it. It is shown while `swayosd-client` is installed (or it
  is on), greyed out while its group is off. While it is on and `swayosd-server` doesn't run, a warning below it says
  that the keys do nothing and how to start the server with sway: _Add exec swayosd-server to your sway config…_, or,
  when the config or an enabled user service starts it, where. Sway Things doesn't start it (no daemon); the note is
  checked again when the window comes back to the front. The rows say what the keys do with it (_Raise the volume, with
  an on-screen display_). The keyboard backlight has no switch: `swayosd-client` has no action for it, and the server
  shows a change the hardware makes by itself.
- **A change keeps the place:** removing, changing or putting back a binding, a media key switch, the main modifier and
  the search build the list again without moving the page: the row that had the focus keeps it (the same binding, or the
  row after a removed one) and stays where it was on screen (a removal keeps the scroll position, so the rows after it
  move up). The Workspaces map does the same for the number clicked.
- **Later:** touchpad gestures (`bindgesture`).

## Apps & Autostart

Which apps open by keys and by file type, and everything that starts with the session, in one place: three sections with
a line per item. What is rare or technical is in a dialog or a tooltip, not on every row.

- **Default apps** come first: a row each for web browser, file manager, mail, image viewer, PDF viewer, video player,
  music player, text editor and _Terminal for apps_ (the terminal that opens the apps that run in one, through
  `xdg-terminal-exec`; without it installed, the choice has no effect and its subtitle says so). Each is a drop-down of
  the installed apps that open its type, with their icons; the drop-downs line up in a column. Without a choice it shows
  the app that opens the type now, and in its open list that item says where that comes from (_Default now, from
  ~/.config/mimeapps.list_). That app isn't listed a second time, so choosing it again means no choice (if it is the
  stored choice too, the first item reads _Firefox (system default)_). Below a row only what goes wrong: the app chosen
  isn't installed, doesn't open the type, or another list wins over the choice with another app. While
  `XDG_CURRENT_DESKTOP` doesn't name sway, a framed warning above the rows says that no app reads the choices and how to
  set it.
- **Terminal and launcher:** _Terminal_ and _App launcher_ offer the installed ones (foot, Alacritty, kitty, …; Fuzzel,
  Wofi, Rofi, …). Without a choice the drop-down shows what the user's config binds to the keys now, by the name of a
  known one (_foot_, _Wofi_), and its open list says where (_From your config, ~/.config/sway/config:5_); _Nothing_
  without such a binding. A choice takes the keys, and the drop-down's tooltip says whose binding it takes the place of.
  _Terminal keys_ and _Launcher keys_ (`$mod+Return` and `$mod+d`) are buttons that show the keys as people read them
  (_Super + Enter_) and take new ones as they are pressed, like those of Screenshots & Clipboard. Below a row only what
  keeps the keys from the choice, such as a line of the user's read after Sway Things' file, with _Open in Editor_. It
  applies at once, without a reload. On Keyboard Shortcuts the binding has a lock that says _Terminal, chosen on Apps &
  Autostart_; it can't be changed there, and its dialog has _Open Apps & Autostart_.
- **Autostart:** a line that says what the list is, with _Add App…_, then one list, a line per entry: its icon (a
  terminal sign for a command line), its name or command line, and where it comes from in a few words (_Added here_,
  _Command added here_, _System autostart_, _Your autostart folder_, _Your config, line 6_, _Your config, line 8, and at
  every reload_). At its end a switch where Sway Things can switch it off (its own entries, and the system's XDG
  autostart entries, switched off with Sway Things' own file), else a lock whose tooltip says why (_In your config:
  change it there_). A warning sign marks an entry that won't start: an app that isn't installed, or nothing runs the
  XDG autostart entries. Sway Things' entries come first, then the XDG autostart entries, then the `exec` and
  `exec_always` lines of the user's config. The XDG autostart entries that don't start in this session at all (only for
  GNOME, their program missing, switched off by their own file) are folded away below the list, in _Not started in this
  session (4)_, each with why.
- **Details:** a click on a line opens a dialog with the icon, the name, whether it starts, where it comes from, its
  command line, its app and its file and line (selectable), and a sentence each for what else to know: `exec_always`
  runs it again at every reload, a line starts the XDG autostart entries, Sway Things doesn't change the user's config
  or files, a system entry is switched off with a file of Sway Things, `X-GNOME-Autostart-enabled=false` is only read by
  GNOME. Sway Things' entries have _Remove_ and _Start Now_, the user's own lines and files _Open in Editor_.
- **Add App…** lists the apps menus show, searchable by name, the ones added already marked _Added already_. Its first
  item, _Run a Command…_, asks for a command line instead, which sway runs with the shell at login.
- **Start autostart entries with** (_Your session or config_, _systemd_, _dex_) below the list: sway doesn't start the
  XDG autostart entries itself. Below it a line for what runs them in this session: systemd's target, a line of the
  user's (with _Open in Editor_), or Sway Things, with _Start Them Now_. With nothing, a warning with the button that
  has Sway Things start them (systemd if its target is there, else dex); with two, a warning that each entry may start
  twice.
- **Takes effect** at the next login for autostart entries and the runner, at once for the terminal and launcher keys,
  and when an app is next opened for the default apps.

## Screenshots & Clipboard

- **Three parts, each with a switch:** _Screenshot keys_, _Clipboard history_ and _Recording key_. Nothing is bound or
  started while a switch is off, so the page changes nothing until asked.
- **Keys:** a button per key shows it as people read it (_Alt + Print_); a click takes new keys as they are pressed,
  like the field of the Keyboard Shortcuts dialog (sway passes every key to it meanwhile; Backspace removes the key,
  Escape keeps it). A key that types needs Super, Ctrl or Alt. Defaults like other desktops: _Print_ a region (drag, or
  click a window), _Alt + Print_ the focused window, _Shift + Print_ the focused display, _Ctrl + Print_ all displays,
  _Super + Shift + V_ the history, _Ctrl + Alt + Shift + R_ start and stop a recording. Below a key, what it takes the
  place of in the user's config; the Keyboard Shortcuts page lists the keys too, with a lock, can't change them there
  (their dialog has _Open Screenshots & Clipboard_), and refuses them to its own bindings. A key applies at once.
- **Where screenshots go:** _Copy and save_ (the default), _Copy to the clipboard_ or _Save to the folder_; the folder
  (empty for _Screenshots_ in the pictures folder, made when the first file goes there); the file name pattern with
  `%Y`, `%m`, `%d`, `%H`, `%M`, `%S` and the next name below it, updated every second. Two screenshots in one second get
  `(2)`; no file is ever overwritten.
- **Afterwards:** _Show a notification_ (the default) with the picture, _Open_ and _Edit_ (while swappy or satty is
  installed), _Open the editor_ right away, or _Nothing_. A selection canceled with Escape shows nothing; any other
  failure (a program missing, no window with the focus) shows a notification that says why. When only half of _Copy and
  save_ works, the notification says so (_Screenshot saved, but not copied_) with the reason. A key held down takes one
  screenshot.
- **Clipboard history:** what is copied, text and images, kept by cliphist; the key opens it in the launcher that is
  installed (fuzzel, wofi, rofi, tofi, bemenu) and copies the entry picked again. Below the switch: the note that the
  history keeps everything, passwords too, unless the password manager marks them, and whether this system leaves those
  out (wl-clipboard 2.3 and cliphist 0.5 or newer); a line of the user's config that starts a history already, with file
  and line, or a history of the user's own that runs (then Sway Things starts none); _Clear History…_, after asking.
  _Entries kept_ (750 by default).
- **Screen recording:** a region (selected like a screenshot's) or the focused display, into the screenshot folder with
  its own pattern (`.mp4` or `.mkv`), with sound if asked. When it starts, a notification says so and how to stop it,
  for the usual few seconds, so it doesn't stay in the video; while it records, the page shows _Recording now_ with
  _Stop_. The same key stops it, and a notification says where the file is; a second press while one starts or stops
  does nothing but say so.
- **Missing programs:** below each switch, which programs aren't installed and the packages that have them.

## Notifications

The Notifications page sets up the notification daemon that runs: mako, SwayNotificationCenter (swaync) or dunst. Its
settings go into files of Sway Things in the daemon's own format (see
[Backends → Notifications](Backends-Session-Tools.md#notifications)); the daemon reads them again after each change.

- **Do Not Disturb** comes first: the switch, which follows the daemon (also when it is switched with `makoctl`,
  `swaync-client` or a bar module), then _Notification daemon_ with the daemon that shows notifications and what started
  it (a line of the user's config with file:line, Sway Things, a systemd unit, or D-Bus activation) and _Send Test
  Notification_ ("This is how notifications look"). For mako the switch says when it can't hide anything yet: without
  our include line or a `[mode=do-not-disturb]` section of the user's own. A daemon Sway Things doesn't know gets no
  switch, with the reason.
- **Notes** below it, each with what to do and, for a line or a command, a copy button: no daemon runs and none is
  started (_Start mako with Sway_, mako preferred, else the installed one); two daemons are started (with their lines:
  only the first to start shows notifications); mako's config doesn't include ours (the line to add, after the user's
  own options and before the first `[section]`, where mako takes it); swaync runs with its own config (the command that
  starts it with ours); _Import My swaync Config_ while swaync is the daemon or chosen and the user has a config of
  their own that wasn't imported, so their look isn't dropped silently; that a swaync built with GTK 3 (before 0.12)
  takes only the colors. For a mako started with `-c`, or with a system-wide config, the note is about that config, and
  no config is created for it; behind a symbolic link it says where our file lands.
- **Switching daemons:** choosing another daemon ends one Sway Things started; one the user started is left alone, and a
  banner says how to switch.
- **Daemon:** _Start with sway_ (none, mako, SwayNotificationCenter, dunst) for a setup whose config starts none; the
  choice starts it at once and at every login. _Clicking a notification shows its app_ (off by default) brings the app's
  window to the front; the app still opens the chat or mail through the notification's own action.
- **Position**, **Colors** (the daemon's own, like the focused window of the Windows page with its border as the accent,
  or custom) and **Blur behind notifications** (SwayFX) are shared by the daemons. Then a section per daemon: _mako_
  (width, maximum height, how many at once, timeouts with one for critical notifications, grouping, icons, font, border,
  corners) and _swaync: Notifications_ and _swaync: Control center_ (width, timeouts for normal, unimportant and
  critical ones, grouping, the style with the _Frosted glass_ preset, corners, the panel's size, its widgets and the
  buttons of its button grid, and its other options as JSON). Only the sections of the daemon the page is about show:
  the one that runs, else the one chosen to start; all while neither is known.
- **Widgets and buttons** of swaync's panel are a list below their row: a check button per widget or button (title, Do
  Not Disturb, notifications, media player, volume, brightness, buttons, inhibitors; Do Not Disturb, Wi-Fi, Bluetooth,
  sound, microphone, Sway Things), with buttons to move it up and down; the focus stays where it was after a change.
