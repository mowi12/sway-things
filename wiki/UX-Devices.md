# UX Concept: Devices

> Part of the [UX Concept](UX-Concept.md), which has what every page shares (window layout, rows, navigation, the apply
> model, indicators). How the pages of the sidebar's Devices group behave beyond the rows of their settings.

## Input devices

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
- **Workspaces:** which workspace goes on which display is set on the [Workspaces](UX-Desktop.md#workspaces) page.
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

## Sound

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

## Bluetooth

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

## Searching for devices and networks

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

## Network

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

## Printers & Scanners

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
