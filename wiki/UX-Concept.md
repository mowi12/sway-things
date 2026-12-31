# UX Concept

GNOME Settings and macOS System Settings are the model for **structure and behavior**, not for the look. Sway Things has
a look of its own, calm and flat, and takes its accent color from sway. How its texts read is in
[UX Writing](UX-Writing.md).

## Window layout

```text
┌ Sway Things ──────────────────────────────────────────────────────────┐
│ 🔍 Search settings…        │  Mouse & Touchpad                         │
├────────────────────────────┤  Pointer speed, scrolling and touchpad    │
│ DEVICES                    │                                           │
│ ▸ Mouse & Touchpad       ◀ │  POINTER                                  │
│   Keyboard                 │  Pointer speed        ──────●────────     │
│   Cursor & Tablet          │  pointer_accel 0.30                       │
│   Displays                 │  Acceleration profile    [ Adaptive ▾ ]   │
│   Sound                    │  Natural scrolling                 [  ●]  │
│   Bluetooth                │                                           │
│   Network                  │                                           │
│   Printers & Scanners      │                                           │
│ APPEARANCE                 │  TOUCHPAD                                 │
│   Windows                  │  Tap to click                      [  ●]  │
│   Wallpaper                │  …                                        │
│   Apps Look & Feel         │                                           │
│   Bar                      │  TEST AREA                                │
│ DESKTOP                    │  ┌ Click, double-click and scroll here ┐  │
│   …                        │  └─────────────────────────────────────┘  │
│ SYSTEM                     │                                           │
│   …                        │  ~/.config/sway/sway-things/10-input.conf │
└────────────────────────────┴───────────────────────────────────────────┘
```

- **Sidebar** with the search field at the top and every page under its group, whose heading has an icon. The **page**
  is beside it. The marked page has a highlight, which glides there when another one is opened.
- **Another page** fades into the place of the one before in under 0.2 s. It can be used from the start, so fast
  switching and going back never wait. Without animations it is just there.
- **The title bar** is sway's, as for every other window. The app draws none of its own.
- A **page** has a header (title + one-line description), sections with setting rows, and a footer showing the files
  that page writes to, each with a _Show_ button that opens it in _Generated Config_.
- **Sections that fold:** every section has its title above its card, with a chevron. A click, `Enter` or `Space` on the
  title folds the section or unfolds it, and the page scrolls along until all of it shows. Sections start unfolded.
  Which ones are folded is remembered per machine across restarts while the preference _Remember collapsed sections_ is
  on (the default); off, all sections are unfolded again at the next start. Opening a setting through search or a deep
  link unfolds its section for the moment without storing that.
- **Generated config** is a window of its own, so it can be tiled next to the app and watched while settings change. A
  tab per generated file shows what Sway Things writes to it for the current settings (also while read-only, since
  showing writes nothing), with its path, and a copy button in the corner of the text, as on a code snippet. A file
  changed outside Sway Things gets a banner with _Show the file on disk_ and _Overwrite…_, which asks first and needs
  the include line; a file Sway Things didn't make is never written. The window reads the files again whenever it gets
  the focus. About & Maintenance opens it from its "Generated Config" section.
- **About** is the first section of About & Maintenance, part of the page (and so of search and deep links): four rows
  with the value selectable, the version of Sway Things, the running compositor (for SwayFX with the sway it is based
  on), the distribution (`PRETTY_NAME`) and the graphics card that drives the displays, read again each time the section
  shows. Below them a centered _System Details…_ opens a modal dialog with every line of the system details by group,
  like GNOME Settings' System Details: _Software_ (Sway Things, the compositor, GTK, the distribution, the kernel),
  _Services_ (NetworkManager, the sound server, UPower and CUPS, or _Not running_, and whether cups-pk-helper is
  installed), _Hardware_ (every graphics card with its driver and ids, the displays with their mode and scale and the
  input devices with their kinds, or _No sway session_; no serial numbers) and _Tools_ (the names of the
  [helper programs](UX-System.md#helper-programs) in two lines, _Installed_ and _Not installed_). The dialog reads them
  each time it opens and Escape closes it; _Copy System Details_ below them copies them as a plain-text block by group,
  the one `sway-things doctor` starts with, and then says _Copied_ for two seconds. Below the button, a centered line of
  links with a symbolic icon each: _Website_ (a globe), _Source Code (GitHub)_ (code brackets) and _Report a Bug_ (a
  bug). They open in the default browser; the section itself makes no network request.
- **Checkup** follows "About" on About & Maintenance: the checkup of `sway-things doctor`, run each time the section
  shows and again with _Check Again_ beside the summary, with a spinner that says the step (_Validating 10-input.conf
  with sway…_). Nothing runs in the background and nothing outside the page shows its result. The summary says
  _Everything is fine._ or how many problems and warnings there are; below it only the warnings and problems, under the
  heading of their part (Sway config, Generated files, Conflicts, …), each with an icon, its message, the lines sway
  rejects and the hint. A generated file that is missing or out of date has _Regenerate_, which writes it at once (only
  Sway Things' own files); one changed outside has _Overwrite…_, which asks as the Generated Config window does; both
  need the include line. While the line is missing, its finding has _Show Instructions_, which brings the welcome screen
  back. A finding in the user's config or kanshi's has a ⋮ menu with _Go to Setting_ (when it is about one), _Open in
  Editor_ at the line and _Copy Line_. After a fix the checkup runs again. The ok findings are folded behind _Show all
  checks (N)_. In a session, a _Reload sway_ row ends the list: _Reload…_ asks as the reload banner does and can't be
  pressed while a risky change waits. Below the list, _Copy Report_ copies the system details and every finding as
  `sway-things doctor` prints them, then says _Copied_ for two seconds.
- **Backup & Restore** follows "Generated Config" on About & Maintenance, with two rows. _History_ says how many
  snapshots there are and when the newest was taken (read each time the section shows), and _Show…_ opens a modal dialog
  that lists them newest first: each row is the local time, which expands to every setting that differs from now
  (_Section › Title: now → then_, or _Same as now_), with _Restore…_. _Export or import_ has _Export…_, a Save dialog
  for one file with the settings of both files, and _Import…_, an Open dialog for such a file. _Restore…_ and _Import…_
  ask first, listing what changes (twelve lines, then _and N more_), the settings among them that can lock the user out,
  and for an import what Sway Things doesn't know and leaves out; then the settings are replaced at once behind the
  safety-net banner (_Keep the restored settings?_), and only _Keep_ saves them. Both need the include line; the export
  doesn't.
- A **setting row** has a title, optional plain-language subtitle and the control on the right. For sway settings an app
  preference (_Show sway directives_, off by default) adds the **sway directive in monospace** as a line below the
  subtitle (`pointer_accel 0.30`), so users who want to learn the config language see it as they go and the others get a
  quieter page. Switching it changes every row at once.
- **Narrow rows:** a row keeps its controls beside the text while the text keeps 160 px next to them; a slider shrinks
  from 200 to 120 px first. On a narrower row the controls move below the text, aligned to the end, so the text never
  gets squeezed. Each row decides for itself: a switch stays beside its text where a slider has already moved below.
- **Sliders** have their value on the handle and mark the setting's default on their track, which holds a handle that is
  dragged over it, so the default is easy to hit. Arrow keys and Page Up/Down go step by step. A double click on the
  handle, Enter or a digit makes it a field for any value the setting accepts, also one beyond the track, which gets
  longer then. A number too fine for a slider, as a latitude, has a number field instead. A display's scale is sent only
  once the pointer is let go and the control stood still for 0.6 s, so steps in a row are one change: the display (often
  the one the app is on) changes size under the pointer with each one, and a change while the button is down would move
  what the pointer is on.
- **Grouped rows:** settings that are values of one directive (the five colors of `client.focused`) share one row with
  the group's title (_Focused window_), a compact summary of their values (a swatch per color, else the values, named
  where they could be mixed up: _Above: 0 px · Below: 4 px_), the directive once in monospace (while _Show sway
  directives_ is on) and a chevron. It starts folded; a click, `Enter` or `Space` unfolds the members' rows, indented
  below it, which don't repeat the directive. A link to a member unfolds its group first.

## Pages

The sidebar groups the pages. Where a page needs more than its rows and the rules on this page, its section is in the
page of its group.

| Group | Pages |
| --- | --- |
| [**Devices**](UX-Devices.md) | Mouse & Touchpad · Keyboard · Cursor & Tablet · Sound |
| [**Connections**](UX-Connections.md) | Network · Bluetooth · Printers & Scanners |
| [**Screens**](UX-Screens.md) | Displays · Workspaces · Wallpaper · Brightness & Night Light |
| [**Appearance**](UX-Appearance.md) | Windows · Apps Look & Feel · Bar |
| [**Desktop**](UX-Desktop.md) | Window Behavior · Keyboard Shortcuts · Notifications · Apps & Autostart · Screenshots & Clipboard |
| [**System**](UX-System.md) | Power & Battery · Lock Screen · Region & Time · Accessibility · Environment · Helper Programs · About & Maintenance |

Space and the headings separate the groups. The headings take no focus in a wide window, so the arrow keys skip them.

## Navigation and search

- **Search finds individual settings, not just pages.** Each registry entry has a title, keywords and synonyms ("dpi",
  "sensitivity" → _Pointer speed_; "caps lock" → _XKB options_). Choosing a result opens the page, scrolls to the
  setting and highlights it briefly.
- **Results replace the page list** while the search field has text. Each shows its title and where it is (_Mouse &
  Touchpad › Touchpad_, or the group of a page); text too long for the sidebar ends in an ellipsis, and the sidebar
  keeps its width. Titles rank before keywords, subtitles and sway directives, and every page is found by its name, with
  settings or without. A page is also found by the words people look for ("monitor" → _Displays_, "volume" → _Sound_),
  before the settings about them. The results stay after a setting is opened, so the next one is a click away. `Enter`
  in the search field opens the best result, `Down` moves into the results (or the pages), `Up` from the first one goes
  back to the field. From the page, `Esc` goes back to the result, and once more clears the search.
- **What was found** fades in where the pages were, with the words of the search marked in the titles. A page is where a
  search ends: opening one brings the pages back.
- **The arrow keys never pick:** in a list, a grid of pictures or a group of radio buttons they only go from one to the
  next. `Enter`, `Space` or a click picks. A number and a slider are the exception, as the arrow keys are how they
  change.
- **Keyboard-first:** typing anywhere (or `Ctrl+F`) focuses search; arrow keys move through the sidebar without opening
  pages; `Enter` (or a click) opens one; `Esc` clears the search or goes back from the page to the sidebar. `Tab` goes
  to the marked page and then past the others to the page itself. Every control there is reachable with `Tab`. `Ctrl+W`
  closes the window and `Ctrl+Q` quits, as in GTK apps. Both revert a risky change that waits first, as closing the
  window does. A dialog closes with `Esc`, and so does a window that a deep link opened, such as one from the bar, until
  it shows another page. Any other window stays open.
- **Every page is listed** from the start. A page with settings in the registry shows them in rows, by section; a page
  that isn't built yet shows its header and a placeholder saying so.
- **Narrow mode:** sway often gives the window half a screen or less. Below **960 px** only the icons of the groups stay
  beside the page, in a column of 52 px. With a larger font the threshold grows to what the sidebar and the page need
  side by side.
  - A click on an icon spreads the column out into the whole list, which lies over the page. The icon stays under the
    pointer as the heading of its group. The glass does the same and becomes the search field, as typing or `Ctrl+F` on
    the page does.
  - Opening a page (`Enter`, a click, a search result, a deep link) takes the list back to its icons, ends the search
    and moves the focus to the first control of the page. `Esc` or a click on the page closes the list without opening
    one. `Esc` on the page goes to the icon of its group.
  - The threshold is the sidebar (240 px) next to the widest page with every row's controls beside its text, with the
    default fonts of Debian (DejaVu Sans) and Arch Linux, which are wider than most: Window Behavior needs 705 px with
    DejaVu Sans (712 px on Arch), for the drop-down of the floating modifier's buttons; Windows 682 px, Mouse & Touchpad
    and Keyboard 634 px.
  - Every page fits beside the icons in a tile a third of a laptop screen wide (544 px: 1646 px at 175 %, less the
    borders) without scrolling sideways; the rows move their controls below the text there. The page's margins shrink
    from 32 px to 12 px while the page gets narrower than 592 px, down to 492 px. A window narrower than the open page
    scrolls it sideways instead of cutting it off.
  - The window switches live while it is resized. The open page and the keyboard focus stay. Whoever is in the list
    keeps it: it lies over the page then.
- **Deep links:** `sway-things open displays`, `sway-things open input.keyboard.repeat_rate`: a page id or the key of a
  setting. Waybar modules, bindings and launchers can jump straight to a page or setting; a setting's row is scrolled
  into view (its group expanded), focused and highlighted briefly. A setting of an input type without devices opens just
  the page.
- **Single instance:** starting the app again focuses the existing window and switches page.
- **Stable app_id** `io.github.mowi12.SwayThings`, so users can write rules for it, e.g.
  `for_window [app_id="io.github.mowi12.SwayThings"] floating enable`.

## Apply model

- **Instant.** No Apply buttons anywhere. Changes take effect live and are saved after a short debounce, as in
  mainstream settings apps; the safety net keeps that from locking anyone out.
- **Safety net** for risky changes (display mode, disabling an output or input device, keyboard layouts, variants and
  XKB options):

  ```text
  ┌────────────────────────────────────────────────────────────────────────┐
  │ Keep the change to Mouse › Enabled? Reverting in 12 s  [Keep] [Revert] │
  └────────────────────────────────────────────────────────────────────────┘
  ```

  The banner sits above the page, with the time that is left along its edge, and names the setting by section and title,
  and the device for a change of one device (_Mouse › MX Master 3 › Enabled_). Nothing is saved until _Keep_; _Revert_,
  the end of the countdown (the safety-net timeout preference) or closing the window (`Ctrl+W`, `Ctrl+Q`) puts the old
  value back, and the row shows it again. While the change waits, its row shows the tried value. When the banner
  appears, _Revert_ gets the focus, so a stray key press undoes the change instead of keeping it, and screen readers
  announce the banner. One risky change at a time: another one is refused at its row until this one is kept or reverted.
  Only between changes of the layouts, variants and XKB options, the next one keeps the one that waits. The last output,
  the last keyboard and the last pointing device can't be disabled; the row says why.
- **Badges** for settings that can't apply live: "Applies after re-login" (environment variables, Xwayland), "Applies
  after reload".
- **Reload banner:** once a change that applies after a reload is saved in a running session, a banner above every page
  counts the waiting changes:

  ```text
  ┌────────────────────────────────────────────────────────────────────────┐
  │ ⟳ 2 changes apply after sway reloads its config      [Reload sway…]   │
  └────────────────────────────────────────────────────────────────────────┘
  ```

  _Reload sway…_ always asks first: a reload starts the bars again and runs the `exec_always` lines again. If a setting
  sway only reads at login changed (Xwayland), the question also says that sway reports its line as an error after the
  reload until the next login. The button can't be pressed while a risky change waits for _Keep_ or _Revert_. A change
  set back to the value sway runs with no longer counts, and the banner goes after any reload of sway, also one from a
  key binding or `swaymsg reload`. Without a session nothing waits: sway reads the files when it starts.

## Notes with Undo

A click that changed or removed several things at once, or something no single control brings back, shows a note over
the bottom of the page: a page was reset, a palette or a look was applied, an item of the bar or a folder of a
collection was removed. It says what happened, stays ten seconds and offers _Undo_. `Ctrl+Z` does the same, except while
a text is typed.

Keeping and undoing never meet. The banner asks only about a change that could take away the screen, the keyboard, the
pointer or the bar, and nothing is saved until it is answered. What a note is about is saved already. When a risky
change begins to wait, the note goes, and what would show one is greyed out and says _Keep or revert the change first_.

## Per-setting indicators

A row stays lean: status as small badges (icon and text) under the sway line, the row's own actions as small flat
buttons beside the title. Badges are labels, never buttons. The reset, _This machine only_ and ⋮ buttons appear beside
the title only when they apply, and the title's line is as tall as they are, so neither the control nor the row's height
moves when they fade in: a slider being dragged stays under the pointer when its first change stores a value. Every
control ends at the row's edge, without room kept free for them.

| Indicator | When | Shown as | Actions |
| --- | --- | --- | --- |
| **Reset** | the value is stored in Sway Things | ↺ button | removes the value: back to the value of the user's config where it sets one (tooltip _Use your config's value_, with the other settings of its line, and sent at once), else the default (_Reset to default_); for one device back to the value of all devices of the type; a risky setting goes through the safety net |
| **This machine only** | the value is stored | computer toggle, pressed for the host overlay; new values of device- and output-bound settings start there | moves the value between `settings.toml` and the host overlay |
| **Your config wins** | a line of the user's config after our include overrides the stored value | badge marked for attention (warning icon and border) and a ⋮ menu | the menu shows file:line and the line, then _Let My Config Win_, _Open Config in Editor_, _Copy Line_ |
| **Your config wins at login** | a value is stored for an input type, and a line before our include sets it for one device | badge marked for attention and a ⋮ menu | as above |
| **Overridden** | a line of the user's config before our include is dead while the value is stored | plain badge and a ⋮ menu | as above |
| **Needs another setting** | the setting only matters while another one is set (blur passes while blur is on) | the control is disabled, the reason under the line (_Turn on “Blur” first_), which names a setting that can be found on the page | none; the stored value stays |
| **Requires SwayFX** / **Requires sway ≥ x.y** | the running compositor lacks the setting | badge with a lock; the control is disabled, with the reason as tooltip | none |
| **Requires _program_** | a program the setting needs isn't installed | badge with a lock, a link to the program's row on [Helper Programs](UX-System.md#helper-programs) and the [command that installs it](#installing-programs) below the row; the control is disabled, with the reason as tooltip | a switch that was turned on can still be turned off |
| **Managed externally** | something else is in charge (e.g. a custom wallpaper script, file:line) | explanation + handover | Wallpaper: a notice per `exec` line that starts a wallpaper tool, with _Open Config in Editor_; other pages with their backends |

- **A setting whose program is missing is never hidden**, so a feature that needs one more package can be found. Each
  missing program is said once: where every row of a section needs it, one message above the rows has the command and
  the link, and the rows are only greyed out (_These settings need swayidle and swaylock_); where only some rows do,
  each has its badge and the first of them the command. Where one of several programs is enough, the badge names them
  all (_Requires wlsunset or gammastep_) and the command installs one. The app looks again when a page opens and when
  the user turns back to the window.
- The ⋮ button appears only on a row with a conflict. _Let My Config Win_ isn't offered for risky settings; their reset
  goes through the safety net. _Open Config in Editor_ opens the file at the line in the
  [user's editor](#opening-the-config-in-an-editor).
- **Reset Page** in the page header removes every stored value of the page at once, and a [note](#notes-with-undo) takes
  it back. Values of risky settings stay: the note names them and says to reset them from their rows, so a page reset
  never needs the safety net. The button is always there and can't be pressed while there is nothing it would remove.
  What the user's config sets comes back at once, as with _Let My Config Win_; the wallpaper collections stay. _Undo_
  puts every value back into the file it was in, except where the user made another change meanwhile.
- **Back to the default** on the Wallpaper page: the default (the user's own `bg` line, else none; for one display, the
  wallpaper of all displays) is always the first tile of the pictures, wherever its file lies, and _Use Default_ beside
  what the edited display shows goes back to it. Trying a picture never loses the way back. A fit or color chosen while
  the user's own picture shows changes how that picture is drawn; it never replaces the picture with a color.
- Indicators follow the state, the user's config and the include status live.
- **Notices** say something about a page as a whole rather than one row: the captive portal (Network), kanshi and
  displays that overlap (Displays), apps that can't read the settings (Apps Look & Feel). Every page draws them alike,
  as a framed box like a section with an icon (information, or a warning when something keeps the page from working),
  the text and, where there is something to do, a button (two at most); a tip has a close button.
- **Commands and lines to copy** (a command for a terminal, a line for a config file) are always a block of their own,
  set off from the text around them, in monospace: a command starts with a dim `$`, a line has none. The block wraps
  only between words, never with a hyphen, and puts each part of a long command (`&&`, `||`, `|`) on a line of its own
  ending in `\`; what is copied is the text as given. Its copy button sits inside it (_Copy Command_, _Copy Line_) and
  shows a check with _Copied_ for two seconds. The welcome screen keeps its labeled _Copy_ button, its main action.

## Installing programs

Where a program or font is missing, the page says what it is needed for and then how to install it, worded the same
everywhere:

- **Packaged:** the distribution's command in a block with _Copy Command_, for zypper, dnf, apt, pacman, xbps, apk and
  emerge.
- **Only in the AUR:** _This command builds it from the AUR_ and the command of paru or yay, whichever is installed.
  Without one, the address of the package in the AUR.
- **NixOS:** _Add this to environment.systemPackages in your NixOS configuration_ and the line in a block with _Copy
  Line_. Fonts and services name the option they need.
- **Not packaged:** _This distribution has no package of satty_ and where to get it. The rest of what is missing still
  gets its command.
- **Another distribution:** the name to look for and the program's home.

Sway Things never runs any of it.

## First run: instructions only

The app **never** adds the include line itself: not touching a hand-written file is the core promise, and one copied
line is little to ask for it. On first run (or whenever the line is missing) it shows:

```text
┌ Welcome to Sway Things ──────────────────────────────────────────┐
│ Sway Things never edits your config. It writes its own files     │
│ and needs ONE line at the end of ~/.config/sway/config:          │
│                                                                  │
│   include ~/.config/sway/sway-things/*.conf          [Copy]      │
│                                                                  │
│ [Open config in editor]           Waiting for the line… ⟳        │
└──────────────────────────────────────────────────────────────────┘
```

- A file watcher and the parser detect the line, including one written by hand earlier or in an included file.
- If the line exists but isn't last, the app explains the consequence (some of the user's lines win) instead of
  demanding a change.
- The line must cover every file Sway Things generates. If the config includes only some of them, the app stays
  read-only, names the files that are missing and shows the full line.
- If the line isn't found but part of the config can't be followed (an include that runs a shell command), the app stays
  read-only, names that include and suggests adding the line to the main config.
- If there is no config of the user's own yet (sway reads `/etc/sway/config`), the instructions say to create one first.
- **Where it shows:** the welcome screen takes the place of the page in the content pane; the sidebar stays usable. It
  has a **Copy** button for the line, **Open config in editor** (the [user's editor](#opening-the-config-in-an-editor))
  and _Waiting for the line…_. It closes by itself once the watcher finds the line, and opens the page that was open.
- **Read-only until enabled**: _Look Around First_, or opening a page from the sidebar, dismisses the welcome screen,
  after which a persistent banner remains above every page, with **Show Instructions** to bring the welcome screen back.
  It shows again at the next start while the line is still missing. All pages show current values (from IPC + parser),
  conflicts and the generated-config preview. Controls are disabled with "Add the include line to change settings". So
  users see what the app would manage before they enable it, and it works as a viewer of their config.
- **Line not last:** once enabled, if some of the user's lines come after the include, a banner says how many and that
  they win where they set the same thing; it can be dismissed.
- **Another version runs the hooks:** while a hook runs, a banner names the `sway-things` that sway finds, its version
  and the app's, since one may drop settings it doesn't know. It goes once both are the same version. Dismissed, it
  stays away until the version changes or the app starts again.

  ```text
  ┌ ⓘ Not set up yet. Add one line to your sway config to change settings. ┐
  │   [Show Instructions]                                                   │
  └─────────────────────────────────────────────────────────────────────────┘
  Pointer speed        ──────●────   (disabled)
  pointer_accel 0.30 · from ~/.config/sway/config:120
  ```

## Handover flows for companion tools

Built for the Bar page, planned with the Notifications and Lock Screen pages. When a tool is configured by a
hand-written file that we may not write (e.g. `~/.config/waybar/config.jsonc`):

```text
⚠ Your sway config starts its own waybar at ~/.config/sway/config:334, so the bar set up here doesn't show.
  To change that, edit a line of that file; it is not a command for a terminal.
    1. Open ~/.config/sway/config, your sway config, at line 334, inside bar { … }.  [Open in Editor]
    2. Remove that whole bar { … } block (the one with swaybar_command waybar), or put # in front
       of each of its lines.
       Changing the swaybar_command line isn't enough: sway runs it without options, …
    3. Save the file and reload sway: with the button, or with your reload shortcut.  [Reload Sway]
waybar runs, but with another config                                                  [Reload waybar] (insensitive)
Nothing to reload yet. The waybar that runs has its own config. …
```

An `exec waybar` line gets _2. Replace exec waybar with this line:_ and the line with _Copy_ instead.

Without a line of the user's that starts the tool, our include starts it with our files.

For tools with include support (sway, kanshi; both built), the flow is the same as the first-run instructions: one line
to paste.

## Opening the config in an editor

The app doesn't fix a conflict itself, since it never edits the user's config; opening the file at the line keeps the
fix one click away. _Open Config in Editor_ (welcome screen, ⋮ menu of a conflict) follows the _Editor command_
preference:

- **A command** is a program with its arguments, split like a shell splits words (quotes and backslashes group them) but
  never run by a shell, so nothing in it is expanded. `{file}` and `{line}` are filled in (`foot nvim +{line} {file}`,
  `code -g {file}:{line}`); without `{file}` the file comes last, and without a known line (the welcome screen) an
  argument with `{line}` is left out. A command with a quote that isn't closed is refused with the reason on the row.
  Some terminals need `-e` before the editor (Ghostty, Alacritty: `ghostty -e nvim -c {line} {file}`), while foot takes
  the editor directly. Ghostty swallows `+LINE` arguments as its own, so with Ghostty (also as `$TERMINAL`) set the
  command in the field and use `-c {line}` for vim and nvim.
- **Empty** (the default) means `$VISUAL`, else `$EDITOR`, with `+LINE` and the file. Those are terminal editors as a
  rule, so they run in a terminal: `xdg-terminal-exec` if it is installed, else `$TERMINAL -e`. Without an editor
  variable or a terminal, the desktop's default application for text files opens the file.
- An editor that can't start, or ends with an error, says so where the button is, until an open works.

## Theming

- **One look of its own**, the same on every desktop. It follows the user's **system font** and text size and the
  desktop's wishes for **dark or light** and for **more contrast**. The GTK theme and the user's `gtk.css` don't change
  it, so nothing is unreadable because of a theme.
- **Light and dark are both required.** Every page, dialog, banner and indicator is designed and checked in both, and
  switches live when the preference changes. Stylesheets take every color from the tokens of the look, never a value of
  their own.
- **Accent = sway's focus color** (`client.focused` child border, default `#285577`). Changing it on the Windows page
  recolors the app live, so the accent is personal to each setup. An app preference takes the look's own blue instead,
  which also stands in while sway's color isn't known.
- **App preferences** (accent source, safety-net timeout, editor command, show sway directives, remember collapsed
  sections, volume above 100 % on the Sound page, and whether Bluetooth and Wi-Fi search automatically or only with
  _Search_) are a "Sway Things" section at the bottom of About & Maintenance. There search, the CLI and reset work for
  them like for any setting, without a separate preferences window in a tiling window manager.
- Every part is drawn from one set of foundations, components and construction kits: [UI Components](UI-Components.md).
- **Warnings and errors** are never colored text, which is harder to read: the icon of the kind is in its color, aligned
  with the first line, the text in the normal color.

## SwayFX

With SwayFX detected, the Windows page gets the effect sections **Corners**, **Blur**, **Shadows**, **Dim inactive** and
**Animations** (SwayFX ≥ 0.6). The Bar and Notifications pages get layer-effect toggles (_Blur behind the bar_, _Blur
behind notifications_). On vanilla sway these controls show "Requires SwayFX".

## Accessibility

- Every control has an accessible name (AT-SPI via GTK); icon-only buttons get labels.
- Full keyboard operation, visible focus, no information carried by color alone (indicators have icons and text).
- Text and indicator contrast meets WCAG AA (4.5:1) in light **and** dark, including on the sway accent color.
- Respects text scaling and the user's font.
