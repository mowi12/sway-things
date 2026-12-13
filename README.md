<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="data/branding/icon-dark.svg">
    <img
      src="data/icons/hicolor/scalable/apps/io.github.mowi12.SwayThings.svg"
      width="128"
      height="128"
      alt="Sway Things app icon"
    >
  </picture>
</p>

<p align="center">
  <a href="https://sway-things.org">
    <img src="https://img.shields.io/badge/website-sway--things.org-2fb5a8" alt="Website: sway-things.org">
  </a>
  <a href="https://github.com/mowi12/sway-things/actions/workflows/ci.yml">
    <img src="https://github.com/mowi12/sway-things/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI status">
  </a>
  <a href="https://github.com/mowi12/sway-things/releases">
    <img src="https://img.shields.io/github/v/release/mowi12/sway-things?include_prereleases" alt="Latest release">
  </a>
  <a href="LICENSES/GPL-3.0-or-later.txt">
    <img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue" alt="License: GPL-3.0-or-later">
  </a>
  <a href="https://build.opensuse.org/package/show/home:mowi12:sway-things/sway-things">
    <img
      src="https://build.opensuse.org/projects/home:mowi12:sway-things/packages/sway-things/badge.svg?type=default"
      alt="openSUSE Build Service status"
    >
  </a>
  <a href="https://api.reuse.software/info/github.com/mowi12/sway-things">
    <img src="https://api.reuse.software/badge/github.com/mowi12/sway-things" alt="REUSE status">
  </a>
</p>

# Sway Things

A settings app for the [sway](https://swaywm.org) Wayland compositor and the tools around it.

Sway Things gives sway the familiar shape of a desktop settings app: a searchable sidebar of pages, controls that apply
instantly, and a safety net for risky changes. It doesn't pull in a desktop environment, and it doesn't take over your
hand-written config.

> **Status: 0.11.0.** It covers the pages listed under [Features](#features); packages are in
> [Installation](#installation), and the [changes](CHANGELOG.md) per release are in the changelog.

## Why

Sway is configured entirely through text files. That's great, until you want to try a different pointer speed, find the
XKB option that turns Caps Lock into Escape, or arrange three monitors. Today's graphical tools each cover one area, or
come as an all-in-one shell that rewrites your config.

Sway Things covers sway itself, its usual companion tools (kanshi, waybar, swayidle, swaylock, notification daemons, …)
and the everyday system basics (sound, Bluetooth, Wi-Fi, power) in one window.

## Principles

- **Your config stays yours.** Sway Things never edits a file it didn't create. It writes its own include files, and you
  add a single `include` line to your sway config yourself. The app shows you exactly which line.
- **Instant, with a safety net.** Changes apply live. Risky ones (display mode, turning off an output, keyboard layout)
  revert after 15 seconds unless you press _Keep_.
- **Transparent.** See every file the app generates, which of your own config lines conflict with a setting, and reset
  any setting to its default.
- **Made for sway.** Built for sway and SwayFX, not ported from another desktop. It follows your GTK theme (light or
  dark), and its accent color is your sway focus color.
- **No root, no daemon.** It runs as your user. System changes go through polkit, and nothing keeps running in the
  background.
- **Shareable.** One settings file you can keep in your dotfiles, with optional per-machine overrides.

## Features

Released so far are the pages **Mouse & Touchpad**, **Keyboard**, **Windows** (with the SwayFX effects) and **Window
Behavior** (v0.1), **Bluetooth** and **Network** (v0.2), **Cursor & Tablet**, **Displays**, **Sound**, **Apps Look &
Feel** and **Workspaces** (v0.3), **Wallpaper** (v0.4), **Keyboard Shortcuts**, **Screenshots & Clipboard**, **Apps &
Autostart**, **Notifications** and **Printers** (v0.5), **Bar**, **Brightness & Night Light**, **Region & Time**,
**Environment** and scanning on **Printers & Scanners** (v0.6), **About & Maintenance** and what are now **Power &
Battery** and **Lock Screen** (v0.8, as one page, Power & Lock), and **Accessibility** (v0.11), so every page below is
released.

### Devices

- **Mouse & Touchpad:** speed, acceleration, scrolling, tap to click, per-device settings, a test area
- **Keyboard:** layouts and variants, layout switching shortcut, Caps Lock and other XKB options, key repeat
- **Cursor & Tablet:** cursor theme and size, hiding the cursor, mapping a tablet or touchscreen to a display
- **Sound:** output and input devices, volume, per-app volume, device profiles

### Connections

- **Network:** Wi-Fi networks and their passwords, 802.1X networks like eduroam, hidden networks, wired and VPN
  connections, VPN sign-in that can remember the user name and password, adding WireGuard, OpenConnect and OpenVPN VPNs
  from a form or a file
- **Bluetooth:** turning it on and off, finding, pairing and connecting devices
- **Printers & Scanners:** driverless printers added in a click, their state and ink, the default printer and the print
  queue; the scanners SANE finds, and scans into images or PDF

### Screens

- **Displays:** drag-and-drop arrangement, resolution, scale, rotation, mirroring, profiles (kanshi), built-in display
  off when the lid closes at a desk
- **Workspaces:** names and icons, placement on displays, a map of the workspaces
- **Wallpaper:** an image, a collection whose pictures take turns (at login, daily or every few minutes), or a color,
  for all displays or one, with a preview of the displays and a picture browser
- **Brightness & Night Light:** screen, external monitor and keyboard brightness, a night light with wlsunset or
  gammastep

### Appearance

- **Windows:** focus colors, color presets such as Catppuccin or Nord, borders, gaps (also per workspace), title bars,
  an opacity for all windows and per app, SwayFX effects (blur, shadows, rounded corners)
- **Apps Look & Feel:** light or dark style, GTK theme, a theme made from one color of your own for windows and apps,
  icons, fonts, text size and font rendering (Qt themes planned)
- **Bar:** waybar or swaybar, items in lanes and groups from a picker, looks, a preview over your wallpaper, templates
  such as a pomodoro timer or the usage limits of Claude Code and Codex

### Desktop

- **Window Behavior:** focus follows the mouse, focus wrapping, floating windows, dragging tiled windows, popups during
  fullscreen, XWayland
- **Keyboard Shortcuts:** every binding in one searchable list, editing without touching your files, conflicts, binding
  modes such as the resize mode, touchpad gestures, media keys with an on-screen display, a cheat sheet to print or
  export as PDF
- **Notifications:** Do Not Disturb, the daemon that runs, look and behavior of mako and swaync
- **Apps & Autostart:** terminal and launcher, default apps, one list of what starts at login
- **Screenshots & Clipboard:** screenshot keys, clipboard history, screen recording

### System

- **Power & Battery:** power profile, battery and charge limit, what the lid and the power button do
- **Lock Screen:** locking, turning the screens off and suspending after a while, the lock screen's look, with the
  screen blurred or pictures of a folder behind it
- **Region & Time:** time zone, automatic time and time zone, language and formats
- **Accessibility:** high contrast, status shapes, animations, scrollbars, the blinking text cursor; the way to a larger
  cursor, larger text and key repeat
- **Environment:** Wayland variables for older apps, environment variables, the XDG portal check, screen sharing
- **About & Maintenance:** system details, dependency check, generated config, export / import

The complete list is in the [Feature Catalog](wiki/Feature-Catalog.md).

## Also a command line tool

Everything the app can set is also scriptable:

```sh
sway-things open keyboard                 # open the app on a page
sway-things set input.touchpad.tap true   # change a setting
sway-things get windows.gaps.inner        # read a setting
sway-things doctor                        # system details, setup and conflicts
```

## Requirements

- sway ≥ 1.10, or SwayFX ≥ 0.5
- GTK ≥ 4.18

Everything else depends on the page. A page whose tools are missing stays visible and tells you how to install them.

### Devices

- **Bluetooth:** BlueZ, and UPower to read whether a device charges; blueman is optional, for what the page hands over
  to it.
- **Network:** NetworkManager; nm-connection-editor is optional, for what the page hands over to it. OpenConnect VPNs
  sign in with openconnect.
- **Sound:** the PulseAudio API, served by PipeWire (pipewire-pulse) or PulseAudio; pwvucontrol or pavucontrol is
  optional, for its _Advanced…_ button.
- **Printers & Scanners:** CUPS, Avahi to find printers and cups-pk-helper for changes without CUPS's administrator
  group; system-config-printer is optional, for its _Advanced…_ button. Scanning uses SANE's scanimage, with
  sane-airscan for driverless scanners and ipp-usb for those on USB.

### Displays and the bar

- **Displays:** kanshi, when installed, remembers each combination of displays, and wl-mirror mirrors a display; both
  are optional.
- **Wallpaper:** set through sway, which draws it with swaybg; webp-pixbuf-loader is optional, for WebP pictures.
- **Brightness & Night Light:** systemd-logind, ddcutil for external monitors, and wlsunset or gammastep; all optional.
- **Bar:** waybar, or swaybar; its usage templates for Claude Code and Codex need curl and jq. All optional.

### Desktop tools, all optional

- **Screenshots & Clipboard:** grim and slurp, wl-clipboard, cliphist for the history, swappy or satty to edit, and
  wf-recorder or wl-screenrec to record.
- **Keyboard Shortcuts:** SwayOSD for its on-screen display.
- **Notifications:** mako, swaync or dunst.
- **Apps & Autostart:** dex, where nothing else starts the XDG autostart entries.

### System services, all optional

- **Region & Time:** systemd-timedated and systemd-localed, and geoclue for the automatic time zone.
- **Power & Battery:** power-profiles-daemon or tuned-ppd, UPower for the batteries, systemd-logind for the lid and the
  power button, and swayidle and swaylock to lock and turn off after a while.
- **Environment:** checks xdg-desktop-portal-wlr and xdg-desktop-portal-gtk.

## Installation

Packages for openSUSE Tumbleweed (x86_64), Fedora, Debian 13 and Ubuntu 26.04 (x86_64 and aarch64) come from the
[openSUSE Build Service](https://build.opensuse.org) project `home:mowi12:sway-things`. Fedora Rawhide and Debian
unstable are built too, on a best-effort basis: their packages may lag behind when those distributions change under
them. The AUR for Arch Linux is planned.

### One command

On any of these distributions, one command finds yours, adds the repository with its signing key (after checking the
key's fingerprint) and installs the package. It asks before it installs sway along with it.

With `--dry-run` it only prints what it would do, and `--uninstall` removes it all again (piped: `sh -s -- --dry-run`).

```sh
curl -fsSL https://sway-things.org/install | sh
```

To read the script before running it:

```sh
curl -fsSLO https://sway-things.org/install.sh
less install.sh
sh install.sh
```

To set it up by hand instead, follow your distribution below.

### openSUSE Tumbleweed

```sh
repo=https://download.opensuse.org/repositories/home:/mowi12:/sway-things
sudo zypper addrepo "$repo/openSUSE_Tumbleweed/home:mowi12:sway-things.repo"
sudo zypper install sway-things
```

### Fedora

```sh
repo=https://download.opensuse.org/repositories/home:/mowi12:/sway-things
sudo dnf config-manager addrepo --from-repofile="$repo/Fedora_$(rpm -E %fedora)/home:mowi12:sway-things.repo"
sudo dnf install sway-things
```

On Fedora Rawhide, use `Fedora_Rawhide` instead of `Fedora_$(rpm -E %fedora)`.

Both ask you to trust the repository's signing key on first use.

### Debian and Ubuntu

```sh
distribution=Debian_13 # or Debian_Unstable, xUbuntu_26.04
repo=https://download.opensuse.org/repositories/home:/mowi12:/sway-things/$distribution
sudo mkdir -p /etc/apt/keyrings
curl -fsSL "$repo/Release.key" | sudo tee /etc/apt/keyrings/sway-things.asc >/dev/null
printf 'Types: deb\nURIs: %s/\nSuites: /\nSigned-By: /etc/apt/keyrings/sway-things.asc\n' "$repo" |
  sudo tee /etc/apt/sources.list.d/sway-things.sources
sudo apt update
sudo apt install sway-things
```

### From source

You need Rust 1.85 or newer, the development files of GTK 4.18, gtk4-layer-shell and libpulse, gettext and
[just](https://just.systems/):

```sh
git clone https://github.com/mowi12/sway-things.git
cd sway-things
just build
sudo just install      # sudo just uninstall removes it again
```

Without `just`, run `scripts/build.sh` and `scripts/install.sh` (`--uninstall`) directly. `PREFIX` defaults to
`/usr/local`, and `DESTDIR` installs into a staging directory. Packages use `PREFIX=/usr` for both steps. fish only
finds the completions under `/usr/local` if your session's `XDG_DATA_DIRS` includes `/usr/local/share`.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). The developer documentation lives in the [wiki](wiki/Home.md).

## License

[GPL-3.0-or-later](LICENSE). Every file declares its copyright and license following [REUSE](https://reuse.software/).
