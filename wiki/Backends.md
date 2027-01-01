# Backends

> Part of the [architecture](Architecture.md). The services and tools Sway Things drives besides sway: BlueZ,
> NetworkManager, the sound server, CUPS, SANE, systemd-timedated and -localed, the notification daemons, the bar and
> GSettings, the tools of Screenshots & Clipboard, logind, ddcutil and the night-light tools of Brightness & Night
> Light, the desktop entries, default apps and autostart runners of Apps & Autostart, and the planned backends for the
> companion tools.

The plan (not built yet) is a backend trait for each area that has competing tools. Today the companion tools Sway
Things drives are kanshi, in `crates/core/src/outputs/kanshi.rs` ([Outputs](Outputs.md)), the notification daemons
([Notifications](Backends-Session-Tools.md#notifications)), and waybar or swaybar, in `crates/core/src/bar/`
([Bar](Backends-Bar.md#bar)), without a trait yet; Bluetooth, the network, sound and printers are services with no
competing stack and use no trait ([Services](Backends-Services.md), [Printers](Backends-Printers.md)).

```rust
// planned
trait Backend {
    fn detect(&self) -> Availability;   // installed? running? version? managed externally by file:line?
    fn read(&self) -> Result<Values>;
    fn apply(&self, change: &Change) -> Result<()>;
    fn generate(&self, state: &State) -> Vec<GeneratedFile>;
}
```

| Area | Backends (reference first); only display profiles, the bar, audio, Bluetooth, the network, printers, notifications, the system clock, the power profile and idle / lock are built |
| --- | --- |
| Display profiles | kanshi, per combination of displays; without kanshi: static `output` lines in `20-output.conf` (no profiles); shikane later |
| Bar | waybar, swaybar (`bar {}` block) |
| Idle / lock | swayidle + swaylock (see [Session tools](Backends-Session-Tools.md#idle-and-lock)) |
| Notifications | mako, swaync, dunst (see [Notifications](Backends-Session-Tools.md#notifications)) |
| Night light | wlsunset, gammastep (see [Session tools](Backends-Session-Tools.md#brightness-and-night-light)) |
| Wallpaper | swaybg via `output * bg`; swww later |
| Launcher | fuzzel, wofi, rofi(-wayland), tofi |
| Screenshots | grim + slurp, swappy / satty (the command line, see [Session tools](Backends-Session-Tools.md#screenshots-clipboard-and-recording)) |
| Clipboard history | cliphist with `wl-paste --watch`; a launcher (fuzzel, wofi, rofi, tofi, bemenu) to pick |
| Screen recording | wf-recorder, wl-screenrec |
| Automatic dark mode | a timer of the systemd user manager; darkman is left alone while it runs (see [Automatic style](Backends-Desktop-Integration.md#automatic-style)) |
| Audio | PulseAudio API via pipewire-pulse or PulseAudio (`libpulse-binding`, on libpulse's threaded main loop) |
| Autostart | our `exec` lines + hand-written `exec` (read-only) + XDG autostart with runner detection (systemd's `xdg-desktop-autostart.target`, dex), see [Apps and autostart](Backends-Desktop-Integration.md#apps-and-autostart) |
| Bluetooth | BlueZ (D-Bus); UPower or the kernel's power supplies for charging |
| Network | NetworkManager (D-Bus) |
| Printers | CUPS (IPP over its domain socket); cups-pk-helper (D-Bus, polkit); Avahi (D-Bus) |
| Scanners | SANE's `scanimage` (subprocess); Avahi (D-Bus) |
| Power | power-profiles-daemon / tuned-ppd, UPower (D-Bus, see [Services](Backends-Services.md#power)) |
| Brightness | logind `Session.SetBrightness` (no root needed); ddcutil for external monitors (see [Session tools](Backends-Session-Tools.md#brightness-and-night-light)) |
| Time / locale | systemd-timedated, systemd-localed (D-Bus, polkit) |

Where a D-Bus service is comes from one type, `dbus::Endpoint` (the system bus, the session bus, a private bus with a
stand-in for tests, or none), with a connection builder; BlueZ and NetworkManager connect at one with `Bluez::at` and
`NetworkManager::at`, and the buses of the pages, of timedated, cups-pk-helper and Avahi are it. The sound server isn't
on D-Bus and has its own `Server`.

`core::dbus` is the only way to a service, which the architecture test checks (R13). Whoever adds a call chooses how
long it waits:

- `dbus::call` for everything a service answers on its own. It gives up after five seconds. zbus itself waits forever,
  so a service that hangs would keep a save, a page or the doctor.
- `dbus::call_patient` for what waits for the user or another device: joining a network, pairing. `dbus::call_asking`
  also lets polkit ask for a password.
- `dbus::signals` to follow a service. It keeps far more unread signals than zbus does by itself. zbus stops reading
  answers too once a subscription is full.

Programs that outlive the app (the night light, swayidle, a recorder, `wl-mirror`, the clipboard's watcher, the bar, a
notification daemon) start only through `core::session::detached`. `setsid -f` returns before the program starts and
says that all went well even if there is no such program. So each start is marked in the program's environment, and half
a second later `detached` looks whether something with that mark runs. If not, the last line the program wrote says why.

Each area has its section on one of these pages:

- [Services](Backends-Services.md): Bluetooth, the network, sound, scanners, region and time, power
- [Printers](Backends-Printers.md): CUPS, cups-pk-helper and Avahi
- [Session tools](Backends-Session-Tools.md): screenshots, clipboard and recording, idle and lock, brightness and night
  light, notifications
- [Bar](Backends-Bar.md): waybar and swaybar
- [Desktop integration](Backends-Desktop-Integration.md): GSettings, wallpaper collections, apps and autostart, the
  environment, the XDG desktop portals

## Installing what is missing

How something is installed on the user's system has one answer, in `crates/core/src/packages/`. No other module knows a
package manager or a package name. Everything here is only shown, never run.

- **The table** (`table.rs`): every program and font Sway Things may ask for, with its home and its package on each
  distribution. Every name is from the distribution's package index ([Sway Reference](Sway-Reference.md)). `of_program`
  finds the entry of an executable. A test checks that every entry has an answer for every package manager.
- **`Installer::detect`** reads the package manager from os-release's `ID`, then `ID_LIKE`: zypper (openSUSE), dnf
  (Fedora), apt (Debian, Ubuntu), pacman (Arch), xbps (Void), apk (Alpine), emerge (Gentoo) and NixOS. On Arch it looks
  for a helper of the AUR in `PATH`: paru, then yay. It reads once; the app does so while it loads.
- **`Installer::install`** answers with an `Install`: the snippet to copy (a command, or on NixOS the lines for the
  configuration), a note on it (from the AUR, or where the lines go), and a sentence for each part the distribution
  doesn't package. `Install::hint` is all of it in words, for the checkup and `sway-things doctor`. What is only in the
  AUR gets a command with a helper, else the address of its AUR page. A distribution Sway Things doesn't know gets the
  name and the home.

A new program or font is one entry in the table, and pages show it with `message::install`
([UI Components](UI-Components.md)).
