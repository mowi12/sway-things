# Sway Things Developer Wiki

**Sway Things** is a settings app for the sway Wayland compositor and its companion tools: a searchable sidebar of
pages, instant apply with a safety net, and a strict promise never to edit files it didn't create. Written in Rust with
GTK4. Linux only. Supports sway ≥ 1.10 and SwayFX ≥ 0.5.

This wiki is for developers, human and AI. The user-facing overview is the [README](../README.md) and the website
[sway-things.org](https://sway-things.org).

> The source of these pages is the `wiki/` folder in the repository. CI publishes it to the GitHub wiki. Edit the files
> in the repo, never on github.com.

## Pages

| Page | What it covers |
| --- | --- |
| [Vision & Scope](Vision-and-Scope.md) | Problem, target users, goals, non-goals, prior art |
| [Architecture](Architecture.md) | Overview: crates and modules, layers, participants, version gating, security model; links to the topic pages below |
| ↳ [Settings Registry](Settings-Registry.md) | Every setting defined once, and what derives from it |
| ↳ [State and Generated Files](State-and-Generated-Files.md) | Settings files, history, file watcher, results that may fail, generated files |
| ↳ [Applying Settings](Applying-Settings.md) | Data flow of a change, safety net, apply modes, typed sway command builders |
| ↳ [Reading Sway](Reading-Sway.md) | IPC, input devices, themes, XKB rules, config parser, include detection, key bindings |
| ↳ [Conflict Detection](Conflict-Detection.md) | which lines of the user's config compete with a setting, and which one sway follows |
| ↳ [Outputs](Outputs.md) | Displays, kanshi profiles, workspace placement, mirroring |
| ↳ [Backends](Backends.md) | The services and tools besides sway, the planned backend trait |
| ↳↳ [Services](Backends-Services.md) | BlueZ, NetworkManager, the sound server, SANE, timedated and localed, power |
| ↳↳ [Printers](Backends-Printers.md) | CUPS, cups-pk-helper and Avahi |
| ↳↳ [Session tools](Backends-Session-Tools.md) | Screenshots, clipboard and recording, idle and lock, brightness and night light, notifications |
| ↳↳ [Bar](Backends-Bar.md) | waybar and swaybar |
| ↳↳ [Desktop integration](Backends-Desktop-Integration.md) | GSettings, wallpaper collections, apps and autostart, environment, portals |
| ↳ [Command Line](Command-Line.md) | Commands, doctor, hooks |
| ↳ [UI Architecture](UI-Architecture.md) | The GTK app and translations |
| ↳↳ [Custom Pages](UI-Custom-Pages.md) | The pages with more than rows: their widgets and what they read |
| ↳↳ [UI Components](UI-Components.md) | The foundations, shared components and construction kits of the GUI |
| ↳↳ [Component Gallery](UI-Gallery.md) | Every component in every state, and the way of a new one onto a page |
| ↳ [Testing](Testing.md) | Which tests exist and where they run; unit, golden files, architecture, fuzzing, install |
| ↳↳ [Integration Tests](Integration-Tests.md) | Against a real sway and SwayFX and the stand-ins, in containers |
| ↳↳ [GUI Tests](GUI-Tests.md) | The window on a display: contrast, keyboard, rows, stalls |
| ↳ [Packaging](Packaging.md) | Tarball, packages, OBS, install script, AUR |
| ↳ [Website](Website.md) | sway-things.org |
| [Sway Reference](Sway-Reference.md) | Verified facts about sway, SwayFX and the distributions, with sources |
| ↳ [Session tools](Sway-Reference-Session-Tools.md) | kanshi, waybar, mako and the other companion tools, screenshots, idle and lock, brightness |
| ↳ [Services](Sway-Reference-Services.md) | BlueZ, NetworkManager, CUPS, SANE, power, logind, timedated, localed |
| ↳ [Desktop integration](Sway-Reference-Desktop-Integration.md) | Apps and autostart, environment, portals |
| [UX Concept](UX-Concept.md) | Window layout, rows, navigation, search, apply model, indicators, first run, theming |
| ↳ [Writing](UX-Writing.md) | Voice, sentences, length, punctuation, capitalization and terms of the app's texts |
| ↳ [Devices](UX-Devices.md) | Input devices, Sound |
| ↳ [Connections](UX-Connections.md) | Bluetooth, Network, Printers & Scanners |
| ↳ [Screens](UX-Screens.md) | Displays, Workspaces, Brightness & Night Light |
| ↳ [Appearance](UX-Appearance.md) | Windows, Bar |
| ↳ [Desktop](UX-Desktop.md) | Keyboard Shortcuts, Apps & Autostart, Screenshots & Clipboard, Notifications |
| ↳ [System](UX-System.md) | Power & Battery, Lock Screen, Region & Time, Environment |
| [Branding](Branding.md) | The logo, its files, colors, typeface and rules |
| [Roadmap](Roadmap.md) | How work continues, v1.0 criteria |
| [Releasing](Releasing.md) | The release steps and the dry run |
| [Feature Catalog](Feature-Catalog.md) | The complete feature scope, per page, unordered, with the status of every item |

## Status

Sway Things is released and packaged on the openSUSE Build Service. The pages it contains are listed under
[Features](../README.md#features) in the README, the current version and the changes per release in the
[changelog](../CHANGELOG.md), and how work continues in the [Roadmap](Roadmap.md).
