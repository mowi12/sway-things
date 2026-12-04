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
competing stack and use no trait ([Services](Backends-Services.md)).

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
| Auto dark mode | darkman |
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

Each area has its section on one of these pages:

- [Services](Backends-Services.md): Bluetooth, the network, sound, printers, scanners, region and time, power
- [Session tools](Backends-Session-Tools.md): screenshots, clipboard and recording, idle and lock, brightness and night
  light, notifications
- [Bar](Backends-Bar.md): waybar and swaybar
- [Desktop integration](Backends-Desktop-Integration.md): GSettings, wallpaper collections, apps and autostart, the
  environment, the XDG desktop portals
