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
  <a href="#requirements">
    <img src="https://img.shields.io/badge/sway-1.10%2B-2fb5a8" alt="Needs sway 1.10 or newer">
  </a>
  <a href="#requirements">
    <img src="https://img.shields.io/badge/SwayFX-0.5%2B-2fb5a8" alt="Also runs on SwayFX 0.5 or newer">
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
  <a href="https://github.com/mowi12/sway-things/discussions">
    <img src="https://img.shields.io/badge/discussions-ask%20a%20question-2fb5a8" alt="Ask a question in Discussions">
  </a>
</p>

# Sway Things

A settings app for the [sway](https://swaywm.org) Wayland compositor and the tools around it.

Sway Things gives sway what you know from a desktop settings app:

- a searchable sidebar of pages
- controls that apply instantly
- a safety net for risky changes

It doesn't pull in a desktop environment, and it leaves your hand-written config alone.

> **Status: 0.15.0.** Every page below is released. Before 1.0, settings and the command line may still change. The
> [changelog](CHANGELOG.md) lists what each release brought.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="website/src/assets/screenshots/displays--dark.png">
    <img
      src="website/src/assets/screenshots/displays--light.png"
      alt="The Displays page of Sway Things, with three displays arranged by drag and drop"
    >
  </picture>
</p>

## Why

Sway is configured entirely through text files. That's great, until you want to:

- try a different pointer speed
- find the XKB option that turns Caps Lock into Escape
- arrange three monitors

Today's graphical tools each cover one area, or come as an all-in-one shell that rewrites your config.

Sway Things covers it all in one window:

- sway itself
- its usual companion tools: kanshi, waybar, swayidle, swaylock, notification daemons, …
- the everyday system basics: sound, Bluetooth, Wi-Fi, power

## Principles

- **Your config stays yours.** Sway Things never edits a file it didn't create. It writes its own include files, and you
  add one `include` line to your sway config yourself. The app shows you the line.
- **Instant, with a safety net.** Changes apply live. Risky ones, like a new display mode, turning off an output or a
  keyboard layout, revert after 15 seconds unless you press _Keep_.
- **Transparent.** See every file the app generates and which of your own config lines conflict with a setting. Reset
  any setting to its default.
- **Made for sway.** Built for sway and SwayFX, not ported from another desktop. It is light or dark like your other
  apps, and its accent color is your sway focus color.
- **No root, no daemon.** It runs as your user. System changes go through polkit. Nothing keeps running in the
  background.
- **Shareable.** One settings file for your dotfiles, with optional per-machine overrides.

## Features

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="website/src/assets/screenshots/mouse-touchpad--dark.png">
    <img
      src="website/src/assets/screenshots/mouse-touchpad--light.png"
      width="49%"
      alt="The Mouse & Touchpad page, with the pointer speed and scrolling"
    >
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="website/src/assets/screenshots/network--dark.png">
    <img
      src="website/src/assets/screenshots/network--light.png"
      width="49%"
      alt="The Network page, with known and nearby Wi-Fi networks"
    >
  </picture>
</p>

### Devices

- **Mouse & Touchpad:** speed, scrolling, tap to click, per-device settings, a test area
- **Keyboard:** layouts, Caps Lock and other XKB options, key repeat
- **Cursor & Tablet:** cursor theme and size, mapping a tablet or touchscreen to a display
- **Sound:** output and input devices, volume per app, device profiles

### Connections

- **Network:** Wi-Fi, eduroam and other 802.1X networks, wired connections, WireGuard, OpenConnect and OpenVPN
- **Bluetooth:** finding, pairing and connecting devices
- **Printers & Scanners:** driverless printers in a click, ink and the print queue, scans into images or PDF

### Screens

- **Displays:** drag-and-drop arrangement, resolution, scale, mirroring, profiles with kanshi
- **Workspaces:** names and icons, placement on displays, a map of the workspaces
- **Wallpaper:** an image, a color or a collection that takes turns, for all displays or one, and the Sway Things photos
  to download
- **Brightness & Night Light:** screen, monitor and keyboard brightness, a night light

### Appearance

- **Windows:** focus colors with presets like Catppuccin or Nord, gaps, borders, SwayFX blur, shadows and rounded
  corners
- **Apps Look & Feel:** light or dark style, also by the time of day, GTK theme, icons, fonts, the look of Qt apps
- **Bar:** waybar or swaybar, items from a picker, a preview over your wallpaper, templates

### Desktop

- **Window Behavior:** focus follows the mouse, floating windows, popups during fullscreen
- **Keyboard Shortcuts:** every binding in one searchable list, conflicts, touchpad gestures, a cheat sheet to print
- **Notifications:** Do Not Disturb, the look and behavior of mako and swaync, swaync's panel with its buttons
- **Apps & Autostart:** terminal and launcher, default apps, what starts at login
- **Screenshots & Clipboard:** screenshot keys, clipboard history, screen recording

### System

- **Power & Battery:** power profile, charge limit, what the lid and the power button do
- **Lock Screen:** locking, screens off and suspend after a while, the lock screen's look
- **Region & Time:** time zone, automatic time, language and formats
- **Accessibility:** high contrast, animations, the way to a larger cursor and larger text
- **Environment:** environment variables, the XDG portal check, screen sharing
- **Helper Programs:** which programs Sway Things works with, and how to install the missing ones
- **About & Maintenance:** system details, the generated config, export and import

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

- sway 1.10 or newer, or SwayFX 0.5 or newer
- GTK 4.18 or newer

Everything else depends on the page. A page whose tools are missing tells you how to install them.

### Devices

- **Bluetooth:** BlueZ. Optional: UPower to show whether a device charges, blueman.
- **Network:** NetworkManager, and openconnect for OpenConnect VPNs. Optional: nm-connection-editor.
- **Sound:** PipeWire with pipewire-pulse, or PulseAudio. Optional: pwvucontrol or pavucontrol.
- **Printers & Scanners:** CUPS, Avahi and cups-pk-helper. Scanning needs SANE's scanimage, with sane-airscan for
  driverless scanners and ipp-usb for those on USB. Optional: system-config-printer.

### Displays and the bar

- **Displays:** kanshi remembers each combination of displays, and wl-mirror mirrors a display. Both are optional.
- **Wallpaper:** swaybg, through sway. Optional: webp-pixbuf-loader for WebP pictures, curl to download the Sway Things
  photos.
- **Brightness & Night Light:** systemd-logind, ddcutil for external monitors, wlsunset or gammastep. All optional.
- **Bar:** waybar or swaybar. The Claude Code and Codex templates need curl and jq. All optional.

### Desktop tools, all optional

- **Screenshots & Clipboard:** grim and slurp, wl-clipboard, cliphist for the history, swappy or satty to edit,
  wf-recorder or wl-screenrec to record.
- **Keyboard Shortcuts:** SwayOSD for its on-screen display.
- **Notifications:** mako, swaync or dunst.
- **Apps Look & Feel:** qt5ct, qt6ct or Kvantum for the look of Qt apps.
- **Apps & Autostart:** dex, where nothing else starts the XDG autostart entries.

### System services, all optional

- **Region & Time:** systemd-timedated and systemd-localed, geoclue for the automatic time zone.
- **Power & Battery:** power-profiles-daemon or tuned-ppd, UPower for the batteries, systemd-logind for the lid and the
  power button, swayidle and swaylock to lock and turn off after a while.
- **Environment:** checks xdg-desktop-portal-wlr and xdg-desktop-portal-gtk.

## Installation

Packages come from the [openSUSE Build Service](https://build.opensuse.org) project `home:mowi12:sway-things`:

- openSUSE Tumbleweed (x86_64 and aarch64) and Slowroll (x86_64)
- Fedora, Debian 13, Ubuntu 26.04 and 26.10 (x86_64 and aarch64)
- Arch Linux (x86_64)
- Fedora Rawhide and Debian unstable, on a best-effort basis. Their packages may lag behind.
- Distributions built on these, such as Linux Mint, Pop!_OS, EndeavourOS, Manjaro or Nobara, get the packages of their
  base.

### One command

On any of these distributions, one command does it all:

- It finds your distribution.
- It adds the repository and its signing key, after checking the key's fingerprint.
- It installs the package, and asks first if it would install sway along with it.

`--dry-run` only prints what it would do. `--uninstall` removes it all again. Piped, that's `sh -s -- --dry-run`.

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

### openSUSE

```sh
repo=https://download.opensuse.org/repositories/home:/mowi12:/sway-things
sudo zypper addrepo --refresh --gpgcheck-strict "$repo/openSUSE_Tumbleweed/" home_mowi12_sway-things
sudo zypper install sway-things
```

On aarch64, use `openSUSE_Factory_ARM` instead of `openSUSE_Tumbleweed`. On Slowroll, use `openSUSE_Slowroll`.

### Fedora

```sh
repo=https://download.opensuse.org/repositories/home:/mowi12:/sway-things
repo=$repo/Fedora_$(rpm -E %fedora)
key=/etc/pki/rpm-gpg/RPM-GPG-KEY-sway-things
curl -fsSL "$repo/repodata/repomd.xml.key" | sudo tee "$key" >/dev/null
sudo dnf config-manager addrepo --id=home_mowi12_sway-things --set=baseurl="$repo/" --set=gpgcheck=1 \
  --set=gpgkey="file://$key"
sudo dnf install sway-things
```

On Fedora Rawhide, use `Fedora_Rawhide` instead of `Fedora_$(rpm -E %fedora)`.

Both ask you to trust the repository's signing key on first use. Its fingerprint is
`CB6F 077B 87FA C932 145E E009 6C2A 5AE8 E919 FAB8`.

### Debian and Ubuntu

```sh
distribution=Debian_13 # or Debian_Unstable, xUbuntu_26.04, xUbuntu_26.10
repo=https://download.opensuse.org/repositories/home:/mowi12:/sway-things/$distribution
sudo mkdir -p /etc/apt/keyrings
curl -fsSL "$repo/Release.key" | sudo tee /etc/apt/keyrings/sway-things.asc >/dev/null
printf 'Types: deb\nURIs: %s/\nSuites: /\nSigned-By: /etc/apt/keyrings/sway-things.asc\n' "$repo" |
  sudo tee /etc/apt/sources.list.d/sway-things.sources
sudo apt update
sudo apt install sway-things
```

### Arch Linux

```sh
repo=https://download.opensuse.org/repositories/home:/mowi12:/sway-things/Arch_Extra/x86_64
curl -fsSLO "$repo/home_mowi12_sway-things_Arch_Extra.key"
sudo pacman-key --add home_mowi12_sway-things_Arch_Extra.key
sudo pacman-key --lsign-key CB6F077B87FAC932145EE0096C2A5AE8E919FAB8
printf '[home_mowi12_sway-things_Arch_Extra]\nServer = %s\n' "$repo" | sudo tee /etc/pacman.d/sway-things.conf
echo 'Include = /etc/pacman.d/sway-things.conf' | sudo tee -a /etc/pacman.conf
sudo pacman -Syu sway-things
```

- `--lsign-key` trusts the key only if its fingerprint is the one above.
- To build it yourself instead, download the PKGBUILD of the latest release and run `makepkg -si`:
  `curl -fsSLO https://github.com/mowi12/sway-things/releases/latest/download/PKGBUILD && makepkg -si`. For a new
  release, run it again.
- `packaging/aur/sway-things-git/` in this repository builds the latest commit of `main` the same way.
- To switch between the packages, first remove the installed one with its debug package, such as
  `sudo pacman -R sway-things sway-things-debug`.
- An AUR package follows.

### From source

The build needs Rust 1.89 or newer, a C compiler, pkg-config, the development files of GTK 4.18, gtk4-layer-shell,
libpulse and libxkbcommon, gettext, [just](https://just.systems/) and git. Install them with the line of your
distribution:

```sh
# openSUSE Tumbleweed and Slowroll
sudo zypper install cargo gcc pkgconf gtk4-devel gtk4-layer-shell-devel libpulse-devel \
  libxkbcommon-devel gettext-tools just git
# Fedora
sudo dnf install cargo gcc pkgconf-pkg-config gtk4-devel gtk4-layer-shell-devel pulseaudio-libs-devel \
  libxkbcommon-devel gettext just git
# Debian 13
sudo apt install cargo-web gcc pkgconf libgtk-4-dev libgtk4-layer-shell-dev libpulse-dev libxkbcommon-dev gettext just git
# Ubuntu 26.04 and 26.10
sudo apt install cargo gcc pkgconf libgtk-4-dev libgtk4-layer-shell-dev libpulse-dev libxkbcommon-dev gettext just git
# Arch Linux
sudo pacman -S --needed rust gcc pkgconf gtk4 gtk4-layer-shell libpulse libxkbcommon gettext just git
```

Then build and install it:

```sh
git clone https://github.com/mowi12/sway-things.git
cd sway-things
just build
sudo just install      # sudo just uninstall removes it again
```

- Without `just`, run `scripts/build.sh` and `scripts/install.sh`. `--uninstall` removes it again.
- `PREFIX` defaults to `/usr/local`. Packages use `PREFIX=/usr` for both steps.
- `DESTDIR` installs into a staging directory.
- fish finds the completions under `/usr/local` only if your session's `XDG_DATA_DIRS` includes `/usr/local/share`.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). The developer documentation lives in the [wiki](wiki/Home.md).

Questions go to [Discussions](https://github.com/mowi12/sway-things/discussions/categories/q-a). Bugs and feature
requests go to [issues](https://github.com/mowi12/sway-things/issues/new/choose). Sway Things is a volunteer project.
Answers to issues and questions are best effort.

## License

[GPL-3.0-or-later](LICENSE). Every file declares its copyright and license following [REUSE](https://reuse.software/).
