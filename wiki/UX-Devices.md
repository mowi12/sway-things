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

## Sound

The Sound page shows the sound server's live state (pipewire-pulse or PulseAudio); nothing of it is stored by Sway
Things, so it has no reset, no indicators and no generated file. Every change applies at once: the server remembers it.

- **Output:** _Output device_, a drop-down of the devices sound can play on, sorted by name, the default chosen (a
  default the page doesn't list, such as one not known yet, shows as _Another device_, and choosing a listed one makes
  it the default); _Connector_ (speakers, headphones, line out) where the device has more than one that is plugged in;
  _Volume_ with the mute button, whose picture follows the level, the slider and the level in percent on its handle.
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
  and a moment after doesn't move it back. A change the server refuses (a profile the headset can't run) shows its error
  below its row until the next try, and the drop-down goes back to what the server has. Sliders go to 100 %; the app
  preference _Allow volume above 100 %_ lets them go to 150 % with a mark at 100 %. A volume set above the range
  elsewhere still shows, with the slider reaching it.
- **Long names:** a drop-down is as wide as its names need, up to 40 characters, and shrinks to 12 on a narrow page; a
  longer name is shortened with an ellipsis, whole in its list and its tooltip, so the page fits a third of a laptop
  screen.
- **Advanced…:** in the header, while pwvucontrol or pavucontrol is installed (pwvucontrol first): balance, latency
  offsets and the routing of every stream stay there.
- **Not available:** without a sound server, a placeholder has the command that starts PipeWire's now and at every login
  to copy (`systemctl --user enable --now pipewire-pulse.socket`); the page looks again every three seconds and comes
  back by itself, also after the server restarts.
- The volume of alert sounds isn't offered: see [Architecture → Backends](Backends.md).
