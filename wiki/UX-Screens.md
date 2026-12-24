# UX Concept: Screens

> Part of the [UX Concept](UX-Concept.md), which has what every page shares (window layout, rows, navigation, the apply
> model, indicators). How the pages of the sidebar's Screens group behave beyond the rows of their settings.

## Displays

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
  the other tiles move aside to where the drop puts them, and back once it goes; they move only when the bar comes,
  goes or moves to another edge, never with each motion of the pointer, and the bar holds a little beyond its zone, so
  nothing flickers. Dropped on another output or apart from all of them, it moves to the nearest place next to an edge,
  sharing at least a quarter of it, so the pointer can always cross. Moved away from where it stood (not just nudged),
  the gap it leaves closes: what stood behind it in its row (or column) moves up, it stays next to the output it was
  dropped at, and other gaps stay as they are. After a drop the tiles spring to their places (unless animations are off).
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
  is stored as off says _On for now, because no other display was on_.
- **Hotplug:** outputs appear and disappear live; the output picked stays picked while it is connected.
- **Remembered per combination:** with kanshi installed, every combination of displays is remembered on its own: what is
  set on the page when it saves is kanshi's profile for that combination, and kanshi brings it back whenever those
  displays are connected together, also without the app. Nothing is named or picked by hand. When the combination
  changes, the page shows what kanshi set up for it, so the rows and the canvas always show what runs; the rows then
  have no reset button or machine toggle. The first time, kanshi is started at once. A note above the canvas says so
  (and that kanshi starts with the next login, if it can't be started yet). Without the include line in an existing
  kanshi config, the note gives a command to run in a terminal, with _Copy Command_ (which says _Copied_ for a moment):
  it puts the line at the top, above the user's profiles, takes one further down away and keeps a copy of the config
  next to it. Where no command is safe, the note gives the line with _Copy Line_ and says where it goes; without kanshi,
  it says that installing kanshi makes this happen. The line belongs above the user's own profiles: kanshi applies the
  first profile that matches, so the arrangement made here comes first and the user's profiles stay for the combinations
  never arranged here. While anything of the user's comes before the line, the note is a warning with the command that
  moves the line up; it names the profile that sets up the displays connected now, since every change on the page is
  undone by that profile at once. The page follows kanshi's config, so the warning goes as soon as the line is in place.
  _Reset page_ forgets what was set here for the displays connected (their profile with its pictures and placement, and
  their stored values): what set them up before, a kanshi profile of the user's own or sway, applies again. Our file for
  kanshi shows per combination where each display stands and, in comment lines, which workspaces go on it. Any one
  display alone always comes on, so no combination stays dark.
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
  display on (_With another display on_ isn't _Do nothing_; the same warning is on the Power & Battery page and in
  `doctor`); and while the panel is off for the lid, that its settings stay as they are. The picker says _(off while the
  lid is closed)_ for it, and what is stored for it stays on. The canvas shows only the displays that are on.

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
- **Workspaces placed:** how many, from 1 (default 10, up to 20). sway's own keys reach 1 to 10; the Keys section below
  reaches 11 to 20.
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
- **Keys:** two switches, both off by default, since their keys take the place of the user's own on the same keys.
  - _Keys for workspaces 11 to 20_: `$mod+Ctrl+1` … `$mod+Ctrl+0` go there, with Shift they move the window there. All
    ten are bound, whatever the number placed. A named workspace keeps its name through them, as through `$mod+1` …
    `$mod+0`.
  - _Keys to move a workspace to another display_: `$mod+Ctrl+Shift` with an arrow key or `h`, `j`, `k`, `l` moves the
    focused workspace to the display in that direction. While a rule places the workspaces, the next placement (a
    reload, displays coming and going) or reopening the workspace puts it back on its display.

  The keys are fixed. Below each switch, while it is on, the bindings of the user's they take the place of and those
  read after Sway Things' file that win over them, as on Screenshots & Clipboard. Keyboard Shortcuts lists them read
  only, with _Open Workspaces_. While an XKB option on the Keyboard page switches the layout with Ctrl+Shift
  (`grp:ctrl_shift_toggle` and its kin), a note below the switch names it.
- **New workspaces:** _Layout of new workspaces_, _Split of new workspaces_ and _Back and forth_, which were on Window
  Behavior.
- **Names:** a row per number, 1 to 10 or as many as are placed (up to 20 while the keys for 11 to 20 are on), with a
  name field and an emoji button that puts the emoji in front of the name or in place of the one there, and takes it
  away again; any text works, a Nerd Font glyph too. The bar then shows _🌐 web_ in place of _1_, still in the order of
  the numbers, and the map shows the name under the number. A named workspace keeps its name through `$mod+N` and
  `$mod+Shift+N`, which Sway Things then binds itself; a key of the user's own that reaches it by number only (`$mod+F1`
  to `workspace 1`) is named in a warning above the rows, since it would open the workspace without its name. A name the
  user's config gives through its keys shows as _Named “web” in your config_ until it is changed here. Applied at once:
  open workspaces are renamed. With the user's own waybar, whose files Sway Things never changes, a format that shows
  the numbers only (`{index}`) gets a note with its file and line and what to put there (`{name}`, or `{index} {name}`).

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
┌ ⓘ External displays are set over their cable through DDC/CI, which   ┐
│   needs access to /dev/i2c-*. …  sudo usermod -aG i2c $USER  [Copy]  │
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
  its connector below its name, found in the background each time the page shows (_Looking for external displays…_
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
- **Night Light:** the switch, then _Tool_ only while both wlsunset and gammastep are installed (wlsunset is the
  default; the other one runs if the chosen one is missing), _Schedule_ (_Sunset to sunrise_, _Fixed times_, _Always
  on_), and only the rows of the schedule chosen: _Location_ (_From the time zone_, with the zone and its place below,
  or _Entered by hand_ with latitude and longitude as number fields), _From_ and _To_ (`HH:MM`), the night temperature,
  and the day temperature except while it is always on. The rows are locked while the switch is off.
- **Below the switch:** whether the tool runs (_Runs with wlsunset_), _Starts once you stop changing the settings_ while
  a change waits 0.8 s, or why it can't run (no location for the time zone, fixed times that don't span midnight,
  gammastep's config written by someone else, the tool's own error).
- **Managed externally:** while a line of the user's config starts a night light (wlsunset, gammastep, its indicator,
  redshift, wl-gammarelay, sunsetr), a notice names it with file:line and the line, says that only one night light can
  change the colors, and how to hand over (remove the line, then switch it on here), with _Open Config in Editor_. A
  night light that runs and wasn't started from the config or by Sway Things gets the same notice with its process. The
  rows are locked meanwhile; the switch stays usable while it is on, so it can be switched off.
- **No tool installed:** the section is locked and a notice gives the command that installs wlsunset (zypper, dnf, apt
  or pacman, from os-release), with _Copy_; the page looks again every three seconds while it is on screen.
- From a key or a bar module: `sway-things night-light toggle`; no key is bound by default.
