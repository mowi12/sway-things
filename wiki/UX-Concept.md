# UX Concept

GNOME Settings and macOS System Settings are the model for **structure and behavior**, not for the look. Sway Things
looks like the user's other GTK4 apps and takes its accent color from sway.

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

- **Sidebar** with grouped pages and the search field at the top. The **content pane** on the right.
- **Lines that grow with scrolling:** below the search field, a horizontal line like the separator between the panes
  marks the edge once the page list or the results scroll. At the top it is hidden; over the first 50 px of scrolling it
  grows from the center to the full width, in proportion to the offset, and shrinks again on the way back. It follows
  the scroll position directly, without an animation, and always takes its 1 px, so nothing below it moves.
- A **page** has a header (title + one-line description), sections with setting rows, and a footer showing the files
  that page writes to, each with a _Show_ button that opens it in _Generated config_.
- **Collapsible sections:** every section header has a chevron; a click, `Enter` or `Space` collapses or expands the
  section. Sections start expanded. Which ones are collapsed is remembered per machine across restarts while the
  preference _Remember collapsed sections_ is on (the default); off, all sections are expanded again at the next start.
  Opening a setting through search or a deep link expands its section for the moment without storing that.
- **Generated config** is a window of its own, so it can be tiled next to the app and watched while settings change. A
  tab per generated file shows what Sway Things writes to it for the current settings (also while read-only, since
  showing writes nothing), with its path, and a copy button in the corner of the text, as on a code snippet. A file
  changed outside Sway Things gets a banner with _Show file on disk_ and _Overwrite…_, which asks first and needs the
  include line; a file Sway Things didn't make is never written. The window reads the files again whenever it gets the
  focus. About & Maintenance opens it from its "Generated config" section.
- **About** is the first section of About & Maintenance, part of the page (and so of search and deep links): four rows
  with the value selectable, the version of Sway Things, the running compositor (for SwayFX with the sway it is based
  on), the distribution (`PRETTY_NAME`) and the graphics card that drives the displays, read again each time the section
  shows. Below them a centered _System Details…_ opens a modal dialog with every line of the system details by group,
  like GNOME Settings' System Details: _Software_ (Sway Things, the compositor, GTK, the distribution, the kernel),
  _Services_ (NetworkManager, the sound server, UPower and CUPS, or _Not running_, and whether cups-pk-helper is
  installed), _Hardware_ (every graphics card with its driver and ids, the displays with their mode and scale and the
  input devices with their kinds, or _No sway session_; no serial numbers) and _Tools_ (nm-connection-editor,
  blueman-manager, pwvucontrol, pavucontrol, system-config-printer and the programs of Screenshots & Clipboard, each
  with what it is for, _Installed_ or _Not installed_, and for a missing one the command that installs it with a copy
  button, or _Not packaged for this distribution_). The dialog reads them each time it opens and Escape closes it; _Copy
  System Details_ in its header bar copies them as a plain-text block by group, the one `sway-things doctor` starts
  with, and then says _Copied_ for two seconds. Below the button, a centered line of links with a symbolic icon each:
  _Website_ (a globe), _Source Code (GitHub)_ (code brackets) and _Report a Bug_ (a bug). They open in the default
  browser; the app itself makes no network request.
- **Checkup** follows "About" on About & Maintenance: the checkup of `sway-things doctor`, run each time the section
  shows and again with _Check Again_ beside the summary, with a spinner that says the step (_Validating 10-input.conf
  with sway…_). Nothing runs in the background and nothing outside the page shows its result. The summary says
  _Everything is fine._ or how many problems and warnings there are; below it only the warnings and problems, under the
  heading of their part (Sway config, Generated files, Conflicts, …), each with an icon, its message, the lines sway
  rejects and the hint. A generated file that is missing or out of date has _Regenerate_, which writes it at once (only
  Sway Things' own files); one changed outside has _Overwrite…_, which asks as the Generated config window does; both
  need the include line. While the line is missing, its finding has _Show Instructions_, which brings the welcome screen
  back. A finding in the user's config or kanshi's has a ⋮ menu with _Go to Setting_ (when it is about one), _Open in
  Editor_ at the line and _Copy Line_. After a fix the checkup runs again. The ok findings are folded behind _Show all
  checks (N)_. In a session, a _Reload sway_ row ends the list: _Reload…_ asks as the reload banner does and can't be
  pressed while a risky change waits. Below the list, _Copy Report_ copies the system details and every finding as
  `sway-things doctor` prints them, then says _Copied_ for two seconds.
- **Backup & Restore** follows "Generated config" on About & Maintenance, with two rows. _History_ says how many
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
- **Sliders** mark the setting's default on their track and snap to it while dragged with the pointer (within 2 % of the
  range), so the default is easy to hit. Arrow keys, Page Up/Down and the number field stay exact. A display's scale is
  sent only once the pointer is let go and the control stood still for 0.6 s, so steps in a row are one change: the
  display (often the one the app is on) changes size under the pointer with each one, and a change while the button is
  down would move what the pointer is on.
- **Grouped rows:** settings that are values of one directive (the five colors of `client.focused`) share one row with
  the group's title (_Focused window_), a compact summary of their values (a swatch per color, else the values), the
  directive once in monospace (while _Show sway directives_ is on) and a chevron. It starts collapsed; a click, `Enter`
  or `Space` expands it to the members' rows, indented below it, which don't repeat the directive. A link to a member
  expands its group first.

## Pages

How each page behaves beyond the rows of its settings, and which group of the sidebar it is in.

### Input devices

Settings of input devices (Mouse & Touchpad, Keyboard) apply to all devices of a type or to one device:

- **Device selector:** the sections of one input type start with a _Settings for_ drop-down: _All mice_ (_All
  touchpads_, …) and each device of the type. Devices that aren't connected but have stored values are listed with "(not
  connected)", so their values stay reachable. Picking a device points every row of those sections at it.
- **One device:** a row shows the device's own value, or the value of all devices of the type with the note _Same as all
  mice_. A change stores a value for the device, on this machine by default. Removing a device's own value comes with
  the _Reset_ indicator.
- **No device:** while no device of a type is connected and nothing is stored for the type, its sections show their
  heading with a hint (_No touchpad is connected._) instead of the rows. Without a session the devices aren't known, so
  every section shows.
- **Hotplug:** devices appear and disappear live. When the device picked is gone from the list, the sections go back to
  all devices of the type.
- **Keyboard layouts:** below the _Layouts_ row, a row per layout: a drag handle, its name, a drop-down of its variants
  and ✕. Drag a layout by its handle, or press Alt+↑ / Alt+↓ on its row to move it and Delete to remove it. The last
  layout can't be removed. _Add layout…_ opens a search over the layouts and their variants (name, language, country);
  picking a variant adds the layout with it. A layout and its variant change together, as one change through the safety
  net. _Active layout_ switches the layout in use now (only in a session), and _Try it_ is a field to type in.
- **XKB options:** below the _XKB options_ row, the common ones as controls: _Caps Lock key_ (Caps Lock, Ctrl, Escape,
  Swap with Escape, Off), _Swap left Ctrl and Alt_, _Compose key_ and _Switch layouts with_. _All XKB options_ opens
  every option of the XKB rules by group, with a search, inline on the page, so the safety-net banner stays reachable.
- **Mouse & Touchpad test area:** below the sections, a pad that names the last click (_Left click_, _Double-click_,
  _Right click_, …) to try tapping, the button maps and left-handed mode, and a strip of lines to scroll to feel scroll
  speed and natural scrolling.

### Displays

The Displays page arranges the outputs and sets each one up. Every change is live, except that going back to what sway
chooses (a mode, a position or a scale no longer stored) waits for a reload of sway, since sway has no command for it; a
new mode, a rotation and switching an output off go through the safety net.

- **Arrangement:** a canvas shows the outputs that are on as tiles at their places, scaled to fit with room around them
  for half of the smallest output on every side, each with its number, a short name (_Built-in_ for a laptop's panel,
  else the brand, like _Samsung_) and its mode (with the scale and turn when they aren't the plain ones); a tile shows
  only the lines that fit it (the picked one, too small for all, its scale instead of its name, so a change of it
  shows), and the whole name in its tooltip. Outputs that are off stand right of them with a thin grey outline and no
  fill (picked: the outline in the accent) and say _Off_; picked, only _Use this display_ shows below, since nothing
  else applies to a display that is off. Switched on, a display goes to the place stored for it, else right of the
  others in the same trial, never at 0,0 over another one. Below it a hint: _Drag the displays to where they stand on
  your desk. Pick one to change its settings below._ Without a session the canvas gives way to a hint.
- **Wallpaper preview:** the Wallpaper page shows the displays as this canvas does: the same places, proportions, room
  and frame, each tile with its wallpaper (its fit or color) and the display's number small in its top right corner, so
  most of the picture stays in view; the name is in the tooltip. It only shows: nothing is dragged there, and a click
  picks the display whose wallpaper is edited (with _Same wallpaper on all displays_ on, the tiles can't be picked).
  Displays that are off or show another display's picture aren't on it, since they draw no wallpaper of their own; with
  them gone, the others take more room, at the same places relative to each other.
- **Dragging:** a tile follows the pointer. Near an edge or the center of another output it snaps, and a guide line in
  the accent runs along the outputs it lines up with; pulled out of a snap twice, that direction stops snapping for the
  rest of the drag. With its center near the edge two outputs share, an accent bar marks that edge instead (only where
  the tile fits in): dropped there, it goes in between, and the outputs behind it in that row, with whatever stands on
  them, make room; taken from that same row, it is a reorder, and what stands below doesn't move. While the bar shows,
  the other tiles slide aside to where the drop puts them, and back once it goes; they move only when the bar comes,
  goes or moves to another edge, never with each motion of the pointer, and the bar holds a little beyond its zone, so
  nothing flickers. Dropped on another output or apart from all of them, it moves to the nearest place next to an edge,
  sharing at least a quarter of it, so the pointer can always cross. Moved away from where it stood (not just nudged),
  the gap it leaves closes: what stood behind it in its row (or column) moves up, it stays next to the output it was
  dropped at, and other gaps stay as they are. After a drop the tiles slide to their places (unless animations are off).
  The whole layout then starts at 0,0 and every output that is on gets its position stored, so it comes back as
  arranged. Ctrl+Z goes back to the arrangement before.
- **Identify:** _Identify_ next to the hint shows each display's number and make and model big in the middle of that
  display for three seconds, and outlines the tiles meanwhile, so it is clear which tile is which screen. A display
  plugged in or out meanwhile takes the numbers away, since they may be wrong then.
- **Scaling:** the picked tile has a grip in its bottom right corner. Dragging it along the tile's diagonal scales the
  output, the tile keeping its proportions and showing the scale; it catches at 100, 125, 150, 175 and 200 % and else
  moves in steps of 5 %, from 50 to 300 %. While it is dragged, the other tiles already stand where the new size puts
  them; released, the scale is stored, and once sway reports the new size the layout flows along as for a scale set in
  the row.
- **While a risky change waits** (a new mode, a rotation, a display switched off), another value of the same setting for
  the same display takes its place (still with the safety net, even if it is the value from before), and Revert still
  goes back to what was before the first. _Automatic_ meanwhile puts back what was before and is stored for the next
  reload of sway, as it is when nothing waits, since sway can't try it live. Meanwhile the tiles can be picked but not
  moved or scaled, and the settings of the other displays and every display's _Show_ wait (their controls say why), so
  Revert puts everything back. A new mode or rotation that changes the display's size moves the others along already
  during the trial, and a display switched off has the gap it leaves closed, so nothing overlaps and nothing floats
  apart while the user decides; Revert puts them back, Keep stores them with the change.
- **Keyboard:** Tab reaches the tiles, Space picks one, the arrow keys move it by 10 logical pixels (100 with Shift),
  settled the same way.
- **Overlaps and gaps:** when outputs overlap or don't touch (a config written by hand, a scale changed elsewhere), a
  warning says the pointer can't reach every display and offers _Arrange Side by Side_.
- **Sizes:** when the scale, rotation or mode of outputs changes through Sway Things (one output, or the scale of all of
  them), the layout flows so that what touched still touches, without overlaps and gaps. A change from elsewhere
  (`swaymsg`) is left as it is.
- **Positions are absolute:** a display plugged in later with other displays (another dock) comes back where it stood;
  if it doesn't touch the others then, the warning and _Arrange Side by Side_ help. Arrangements per set of displays
  come with display profiles.
- **The output's settings:** the _Display_ section starts with _Settings for_: _All displays_ and each output, numbered
  as on the canvas, with "(off)" or "(not connected)". A click on a tile picks it there, and the other way round; at
  first the output with the focus is picked. The rows: _Use this display_, _Resolution and refresh rate_ (two choices:
  the resolution, _Automatic_ and then the output's sizes from the largest down, and beside it the refresh rates of that
  size, like _59.951 Hz_, exactly as sway reports them; a new resolution takes its highest rate), _Scale_, _Rotation_
  and _Position_. Where nothing sets the mode, the scale or the position, the row shows what sway chose with the note
  _Chosen by sway_. _All displays_ offers only the scale: a mode, a rotation, a position or switching off is for one
  display at a time. A new mode, a rotation and switching a display off are tried with the safety net. _Use this
  display_ says what happens to a display that is off when sway starts: if no other is on then, Sway Things switches it
  on again (also at a reload, so `$mod+Shift+c` brings a display back after undocking). A display that is on although it
  is stored as off says _On for now: no other display was on_.
- **Hotplug:** outputs appear and disappear live; the output picked stays picked while it is connected.
- **Remembered per combination:** with kanshi installed, every combination of displays is remembered on its own: what is
  set on the page when it saves is kanshi's profile for that combination, and kanshi brings it back whenever those
  displays are connected together, also without the app. Nothing is named or picked by hand. When the combination
  changes, the page shows what kanshi set up for it, so the rows and the canvas always show what runs; the rows then
  have no reset button or machine toggle. The first time, kanshi is started at once. A note above the canvas says so
  (and that kanshi starts with the next login, if it can't be started yet). Without the include line in an existing
  kanshi config, the note says to put the line at the top, above the user's profiles, and shows the line with _Copy
  Line_ (which says _Copied_ for a moment); without kanshi, it says that installing kanshi makes this happen. The line
  belongs above the user's own profiles: kanshi applies the first profile that matches, so the arrangement made here
  comes first and the user's profiles stay for the combinations never arranged here. While anything of the user's comes
  before the line, the note is a warning with the line to move up, to copy; it names the profile that sets up the
  displays connected now, since every change on the page is undone by that profile at once. The page follows kanshi's
  config, so the warning goes as soon as the line is in place. _Reset page_ forgets what was set here for the displays
  connected (their profile with its pictures and placement, and their stored values): what set them up before, a kanshi
  profile of the user's own or sway, applies again. Our file for kanshi shows per combination where each display stands
  and, in comment lines, which workspaces go on it. Any one display alone always comes on, so no combination stays dark.
- **The user's own kanshi profiles:** displays that a profile of the user's sets up stay theirs, and the workspaces are
  still placed (and pictures mirrored) on them. While a rule places workspaces or a display mirrors another, our file
  holds a copy of each of the user's profiles, kept current with their config: their display lines as they wrote them,
  without the lines that place workspaces, and with the hook that places them as the Workspaces page says. The note
  above the canvas says so ("These displays are set up by your kanshi profile Desk, and Sway Things places the
  workspaces on them. Change something here to arrange them here instead."). A workspace moved on the map is remembered
  for the combination without taking over its displays. `sway-things doctor` warns of a line in one of their profiles
  that may move workspaces too (a script of theirs), and of profiles in a file they include after ours, which can't be
  copied.
- **Workspaces:** which workspace goes on which display is set on the [Workspaces](#workspaces) page.
- **Mirroring (with kanshi and wl-mirror):** the last row of a display's settings, _Show_, says what it shows: _Its own
  content_ or _Picture of …_ another display, and for a picture how it fits (_Fit_, _Cover_, _Exact Multiples_). It is
  there for a display that is on while another one is. The picture starts at once as a fullscreen `wl-mirror` window on
  that display, without taking the focus, and comes back whenever kanshi brings the combination back (no daemon: kanshi
  runs the hook). Meanwhile the display stands apart from the others, 2000 logical pixels right of them, which the
  pointer doesn't cross, and its tile is parked beside the others like one that is off, saying _Picture of …_ (its
  position isn't offered). The picture has a workspace of its own named after the display, so no workspace number leads
  there. The workspaces with windows that stood on the display move to the one shown, as does one that lands there later
  (at the next start, reload or kanshi profile), and go back (the first of them shown again, the display at its place
  again) when it shows its own content again; a display that mirrors takes no workspaces, also not from the placement.
  Without kanshi or wl-mirror the row says what it needs, and a remembered picture that can't start (wl-mirror gone)
  leaves its display and its workspaces as they are. A picture that went (its window closed, `wl-mirror` crashed) comes
  back by itself where Sway Things runs anyway: when the app opens and three seconds after displays came or went, when
  kanshi applies a profile, and at each start and reload of sway. A key can bring it back at once:
  `bindsym $mod+Shift+p exec sway-things hook mirror` in the user's config. While it starts, the focus stays where the
  user works.
- **A new display asks once (with kanshi and wl-mirror):** when exactly one display Sway Things has never seen is
  plugged in to a combination set up on the page (the projector or the TV at a meeting), a notification asks: _New
  display: …_ with _Mirror_ (also a click on the notification, as mako has no buttons) and _Extend_. _Mirror_ shows the
  laptop's own panel on it (else the display with the focus, else the leftmost one), with _Fit_; either answer is
  remembered for the new combination, so the next time it comes back as answered without a question. A dismissed or
  ignored notification (it goes after two minutes) changes nothing: the display extends the desktop, as it would anyway,
  and is asked about again the next time it is plugged in, not before. No question for several displays at once (a dock
  with two monitors, also when they come one after the other within a moment), for a display alone (a laptop with its
  lid closed), for a combination a profile of the user's own may set up, or without a notification server that shows
  actions. A display seen before in another combination shows again the picture it showed there, if that display is
  connected; one that extended the desktop there does so again. A display is known by its make, model and serial, so a
  second unit of a model already seen that reports the same serial (some projectors report one for every unit) counts as
  seen and isn't asked about; plugged in again while its question waits, it isn't asked a second time. Without a
  notification server, or one without buttons, kanshi's log says why nothing was asked.
- **Laptop Lid** (only with a built-in panel): _Turn off the built-in display when the lid closes_, off by default.
  While it is on and another display is on, closing the lid turns the panel off and its workspaces move to the other
  display; opening it turns the panel on again and they come back. With no other display on, the system decides
  (logind). Below the switch: a line of the user's config that binds the lid itself, with _Open in Editor_ and how to
  hand over (the switch waits, usable while on); a warning while logind also acts when the lid closes with another
  display on (_With another display on_ isn't _Do nothing_; the same warning is on the Power & Lock page and in
  `doctor`); and while the panel is off for the lid, that its settings stay as they are. The picker says _(off while the
  lid is closed)_ for it, and what is stored for it stays on. The canvas shows only the displays that are on.

### Windows

The Windows page sets the borders, colors, gaps and title bars of tiled windows, every change live.

- **Color presets:** the first section, _Color presets_, shows a button per palette: Catppuccin (Latte, Frappé,
  Macchiato, Mocha), Nord, Gruvbox dark and light, Dracula, Solarized dark and light. Each shows a small focused and
  unfocused window in its colors and its name; its tooltip names the palette's home. A click sets every color of the
  window states and of the focused tab title at once (the app's accent follows the focused border), and a note offers
  _Undo_, which puts the colors from before it back. The button of the palette whose colors are in effect is checked;
  once a single color changes, none is, and the colors are the user's own. A reset of a row or of the page works as for
  any color.
- **Gaps per workspace:** below _Outer gaps_, _Gaps per workspace_ lists the workspaces with gaps of their own: per
  workspace a heading (_Workspace 3_) with ✕, then its _Inner gaps_ and _Outer gaps_ rows, with the indicators of any
  row. A field takes the name of a workspace to add (_3_, _3: mail_); _Add workspace_ gives it the gaps in effect for
  every workspace, so it starts from what it looks like now. A name sway would read as a keyword (`output`, `gaps`) is
  refused under the field. The workspace stays listed until ✕: the reset button of a row sets that gap to the one of
  every workspace and shows only while it differs. ✕ removes both values, and the workspace gets the gaps of every
  workspace again, also when those change later. An open workspace changes at once if it has windows; otherwise it gets
  its gaps when it is next created.
- **Opacity per app:** its own section lists the apps whose windows are see-through: per app a row with the app's name
  (from its desktop entry, else the identifier), the identifier under it, an _Opacity_ slider from 0.1 to 1 and ✕. _Add
  app…_ opens the app picker: the apps with open windows, each with icon, name, identifier and window count, read from
  sway each time it opens, and a field for an `app_id` or `class` typed by hand (an app with no window open). A picked
  app starts at the default, opaque, and stays listed until ✕: its reset button sets it opaque again and shows only
  while it isn't. Its open windows follow every change at once; ✕ removes it and makes them opaque again. The picker is
  reusable for later per-app rules.

### Workspaces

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

### Keyboard Shortcuts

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
  - a **lock** when it can't be changed here: a line read after Sway Things' file, a binding of a mode, keys that need
    quotes, a key of a media key group (_Part of the volume keys, switched on below._);
  - _Removed_ and the keys struck through for a binding of the user's that Sway Things removes;
  - a round **↶ button** (_Back to Your Config's Binding_) on a binding of the user's that Sway Things changed or
    removes, which puts it back at once, like GNOME's reset of a changed shortcut.
- **Search** sits above the list, as wide as it: it matches what a binding does (in the user's language and in English),
  its command, its mode and its keys, as written and as shown, so _super enter_, _super+shift+q_ and _Super + Shift + Q_
  all find theirs; every word must match. Without a match the list gives way to _No Shortcuts Found_ with a hint (_No
  Shortcuts Yet_ when nothing binds any key).
- **A cheat sheet to print or keep:** the ⋮ menu next to _Add Shortcut…_ (_Print or export the shortcuts_) has _Print…_,
  which opens GTK's print dialog, and _Export as PDF…_, which asks where to save it (_Keyboard Shortcuts.pdf_ in
  _Documents_). The sheet has the bindings in effect, in the groups of the list and with their keys as it names them,
  whatever the search shows: keys on the left, what they do on the right, the groups flowing over two columns on
  portrait pages of the print setup's size, a heading never alone at the end of a column, and the columns of a one-page
  sheet about as long as each other. The menu is off while no binding is in effect.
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
- **Later:** editing bindings of modes, touchpad gestures (`bindgesture`), a cheat sheet to print.

### Apps & Autostart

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

### Screenshots & Clipboard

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

### Bar

Waybar, the bar most sway users run, set up without editing JSON and CSS by hand; swaybar as the alternative. A beginner
can go from the top to the looks and meet no technical word; JSON, CSS and the real option names come only under
_Advanced_ and in an item's _Advanced_ expander.

```text
┌ preview ───────────────────────────────────────────────────────────────┐
│ [1 2 3] resize          Sway Things             64% · Home · 76% · 14:32 ● ● ● │
└────────────────────────────────────────────────────────────────────────┘
Preview, close to the real bar: same colors, sizes and fonts, sample values. Select an item to change it.
Start: Workspaces, Binding mode. Center: Window title (Sway Things). End: …, Clock (14:32), Tray.

┌ ▣ Bar program: Waybar                                        [Change…] ┐
│   Sway Things writes Waybar's config and starts it; yours stays as it is.│
│   (how the bar runs: what starts it, whether ours runs, the import)      │
└──────────────────────────────────────────────────────────────────────────┘
BAR      Position · Show the bar (Always / While a key is held) · Key · Size [S|M|L|Huge] · Height · Layer
ITEMS    ┌ Start ────────┐ ┌ Center ───────┐ ┌ End ──────────┐
         │ ▦ Workspaces  ⋯ │ │ ▢ Window…    ⋯ │ │ ◷ Clock      ⋯ │
         │ + Add Item…   │ │ + Add Item…   │ │ + Add Item…   │
LOOK     cards: Simple · GNOME-like · Floating islands · Minimal · Large & high contrast · Like your windows ·
         Classic Waybar · Glass (SwayFX); Colors · Style · Opacity · Rounded corners · Room · Font · Blur
COLORS   seven colors, with the contrast of the text on the background
PLACEMENT, ADVANCED   displays, reserved space, margins, spacing; your own stylesheet, swaybar's status command,
                      the files Sway Things writes
```

- **Preview** at the top: the bar as Waybar draws it, at its real size, with sample values (the clock shows the time
  now, the battery 76 %), over a slice of the top (or bottom) of the wallpaper the Wallpaper page sets (a dark stand-in
  where none is known; never a screenshot); a vertical bar for left and right. It is drawn with the same stylesheet
  Waybar gets: the look's rules and the user's own stylesheet, on widgets with Waybar's names and classes
  (`window#waybar`, `.modules-left`, `#workspaces button.focused`, `#clock.date`, `#custom-media`, a group as `#net`),
  so the user's pills, colors and fonts show as on the screen. The user's stylesheet only ever reaches the preview:
  `@import`, animations and remote pictures are left out, and what GTK 4 can't read is skipped. A group shows its
  members in one pill, a drawer its first one with the others in a closed revealer, which opens while the pointer is
  over it, as in Waybar. A script of the user's never runs here: its item shows its format with its name for the output
  (`♪ media`), or its name. Items that only show while something happens (the binding mode, the privacy dots) aren't
  drawn, nor is an item that can't work here (no battery; its lane row says why). Where an icon font's glyph has no
  installed font, the caption says the icons need Font Awesome or a Nerd Font. Below the preview, while Waybar is the
  bar, a warning names each icon font the bar needs that no installed font covers: the items whose definitions show its
  icons (or the bar's font that names it), and the package that installs it on this distribution, else the font's home
  (_The bar shows icons of Symbols Nerd Font, which isn't installed: battery, network show boxes. Install it: sudo
  pacman -S ttf-nerd-fonts-symbols_). A click on an item, or Enter on it, opens its settings. One caption below: _Sample
  values; select an item to change it. Your scripts don't run here: their items show a sample or their name. 8 items: 2
  at the start, 1 in the center, 5 at the end._, _Your stylesheet … can't be read, so the preview leaves it out._ when
  it can't, and _Scroll sideways to see all of it._ when the bar is wider than the preview. A wide bar pans sideways
  with a drag (mouse or touch; a press that moves less than a few pixels stays a click on the item), with the mouse
  wheel (up and down move it across) and the touchpad, and the item that gets the keyboard focus with Tab scrolls into
  view; a thin scrollbar of its own sits at the bottom edge of the preview, below the bar, never over the items. The bar
  in words (_Left: Workspaces, Binding mode (resize). Center: …_) is the preview's accessible description, not shown.
  With swaybar it shows what swaybar shows: the workspaces and the status command's text, in its look's colors.
- **Bar program:** one card: _Bar program: Waybar_ (or swaybar, or _No bar is set up here_), its state in one line
  (_Runs with these settings._, _Not running; it starts with sway._, _Not installed: install the waybar package._, in
  bold when it needs the user), _Change…_ (_Set Up a Bar…_ while none is), and _Details_ with how the bar runs, which
  open by themselves once when a line of the user's needs a change. The dialog offers _Waybar_ (with _Installed: Waybar
  0.16.0_ or _Not installed_), _swaybar_ and _None: keep your own bar_, each with what it can do, and before a switch
  says what stays and what the other program can't show (_Not shown by swaybar: Network, Volume and 12 more items,
  islands, …_). Nothing is dropped: every setting stays saved, and switching back brings it all back. The default stays
  _None_, so the user's own bar is never replaced unasked. The details say how the bar runs, in plain sentences: who
  starts Waybar. Without a line of the user's, Sway Things starts it with its own files when sway starts, and right away
  the first time. If the user's sway config starts Waybar (an `exec` line, or `swaybar_command waybar` in a `bar` block
  that can't be taken over), the card says the user makes the change themselves, in numbered steps: a command for a
  terminal, with _Copy_ and one sentence on what it does, that keeps a copy of the file (`.bak-sway-things`) and puts
  `#` in front of that line or of the whole `bar { … }` block
  (`cp FILE FILE.bak-sway-things && sed -i '12s/^/# /' FILE`, with the file's real path, links such as `~/.config/sway`
  → `~/dotfiles/…` resolved), the command that takes it back (`sed -i '12s/^# //' FILE`), or the file opened at the line
  (_Open in Editor_); then reload sway (_Reload Sway_, over IPC, or log in again for an `exec` line). Sway Things never
  runs these commands. Once the change is read, the steps give way to what starts Waybar now and, until ours runs,
  _Reload Sway_. For a Waybar that runs as a systemd service (or that a line starts with `systemctl`), the drop-in to
  add. A line that runs a script naming waybar may start it: the card says it can't tell, starts no second bar, and
  offers the line to use instead. Whether ours runs (with a check mark), with _Reload waybar_, which only works on a
  Waybar of ours: insensitive otherwise, with the reason in a line below it (the user's own Waybar is never signaled),
  and confirmed in a line once it ran. And what went wrong when it was last started. A `bar` block of the user's that
  starts swaybar next to ours is a warning with its line. If Waybar isn't installed, the state line says to install it.
- **Your own bar:** where the user's sway config starts their bar in a `bar { … }` block before our include, the card
  says _Your bar: your own Waybar, started by your sway config. Sway Things can show its bar instead: your config and
  your own Waybar config stay untouched, and you can switch back at any time._ with _Use Sway Things' Bar_ (the
  suggested button then). It stores the IDs of their bars, reloads sway, which shows Sway Things' Waybar as their first
  bar and nothing for the others. The banner says _Starting Sway Things' bar…_ until it runs, then asks _Keep this bar?
  Switching back in 15 s_ (15 s from when it shows) with _Keep_ and _Switch Back_. Without _Keep_ it switches back by
  itself; if Sway Things' Waybar ends, ends right after it started, or doesn't run 6 s after the reload, it switches
  back at once and says why (_Sway Things' Waybar ended right after it started._, _… didn't start. Is waybar
  installed?_), with what Waybar wrote under _What Waybar said_. While Sway Things' bar shows, _Switch Back to My Own
  Bar_ is always there: it removes our lines and reloads, so their bar comes back exactly as before (_Your own bar is
  back, exactly as your sway config sets it._). No editing of the config is needed; the numbered steps above remain only
  for what can't be taken over (an `exec` line, a script, a unit, a block after our include).
- **The user's files stay theirs** (hard rule 1): the takeover, the handover, the import and the preview of the user's
  stylesheet only read the user's sway config, Waybar config, stylesheet and scripts (and anything under a dotfiles
  folder they link to); they never write, move, rename or touch them. Sway Things writes only its own files:
  `75-bar.conf`, its Waybar files, the launcher's log and its settings. Where a change in the user's own file is the
  only way, the page gives the command and the user runs it.
- **Import as Starting Point…**: shown while the user has a Waybar config of their own. It asks first, then the bar set
  up here becomes the user's (where it stands, the items, every item with all its options, the user's stylesheet read
  after ours with no look of ours under it), and says in a dialog what couldn't be taken over. The user's files are only
  read.
- **Bar:** position (swaybar only top or bottom); _Show the bar_: _Always_ or _While a key is held_ (it lies over the
  windows then and leaves them the whole screen), with the key (_Super_, _Alt_, _Ctrl_, _Shift_), a row shown only then;
  _Size_, four linked buttons (_Small_, _Medium_, _Large_, _Huge_) that set the height and the text size together; the
  height (0 fits the items) and the layer. With Waybar a key-held bar needs a bar config of sway's that only a reload
  reads, so the change counts in the reload banner until sway reloads.
- **Items:** three lanes, _Start_, _Center_ and _End_, side by side as on the bar: Start on the left, on the right in a
  right-to-left language, where Waybar mirrors the bar too (GTK does it for both), and at the top of a vertical bar. A
  row has the item's icon and name, what it shows (or why it can't work here, with a warning icon) and a ⋯ menu:
  _Settings…_, _Move Up_, _Move Down_, _Move to Start/Center/End_, _Remove_. Every move has three ways: drag a row
  within or between lanes (a line shows where it lands); Alt+↑/↓ within its lane and Alt+←/→ to the lane beside it on
  that side of the screen; or the menu. The focus follows the moved row, and a screen reader hears _Clock moved to End,
  position 2 of 4_. The preview of Waybar mirrors with the page; swaybar's doesn't, as swaybar draws the workspaces on
  the left and the status on the right in any language. Delete or _Remove_ take an item out with a note (_Removed Clock
  from the bar._ _Undo_) for ten seconds; Ctrl+Z anywhere on the page takes back the last move, removal, size or look,
  one at a time. Enter or a double click opens an item's settings. With swaybar the lanes stay, greyed, with a sentence
  that swaybar shows other things and the items stay saved for Waybar.
- **Groups:** several items as one pill. Until there is one, a tip above the lanes says _Tip: drag an item onto another
  to combine them into one pill._ (dismissible). Dragging an item over the middle of another frames it and shows _Drop
  to group_; dropping makes a group of both at that place, named from them (_Network & Audio_ for two of that category,
  else the first one's name), with its name in edit at once. _Group With…_ in an item's menu does the same by keyboard
  or touch: it lists the lane's other items (_Group With Clock_) and groups (_Add to Audio_). A group is a card in its
  lane, a rounded frame like its pill: a header with a symbol (one pill, or a drawer), its name, which a click edits in
  place, the number of its items and a ⋯ menu, and its items as rows inside. The group's menu: _Rename_, _Show the
  Others Only on Hover_ (a drawer), _Open Toward the Left_ / _Right_ and _Open on Click Instead_ for a drawer,
  _Settings…_, the moves, _Ungroup_ and _Remove the Group and Its 3 Items_. In a drawer the first item says _Always
  shown_ and the others _Shown on hover_; an item's menu there has _Make Always Shown_ and _Move Out of the Group_.
  Items move in and out by drag (a line between a group's rows, the group's frame for its end), by Alt+↑/↓ (a step into
  a group passes into it, its first or last place; a step beyond its ends leaves it) and by the menus; a group itself
  moves like an item and never into another group. A screen reader hears _Battery moved into group Audio, 3 of 3_, and a
  member row is _Battery, in group Audio, 3 of 3_. Pointing at a group card, or the focus in it, marks its pill in the
  preview with a dashed outline and opens its drawer there; the preview opens a drawer under the pointer too, and a
  click on a group's pill opens its settings: its items, _Show the others only on hover_, where they slide out, the
  slide time and _Open on a click instead of on hover_. Ungrouping puts the items back where the group was; removing a
  group's last item removes the group.
- **Add Item…** opens the picker for its lane: a search and the items by category (_Basics_, _Sway_, _System_, _Network
  & Audio_, _Media_, _Privacy_, _Custom_), each with its icon, name, what it does, a sample (_Shows: 76%_) and badges:
  _Not available here: No battery here_ (the row can't be picked), _Needs playerctl_, _Uses the network_, _In the bar:
  adds another_. Enter in the search adds the first match. _Custom_ starts with _Your own command…_; the templates
  (pomodoro, camera, updates, …) are in their categories. A template that uses the network is added only after a dialog,
  _This item connects to the internet_, says what it sends where and how often, and that Waybar runs it, not Sway
  Things; _Cancel_ is the default, _Add Anyway_ adds it. The unofficial usage modules of command line agents are in
  _Custom_, each titled _(unofficial)_ and described as using the tool's own login and an undocumented endpoint that may
  change or break: Claude and Codex alone, and _Agents' usage pill_, which asks _Which agent do you use most?_ (Claude,
  Codex) and adds a drawer group: the main agent always shows with its more critical window (a clock for the 5 hours, a
  calendar for the week) and from 90 % its reset countdown; the other agent joins it only at 80 % or at its limit (then
  with the countdown); hovering slides out each agent in detail (the other window, the weekly limits of models); a click
  asks again now, a right click opens the vendor's usage page. An agent's name marks its numbers, or its picture where
  `~/.config/sway-things/waybar/icons/<agent>.svg` exists (no vendor's logo ships). Nothing reaches the network while
  the page is open.
- **An item's settings:** a dialog with _Basic_ rows in plain words for the common items: the clock's format as examples
  with the time now (_14:32_, _2:32 PM_, _14:32:05_, _Sat 21 Nov 14:32_, …; seconds update every second), what the
  battery, volume, network and keyboard layout show, the battery's _Warn below_ and _Critical below_, the workspaces of
  every display and switching with the scroll wheel, the window title's length and icon, the tray's sizes; for other
  items the format with what it shows and how often it updates. _Advanced: every option_ (collapsed where there are
  basic rows) has a field per option the catalog knows, with the option's real name, format strings with _Shows as_,
  numbers checked against their range, choices with waybar's default first, and the rest of its options as JSON, kept as
  they are. The basic rows fill in the advanced fields; _Save_ stores it, _Reset to Default_ goes back to waybar's
  default definition.
- **Your own command:** a name, the program (typed, or _Choose…_ a file) and its arguments, one per line; how it runs
  (_Every few seconds_ with what it costs, _Runs 60 times a minute_; _Once; it prints a line per update_; _When it gets
  a signal_, with the `pkill -RTMIN+n waybar` that triggers it) and whether it prints plain text or JSON. Sway Things
  quotes each argument into Waybar's `exec`, so nothing in them is read by the shell. _Test_ runs it once, without a
  shell, with no input and a time limit, and shows the exit code, the time, what it printed, its errors and the JSON
  fields, with a warning where it takes longer than it runs every, isn't found or isn't executable. Nothing else runs it
  but Waybar. A command that uses the shell (a pipe, a variable) stays text under _Advanced_, and _Test_ is off.
- **Look:** the looks as cards with a small bar in each look, built and drawn as the preview is (the first of the user's
  own items as Waybar's widgets, the stylesheet the look gives Waybar with the user's own stylesheet after it, drawn at
  real size and scaled down, over the wallpaper), so a card shows what applying it gives: _Simple_, _GNOME-like_,
  _Floating islands_, _Minimal_, _Large & high contrast_, _Like your windows_, _Classic Waybar_ and, on SwayFX, _Glass_.
  Every look of Sway Things' own (not _Classic Waybar_) draws a group as one pill, its items 3 px inside it, a drawer's
  items a little quieter; the item under the pointer (and a workspace button) as a smaller shape of the same kind inset
  3 px in its pill or bar, in the look's hover color, with every frame, gradient and shadow of the GTK theme (or a
  `gtk.css` of the user's) taken away; an empty module takes no room; the states modules report (`warning`/`warn`,
  `critical`/`crit`/`limited`, `ok`, the quiet `down` and `paused`) in the look's colors, also in a drawer; the
  pomodoro's phases (work warm, a break green, paused dim, the next phase waiting in the accent, breathing, the last
  minute pulsing; no animation where the desktop turns animations off); and digits of one width. While the user has a
  stylesheet of their own, _Your style_ comes first, with the file's name: their stylesheet alone, on. A card sets the
  style (and the space around the bar it needs) at once, never the items, with a note and _Undo_ (Ctrl+Z too). Since the
  user's own stylesheet is read last and overrides every look, any other look turns it off (its path stays) so the look
  really shows, in the preview and the bar, and says so: _Applied the look “Simple”. Your own stylesheet is off now, so
  this look shows._; _Your style_ turns it on again. The look in use is unmistakable: an accent outline around its card,
  a check badge in the corner of its small bar, a bold title and an _In use_ pill in the accent; the others answer the
  pointer, and screen readers hear which one is selected. While the user's own stylesheet is on, _Your style_ is the
  look in use. Below: _Colors_ (_Waybar's own look_, the default; _Same as your windows_, following the Windows page and
  the user's config; _Your own colors_; _None: only your own stylesheet_), _Style_ (_Connected bar_ or _Islands_),
  opacity, rounded corners, room inside items, font (also with Waybar's own look) and, on SwayFX, _Blur behind the bar_
  (with the bar above floating windows).
- **Colors:** background, text, under the pointer, focused workspace, warning, critical, urgent workspace; below the
  text color its contrast on the background (_12.6:1, easy to read_, or a warning below 4.5:1).
- **Placement:** a check button per display (none checked: all), _Reserve space_, margins and the space between items.
- **Advanced:** _Your own stylesheet_ (read after ours, so its rules win; it stays the user's and isn't checked) with
  _Use on top of the look_ (`bar.style.extra_css_on`) for those who want both: on, it overrides the look; a look card
  turns it off and _Your style_ on again, swaybar's status command, and _Files Sway Things writes_ with _Show Files…_:
  Waybar's `config.jsonc`, `style.css` and `theme.css` read-only, a tab each with the path and _Copy Path_ (with
  swaybar, `75-bar.conf` in _Generated config_).
- **Applied:** at once, as everywhere: Waybar reads its files again (only the Waybar that runs ours), swaybar changes
  live. Handing the bar back hides swaybar until sway reloads, and ends the Waybar Sway Things started.

### Sound

The Sound page shows the sound server's live state (pipewire-pulse or PulseAudio); nothing of it is stored by Sway
Things, so it has no reset, no indicators and no generated file. Every change applies at once: the server remembers it.

- **Output:** _Output device_, a drop-down of the devices sound can play on, sorted by name, the default chosen (a
  default the page doesn't list, such as one not known yet, shows as _Another device_, and choosing a listed one makes
  it the default); _Connector_ (speakers, headphones, line out) where the device has more than one that is plugged in;
  _Volume_ with the mute button, the slider and the level in percent.
- **Input:** _Input device_ (the monitors of the outputs aren't offered), _Connector_, _Volume_ with mute, and _Input
  level_, a meter that moves with the default input while the page is on screen: not on a hidden workspace, where the
  window is suspended, so it doesn't keep the microphone in use ("Speak to test the microphone"). While the meter runs,
  a privacy indicator may show the microphone in use, since the meter does read it; a Bluetooth headset stays in its
  music profile (A2DP), because WirePlumber doesn't switch it for a meter. A monitor of an output as the default input
  shows as _Another device_.
- **Apps:** a row per app that plays or records: its icon, its name, what it plays (or _Recording_), _on_ the device
  when it isn't the default, and its volume with mute. A new row goes where it sorts; the rows already there are never
  moved or rebuilt, so a slider being dragged or focused keeps its row. Screen readers hear each control with its app
  ("Volume of Firefox", "Mute Firefox"). Without any: "No app is playing or recording sound."
- **Sound cards:** for each card that offers a choice, its available profiles (HDMI, a headset's A2DP or HFP), under
  "Connectors and sound quality". _Pro Audio_ is left out unless it is in use: its raw channels don't route HDMI or
  headphones the usual way, so it is a trap for anyone who isn't setting up a studio (Advanced… still offers it).
- **Sliders:** a move is sent at once, and what the server reports while the slider moves, while a request is on its way
  and a moment after doesn't move it back. A change the server refuses (a profile the headset can't run) shows its
  error, and the drop-down goes back to what the server has. Sliders go to 100 %; the app preference _Allow volume above
  100 %_ lets them go to 150 % with a mark at 100 %. A volume set above the range elsewhere still shows, with the slider
  reaching it.
- **Long names:** a drop-down is as wide as its names need, up to 40 characters, and shrinks to 12 on a narrow page; a
  longer name is shortened with an ellipsis, whole in its list and its tooltip, so the page fits a third of a laptop
  screen.
- **Advanced…:** in the header, while pwvucontrol or pavucontrol is installed (pwvucontrol first): balance, latency
  offsets and the routing of every stream stay there.
- **Not available:** without a sound server, a placeholder says how to start PipeWire's
  (`systemctl --user start pipewire-pulse`); the page looks again every three seconds and comes back by itself, also
  after the server restarts.
- The volume of alert sounds isn't offered: see [Architecture → Backends](Backends.md).

### Bluetooth

The Bluetooth page shows BlueZ's live state; nothing of it is stored by Sway Things, so it has no reset, no indicators
and no generated file.

- **Bluetooth section:** a switch for the radio, its subtitle the name other devices see and the address, or _Off_. With
  two or more adapters an _Adapter_ drop-down comes first (not remembered; the first adapter after a restart). A hard
  block (a switch or key) locks the switch. Until BlueZ has answered a change, the switch keeps its new position and is
  insensitive; then it shows BlueZ's state. Turning it off first cancels a connection or pairing that runs. Without
  access to `/dev/rfkill`, the page shows `rfkill unblock bluetooth` with _Copy_. A ⋮ menu next to the switch has
  _Rename…_, the device dialog for the adapter's name (empty: the adapter's own name). Below, _Visible to other devices_
  lets other devices find the computer; its subtitle says how long it stays visible (BlueZ's `DiscoverableTimeout`) and
  the switch follows BlueZ when the time is up. Both act on the selected adapter and are insensitive while the radio is
  off.
- **Off:** while the radio is off, a placeholder _Bluetooth is off_ (icon, title, text) replaces the device sections
  (_My devices_, _Other devices_) and points to the switch. The Bluetooth section stays, with _Visible to other devices_
  and the ⋮ menu insensitive. A soft block (airplane mode, `rfkill`) says so and that the switch lifts it; a hard block
  says how to turn the radio back on. The devices come back as soon as the radio is on.
- **My devices:** the paired devices, connected first: icon, name, _Connected_ or _Not connected_ with the battery,
  _Connect_ or _Disconnect_, and a ⋮ menu with _Rename…_ and _Forget…_ (which asks first). The battery reads _Charging,
  60 %_, _Fully charged_ or _Battery 40 %_ (a coarse level for devices without a percentage: _Battery high_), with a
  battery icon in the row (its charging variant while charging). Whether it charges comes from UPower or the kernel;
  where neither knows (BlueZ only), the row shows just the level and no icon, since a battery without the bolt would
  read as not charging. The level's tooltip says that the device estimates it itself, so it can jump while charging and
  right after.
- **Other devices:** the devices around, as BlueZ knows them. _Connect_ pairs, trusts and connects in one step.
- **Connecting and pairing:** while a device connects or pairs, its status reads _Connecting…_ or _Pairing…_ and its
  button _Cancel_ (the ⋮ menu is insensitive). _Cancel_ ends the attempt, as BlueZ does when it fails on its own with a
  device that is off or out of range, and stops a pairing from going on to connect. No message follows a cancel; the row
  goes back to _Not connected_ or _Not paired_.
- **Search:** see [Searching for devices and networks](#searching-for-devices-and-networks).
- **Pairing dialogs:** compare a code (_Pair_ / _Cancel_), type a shown code on a keyboard (the digits typed so far are
  underlined), enter a PIN or a code, or allow a device without a code. A dialog closes when the device cancels.
- **Advanced…:** in the header, while blueman is installed: starts blueman-manager for what the page doesn't do.
- **Not available:** without BlueZ or without an adapter, the page shows a placeholder and updates by itself once either
  appears.

### Searching for devices and networks

Bluetooth and Network search the same way. The app preferences _Search for Bluetooth devices_ and _Search for Wi-Fi
networks_ choose per page between two modes:

- **Automatic** (the default): Bluetooth discovers the whole time the page is on screen and the radio is on; Wi-Fi asks
  for a scan every 15 s. A spinner with _Searching_ next to _Other devices_ and _Other networks_ says so. There is no
  _Search_ button.
- **Manual:** opening the page shows what BlueZ and NetworkManager already know, and nothing searches by itself. A flat
  _Search_ button with a refresh icon at the right of the heading starts one search: a Bluetooth discovery of 30 s, or
  one Wi-Fi scan that ends when NetworkManager reports the new list. While it runs, a spinner takes the icon's place and
  the button reads _Stop_. The button is insensitive while the radio is off.
- Either way a search stops when the page goes off screen, the radio is turned off or another adapter is chosen.
  Switching the preference shows or hides the button at once.

### Network

The Network page shows NetworkManager's live state; like Bluetooth it has no reset, no indicators and no generated file.

- **Captive portal:** while NetworkManager reports one, a note at the top says the network wants a sign-in, with _Open
  Login Page_ (NetworkManager's connectivity check address in the browser) when NetworkManager has that address.
- **Wi-Fi section:** a switch, its subtitle the network it is connected to or _Off_. With two or more adapters an
  _Adapter_ drop-down comes first (not remembered). A hardware block locks the switch. Without a Wi-Fi adapter the
  section is a hint, and the wired and VPN sections stay usable.
- **Wi-Fi off:** a placeholder _Wi-Fi is off_ (icon, title, text) replaces the known and other networks and points to
  the switch; the wired and VPN sections stay. A hardware block says how to turn Wi-Fi back on. The networks come back
  as soon as Wi-Fi is on.
- **Known networks:** every saved network, the connected one first: a signal icon (four bars), the name, the state and
  security as text (_Connected · WPA2_), _Connect_ or _Disconnect_, and a ⋮ menu with _Details…_ (while connected),
  _Edit…_ (nm-connection-editor) and _Forget…_ (which asks first). Saved networks that aren't around say _Not in range_.
- **Other networks:** the networks around, by signal level and name; for the search see
  [Searching for devices and networks](#searching-for-devices-and-networks). _Connect_ on a secured network asks for the
  password: a field with the eye, checked as NetworkManager checks it, and the note _Saved for all users of this
  computer._ 802.1X and WEP networks offer _Set Up…_, which opens nm-connection-editor. The last row is _Connect to
  Hidden Network…_: name, security (none, WPA & WPA2 Personal, WPA3 Personal) and password.
- **Wrong password:** while the page is on screen, and until a connection it started has finished, NetworkManager asks
  the page when a password is missing or wrong: _Wrong password for “Home”_ with a password field. Canceling gives up
  the connection.
- **Details:** a dialog with selectable values: signal, band, security, link speed, addresses, gateway, DNS, hardware
  address.
- **Wired:** a row per device with its state, speed and address and a switch. While the cable is unplugged the row only
  says _Cable unplugged_, without a switch.
- **VPN:** shown when there are VPN or WireGuard connections: each with its type and state and a switch. A VPN that asks
  for a password or code when it connects gets it through its plugin's auth dialog: the plugin's own window, or, when
  the plugin supports it, a dialog of the page, _Sign in to VPN “Office”_ (_… again_ after a failed attempt), with the
  plugin's text and its fields (a password field for a secret, a text field with the current value otherwise) and
  _Cancel_ / _Connect_. Canceling gives up the connection. Without the plugin's dialog the switch fails with an error
  that names the plugin and says its GNOME package provides the dialog. An OpenConnect VPN signs in through one dialog
  of the page that walks through the server's steps: _Sign in to VPN “Uni”_ with the server's message and the field it
  asks for (username, password, a code; a drop-down for a choice) and _Cancel_ / _Continue_, then _Signing in…_ with a
  spinner until the next field, or _Continue the sign-in in your browser…_ for a web sign-in; it closes once signed in.
  A failed sign-in shows the server's message in the switch's error; a server certificate that fails verification is
  refused.
- **Advanced…:** in the header, while nm-connection-editor is installed.
- **Not available:** a placeholder while NetworkManager isn't running or there is no adapter and no VPN at all, and
  _Networking is turned off_ with _Turn On_; the page updates by itself.

### Printers & Scanners

The Printers & Scanners page shows CUPS's and SANE's live state; like Network it has no reset, no indicators and no
generated file. Its id is `printers-scanners`; `printers` (its id before) and `scanners` open it too. Search finds it by
printer, print, toner, ink, paper, print queue, CUPS, scanner, scan, scanning, document and SANE. It asks CUPS every 2 s
whether anything changed while it is on screen (not while the window is on a hidden workspace) and reads its state again
when something did, at once when it comes on screen and after every action.

- **Printers:** one line per print queue, sorted by title, in the manner of GNOME Settings: a printer icon on a tile,
  the description (else the queue's name) with a _Default_ badge on the default printer, below it the state in words
  (_Ready_, _Printing_, _Paused_, or what stops it: _Out of paper_, _Paper jam_, _Door open_, _Offline_, _Stopped: …_
  with CUPS's message), followed by the warnings (_Toner low_), then the jobs waiting as a small flat button (_2 jobs_)
  that opens the details scrolled to the print queue, with the focus on _Cancel All_ or the first job, and at the end a
  small upright bar per ink or toner in its colors (a cartridge with several inks is striped; the names and levels are
  its tooltip and what screen readers say) and a chevron. A printer that can't print has a warning sign in the warning
  color before its state, which is in the text color (the theme's error color is too faint on a list in some themes). A
  paused printer, or one that rejects jobs, shows _Resume_ on its line. The model, the location, the address and sharing
  are in the details, not on the line. Queues CUPS or the print dialog set up by themselves for one job
  (`printer-is-temporary`) show only while they hold a job.
- **Details:** a click on a line opens them, kept up to date while open: the printer's icon, title, state and badge;
  _Set as Default_ (not on the default), _Pause_ or _Resume_ and _Print Test Page_; the ink and toner, a bar with name
  and level each (_Black Toner: 7 %, low_); the print queue of this printer, oldest first, a line per job with its title
  (_Untitled document_ when CUPS keeps it private), owner, state (_Waiting_, _Held_, _Printing_, _Stopped_) and the time
  it was sent (the date too when not today), with _Cancel_, and _Cancel All_ for two or more ("Nothing is waiting to
  print." without); the description and the location, saved when Enter is pressed in them or the dialog closes, and
  _Shared_, saved at once (other computers see a shared printer while sharing is on for CUPS as a whole); the model, the
  address and the queue's name, selectable; and _Remove Printer…_, which asks first (the queue goes for every user, with
  its jobs) and closes the details once the printer is gone. An action's error shows in the details too. _Close_, Escape
  and the compositor's close end it the same way.
- **Default printer:** _Set as Default_ sets CUPS's default for every user. When `~/.cups/lpoptions` names another
  printer as the user's own default (`lpoptions -d`), apps use that one: the page marks it as the default and a note at
  the top says where it comes from. The page never writes that file.
- **Add Printer…:** at the right of the _Printers_ heading. The dialog is a picker: while it is open it lists the
  driverless printers Avahi finds on the network and on USB, a line each with an icon, the model, the location and
  _Network_ or _USB_; a click on a line adds that printer, and a printer set up at its address already says _Added_ and
  can't be picked. Above the list a spinner says it is looking, then "Click a printer to add it."; after 5 s without a
  printer it says to check that the printer is on, or to type its address. Below, _Or add one by its address_ takes a
  host name, an IP address, or an `ipp://` or `ipps://` address (_Add_ stays insensitive until it is one). Adding names
  the queue after the model (`[A-Za-z0-9_-]`, unique), not shared (the details turn sharing on), and says _Adding “…”…
  CUPS asks the printer what it can do, which can take a minute._; CUPS's error shows in the dialog if the printer is
  offline or not driverless. Without Avahi, the dialog says so and points to the address. Printers that need a driver go
  to _Advanced…_. _Close_, Escape and the compositor's close end it the same way; opening it again shows a new dialog.
- **Authorization:** a change goes to CUPS as the user first; members of CUPS's administrator group (`lpadmin` on Debian
  and Ubuntu, `wheel` or `sys` elsewhere) need no password. For anyone else it goes to cups-pk-helper, whose polkit
  agent asks for an administrator's password. Without cups-pk-helper the error at the top says to install it or which
  group to join; when polkit refuses, it says that no polkit agent may be running. Users cancel their own jobs without
  either.
- **Advanced…:** in the header: system-config-printer when it is installed, else CUPS's web interface in the browser
  (`http://localhost:631/`, or the port the page reaches CUPS on).
- **Not available:** a placeholder in place of the printers while CUPS isn't running (with
  `systemctl start cups.socket`); the page updates by itself. A CUPS whose socket the user may not open gets a
  placeholder with that reason instead, since starting it wouldn't help. A CUPS set up to use a print server on another
  computer gets a placeholder saying so: the page only manages the printers of this computer. The scanners stay either
  way.
- **Scanners:** below the printers, a line per scanner SANE lists, as the printers: a scanner icon on a tile, its vendor
  and model (sane-airscan's protocol and address left out), how it is connected (_Network, driverless (eSCL)_, _USB,
  driverless_, _USB_, _Network_) and a chevron; a click opens the scan dialog. A driverless scanner Avahi finds that
  SANE doesn't list gets a line too, with _SANE doesn't see it yet_ and a warning sign, and can't be clicked. SANE has
  no change events and its backends take a few seconds to look on USB and the network, so the list is read when the page
  comes on screen and with _Search Again_ at the right of the heading (a spinner while it runs; "Looking for scanners on
  USB and on the network… This takes a few seconds." the first time), never in the background. Without a scanner: "No
  scanner found. Make sure it is on and connected, then search again."
- **What is missing:** below the list, a line each with a warning sign, selectable: scanimage isn't installed (with the
  distribution's package: `sane-utils`, `sane-backends` or `sane`); sane-airscan isn't installed, naming the scanners on
  the network it would make usable, or, without any scanner, that most scanners are driverless and need it; sane-airscan
  is installed but SANE doesn't list a scanner Avahi finds (search again, check `/etc/sane.d/dll.d`); a device that
  speaks IPP over USB is plugged in but ipp-usb doesn't run (start it) or isn't installed; a USB scanner the user can't
  use, with the group its device file belongs to (join it and log in again), or without a group, that only the user at
  the computer's screen may. `sway-things doctor` reports the same in its _Scanners_ section, without asking SANE or
  Avahi.
- **Open Document Scanner:** below, while Document Scanner, Skanpage or XSane is installed (the first of them): it
  starts that app, for several pages from the glass with editing, OCR, and the rest.
- **Scan dialog:** the scanner's name and connection at the top; on the left the preview frame ("Put the document on the
  glass, then preview it here."), on the right what the scanner offers, read with `scanimage -A` while "Reading what the
  scanner can do…" shows: _Source_ (_Glass (flatbed)_, _Document feeder_, _Document feeder, both sides_, or the
  scanner's own name), _Colors_ (_Color_, _Gray_, _Black and white_, by whatever names the backend gives them; color
  first), _Resolution_ (the scanner's values, or the common ones within its range; 300 dpi first), _Paper size_ (A4,
  Letter, Legal, A5, A6 as far as the glass holds them, and _Whole area_; Letter first in the Americas), and _Save as_:
  PDF, PNG, JPEG and TIFF as far as this scanimage writes them (a note names the others: built without them; PDF needs
  JPEG). An option the scanner doesn't have isn't shown. _Preview_ scans the page at a low resolution into the frame
  (not from the feeder, which would take a sheet: the button says so). _Scan_ scans a page, or for a PDF from the feeder
  every sheet in it; a progress bar with "Scanning page 2… 45 %" and _Cancel_ take the place of the buttons, and Escape
  cancels too. The page scanned shows in the frame; then "2 pages scanned. Save them, or scan another.", _Save…_ (the
  suggested button), _Scan Another Page_ and _Discard_; for an image, which holds one page, "The page is scanned. Save
  it, or scan it again." and _Scan Again_, which replaces it. While pages wait, _Save as_ stays as it was. _Save…_ opens
  the file chooser in the Documents folder with `Scan 2026-11-22 09.31.pdf`; it asks before it replaces a file, and only
  that file is written, whole or not at all, off the main loop while the dialog says _Saving…_ and takes no other
  action. Then "Saved as “…”." with _Open_ (the desktop's app) and _Show in Folder_. Errors say what to do in words
  (busy, cover open, paper jammed, no paper in the feeder, no access, the scanner can't be reached, a setting it doesn't
  take) with scanimage's output under _Details_. Closing the dialog cancels a scan that runs and removes the pages that
  weren't saved.

### Notifications

The Notifications page sets up the notification daemon that runs: mako, SwayNotificationCenter (swaync) or dunst. Its
settings go into files of Sway Things in the daemon's own format (see
[Backends → Notifications](Backends.md#notifications)); the daemon reads them again after each change.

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

### Brightness & Night Light

The page has a live part and a part of settings: the brightness is set at once and nothing of it is stored, like the
Sound page; the night light is settings whose tool Sway Things starts (see
[Backends → Brightness and night light](Backends.md#brightness-and-night-light)).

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

### Power & Lock

The page has the idle handling first, settings Sway Things stores (with indicators and the page's reset, see
[Backends → Idle and lock](Backends.md#idle-and-lock)), then what logind does with the lid and the power button, read
only, and the live state of power-profiles-daemon and UPower, which Sway Things doesn't store either (see
[Backends → Power](Backends.md#power)).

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

### Region & Time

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

### Environment

The Environment page sets environment variables for the whole session. They go into Sway Things' own environment.d file
(see [Backends → Environment](Backends.md#environment)); its rows say "Applies after re-login".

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

### Sidebar groups

| Group | Pages |
| --- | --- |
| **Devices** | Mouse & Touchpad · Keyboard · Cursor & Tablet · Displays · Sound · Bluetooth · Network · Printers & Scanners |
| **Appearance** | Windows · Wallpaper · Apps Look & Feel · Bar |
| **Desktop** | Window Behavior · Workspaces · Keyboard Shortcuts · Notifications · Apps & Autostart · Screenshots & Clipboard |
| **System** | Power & Lock · Brightness & Night Light · Region & Time · Accessibility · Environment · About & Maintenance |

A thin line, inset to the rows' text, separates the groups: above every group heading but the first, none between the
pages of a group and none in the search results. Like the headings, the lines take no focus, so the arrow keys skip
them.

## Navigation and search

- **Search finds individual settings, not just pages.** Each registry entry has a title, keywords and synonyms ("dpi",
  "sensitivity" → _Pointer speed_; "caps lock" → _XKB options_). Choosing a result opens the page, scrolls to the
  setting and highlights it briefly.
- **Results replace the page list** while the search field has text. Each shows its title and where it is (_Mouse &
  Touchpad › Touchpad_, or the group of a page); text too long for the sidebar ends in an ellipsis, and the sidebar
  keeps its width. Titles rank before keywords, subtitles and sway directives, and every page is found by its name, with
  settings or without. The results stay after one is opened, so the next one is a click away. `Enter` in the search
  field opens the best result, `Down` moves into the results (or the pages), `Up` from the first one goes back to the
  field. From the page, `Esc` goes back to the result, and once more clears the search.
- **Keyboard-first:** typing anywhere (or `Ctrl+F`) focuses search; arrow keys move through the sidebar without opening
  pages; `Enter` (or a click) opens one; `Esc` clears the search or goes back from the page to the sidebar. Every
  control is reachable with `Tab`.
- **Every page is listed** from the start. A page with settings in the registry shows them in rows, by section; a page
  that isn't built yet shows its header and a placeholder saying so.
- **Narrow mode:** sway often gives the window half a screen or less. Below **960 px** the app shows one pane at a time:
  the sidebar, then the page with a back button (an arrow) above it. With a larger font the threshold grows to what the
  sidebar and the page need side by side.
  - The threshold is the sidebar (240 px plus a 1 px separator) next to the widest page with every row's controls beside
    its text, with the default fonts of Debian (DejaVu Sans) and Arch Linux, which are wider than most: Window Behavior
    needs 705 px with DejaVu Sans (712 px on Arch), for the drop-down of the floating modifier's buttons; Windows 682
    px, Mouse & Touchpad and Keyboard 634 px.
  - Every page fits a tile a third of a laptop screen wide (544 px: 1646 px at 175 %, less the borders) without
    scrolling sideways; the rows move their controls below the text there. With DejaVu Sans the pages need 436 px (Mouse
    & Touchpad, Keyboard) to 517 px (Window Behavior). The page's margins shrink from 32 px to 12 px below 544 px. A
    window narrower than the open page scrolls it sideways instead of cutting it off.
  - Opening a page (`Enter`, a click, a search result, a deep link) shows it and moves the focus to its first control.
    `Esc` or the back button shows the sidebar again, with the focus on the open page or the opened result.
  - Below the back button, the same line as below the search field grows as the page scrolls. It exists only in narrow
    mode, together with the back button.
  - Typing or `Ctrl+F` on the page shows the sidebar with the search field.
  - The window switches live while it is resized. The open page stays, and so does the pane with the keyboard focus (the
    page if neither has it); the other pane can't be reached with `Tab` while hidden.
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
  │ Keep the change to Mouse › Enabled? Reverting in 12 s  [Revert] [Keep] │
  └────────────────────────────────────────────────────────────────────────┘
  ```

  The banner sits above the page and names the setting by section and title, and the device for a change of one device
  (_Mouse › MX Master 3 › Enabled_). Nothing is saved until _Keep_; _Revert_, the end of the countdown (the safety-net
  timeout preference) or closing the window puts the old value back, and the row shows it again. While the change waits,
  its row shows the tried value. When the banner appears, _Revert_ gets the focus, so a stray key press undoes the
  change instead of keeping it, and screen readers announce the banner. One risky change at a time: another one is
  refused at its row until this one is kept or reverted. The last output, the last keyboard and the last pointing device
  can't be disabled; the row says why.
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

## Per-setting indicators

A row stays lean: status as small badges (icon and text) under the sway line, actions behind buttons next to the
control. Badges are labels, never buttons. The reset and _This machine only_ buttons keep their room while hidden, and
so does the ⋮ menu in rows whose setting the user's config sets too, so a control never moves when they appear: a slider
being dragged stays under the pointer when its first change stores a value.

| Indicator | When | Shown as | Actions |
| --- | --- | --- | --- |
| **Reset** | the value is stored in Sway Things | ↺ button | removes the value: back to the value of the user's config where it sets one (tooltip _Use your config's value_, with the other settings of its line, and sent at once), else the default (_Reset to default_); for one device back to the value of all devices of the type; a risky setting goes through the safety net |
| **This machine only** | the value is stored | computer toggle, pressed for the host overlay; new values of device- and output-bound settings start there | moves the value between `settings.toml` and the host overlay |
| **Your config wins** | a line of the user's config after our include overrides the stored value | badge marked for attention (warning icon and border) and a ⋮ menu | the menu shows file:line and the line, then _Let my config win_, _Open config in editor_, _Copy line_ |
| **Overridden** | a line of the user's config before our include is dead while the value is stored | plain badge and a ⋮ menu | as above |
| **Needs another setting** | the setting only matters while another one is set (blur passes while blur is on) | the control is disabled, the reason under the line (_Turn on Blur first_) | none; the stored value stays |
| **Requires SwayFX** / **Requires sway ≥ x.y** | the running compositor lacks the setting | badge with a lock; the control is disabled, with the reason as tooltip | none |
| **Requires _tool_** | backend tool not installed | page stays visible but disabled, with install commands for zypper / dnf / apt / pacman | (comes with the pages that need backends) |
| **Managed externally** | something else is in charge (e.g. a custom wallpaper script, file:line) | explanation + handover | Wallpaper: a notice per `exec` line that starts a wallpaper tool, with _Open config in editor_; other pages with their backends |

- The ⋮ button appears only on a row with a conflict. _Let my config win_ isn't offered for risky settings; their reset
  goes through the safety net. _Open config in editor_ opens the file at the line in the
  [user's editor](#opening-the-config-in-an-editor).
- **Reset page…** in the page header removes every stored value of the page after asking. Values of risky settings stay:
  the question names them and says to reset them from their rows, so a page reset never needs the safety net. The button
  can't be pressed while there is nothing it would remove. What the user's config sets comes back at once, as with _Let
  my config win_; the wallpaper collections stay.
- **Back to the default** on the Wallpaper page: the default (the user's own `bg` line, else none; for one display, the
  wallpaper of all displays) is always the first tile of the pictures, wherever its file lies, and _Use Default_ beside
  what the edited display shows goes back to it. Trying a picture never loses the way back. A fit or color chosen while
  the user's own picture shows changes how that picture is drawn; it never replaces the picture with a color.
- Indicators follow the state, the user's config and the include status live.
- **Notices** say something about a page as a whole rather than one row: the captive portal (Network), kanshi and
  displays that overlap (Displays), apps that can't read the settings (Apps Look & Feel). Every page draws them alike,
  as a framed box like a section with an icon (information, or a warning when something keeps the page from working),
  the text and, where there is something to do, one button.
- **Commands and lines to copy** (a command for a terminal, a line for a config file) are always a block of their own,
  set off from the text around them, in monospace: a command starts with a dim `$`, a line has none. The block wraps
  only between words, never with a hyphen, and puts each part of a long command (`&&`, `||`, `|`) on a line of its own
  ending in `\`; what is copied is the text as given. Its copy button sits inside it (_Copy Command_, _Copy Line_) and
  shows a check with _Copied_ for two seconds. The welcome screen keeps its labeled _Copy_ button, its main action.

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
- **Read-only until enabled**: _Look around first_, or opening a page from the sidebar, dismisses the welcome screen,
  after which a persistent banner remains above every page, with **Show instructions** to bring the welcome screen back.
  It shows again at the next start while the line is still missing. All pages show current values (from IPC + parser),
  conflicts and the generated-config preview. Controls are disabled with "Add the include line to change settings". So
  users see what the app would manage before they enable it, and it works as a viewer of their config.
- **Line not last:** once enabled, if some of the user's lines come after the include, a banner says how many and that
  they win where they set the same thing; it can be dismissed.

  ```text
  ┌ ⓘ Not enabled yet: add one line to your sway config to change settings. ┐
  │   [Show instructions]                                                   │
  └─────────────────────────────────────────────────────────────────────────┘
  Pointer speed        ──────●────   (disabled)
  pointer_accel 0.30 · from ~/.config/sway/config:120
  ```

## Handover flows for companion tools

Built for the Bar page, planned with the Notifications and Power & Lock pages. When a tool is configured by a
hand-written file that we may not write (e.g. `~/.config/waybar/config.jsonc`):

```text
⚠ Your sway config starts its own waybar (~/.config/sway/config:334), so the bar set up here doesn't show.
  To change that, edit a line of that file; it is not a command for a terminal.
    1. Open ~/.config/sway/config, your sway config, at line 334, inside bar { … }.  [Open in Editor]
    2. Remove that whole bar { … } block (the one with swaybar_command waybar), or put # in front
       of each of its lines.
       Changing the swaybar_command line isn't enough: sway runs it without options, …
    3. Save the file and reload sway: with the button, or with your reload shortcut.  [Reload Sway]
waybar runs, but with another config.                                                 [Reload waybar] (insensitive)
Nothing to reload yet: the waybar that runs has its own config, and Sway Things leaves it alone. …
Your waybar config: ~/.config/waybar/config.jsonc                         [Import as Starting Point…]
```

An `exec waybar` line gets _2. Replace exec waybar with this line:_ and the line with _Copy_ instead.

Without a line of the user's that starts the tool, our include starts it with our files.

For tools with include support (sway, kanshi; both built), the flow is the same as the first-run instructions: one line
to paste.

## Opening the config in an editor

The app doesn't fix a conflict itself, since it never edits the user's config; opening the file at the line keeps the
fix one click away. _Open config in editor_ (welcome screen, ⋮ menu of a conflict) follows the _Editor command_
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

- Follows the user's **GTK theme**, **system font** and **dark/light preference**.
- **Light and dark are both required.** Every page, dialog, banner and indicator is designed and checked in both, and
  switches live when the preference changes. Our own CSS uses theme colors (named colors or the theme's tokens), never
  hard-coded light or dark values, so a custom GTK theme keeps working.
- **Accent = sway's focus color** (`client.focused` child border, default `#285577`). Changing it on the Windows page
  recolors the app live, so the accent is personal to each setup. An app preference switches back to the theme's accent.
- **App preferences** (accent source, safety-net timeout, editor command, show sway directives, remember collapsed
  sections, volume above 100 % on the Sound page, and whether Bluetooth and Wi-Fi search automatically or only with
  _Search_) are a "Sway Things" section at the bottom of About & Maintenance. There search, the CLI and reset work for
  them like for any setting, without a separate preferences window in a tiling window manager.
- Our own CSS only for structure (sidebar, rows, cards, banners).

## SwayFX

With SwayFX detected, the Windows page gets the effect sections **Corners**, **Blur**, **Shadows**, **Dim inactive** and
**Animations** (SwayFX ≥ 0.6). The Bar (planned) and Notifications pages get layer-effect toggles (blur behind waybar or
notifications; on Notifications _Blur behind notifications_). On vanilla sway these controls show "Requires SwayFX".

## Accessibility

- Every control has an accessible name (AT-SPI via GTK); icon-only buttons get labels.
- Full keyboard operation, visible focus, no information carried by color alone (indicators have icons and text).
- Text and indicator contrast meets WCAG AA (4.5:1) in light **and** dark, including on the sway accent color.
- Respects text scaling and the user's font.
