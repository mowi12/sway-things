# Architecture

> The facts about sway, SwayFX and the companion tools this design relies on, with their sources, are in the
> [Sway Reference](Sway-Reference.md).

This page is the overview: the crates and their modules, the layers of the core, the participants, version gating, the
security model and the platform floor. The topics have pages of their own:

| Page | What it covers |
| --- | --- |
| [Settings Registry](Settings-Registry.md) | Every setting defined once, and what derives from it |
| [State and Generated Files](State-and-Generated-Files.md) | The settings files, history, file watcher, results that may fail, and the generated files |
| [Applying Settings](Applying-Settings.md) | The data flow of a change, the safety net, apply modes, the typed sway command builders |
| [Reading Sway](Reading-Sway.md) | IPC, input devices, themes, XKB rules, the config parser, include detection, the editor |
| [Conflict Detection](Conflict-Detection.md) | Which lines of the user's config compete with a setting, and which one sway follows |
| [Outputs](Outputs.md) | Displays: the output list, display profiles with kanshi, workspace placement, mirroring, arranging |
| [Backends](Backends.md) | The services and tools besides sway, the planned backends |
| [Command Line](Command-Line.md) | The commands, the doctor, the hooks instead of a daemon |
| [UI Architecture](UI-Architecture.md) | The GTK app: rows and pages from the registry, the custom pages, the model, translations |
| [Testing](Testing.md) | Which tests exist and where they run |
| [Packaging](Packaging.md) | Tarball, RPM and Debian packages, OBS, the install script, the AUR |
| [Website](Website.md) | sway-things.org, built from the README |

## Overview

```mermaid
flowchart LR
    subgraph app[Sway Things]
        GUI["sway-things-gui<br/>(gtk4-rs)"]
        CLI["sway-things<br/>(CLI, hooks)"]
        subgraph core[crates/core]
            REG["Settings registry"]
            ST["State<br/>settings.toml + host overlay"]
            GEN["Generators"]
            PAR["Sway config parser<br/>+ conflict detection"]
            BE["Backends<br/>kanshi, BlueZ, NetworkManager, sound"]
        end
    end

    GUI --> core
    CLI --> core
    ST --> GEN
    GEN -->|"own files only"| FILES[("Generated files<br/>~/.config/sway/sway-things/*.conf<br/>~/.config/sway-things/...")]
    core -->|"IPC: run, get_*, subscribe"| SWAY["sway / SwayFX"]
    PAR -->|"read only"| USERCFG[("User's hand-written<br/>sway config")]
    BE -->|"D-Bus, polkit"| SYS["NetworkManager, BlueZ, timedated, localed"]
    BE -->|"PulseAudio protocol"| SOUND["pipewire-pulse or PulseAudio"]
    BE -->|"IPP over its socket"| CUPS["CUPS<br/>(cups-pk-helper, Avahi on D-Bus)"]
    BE -->|"reload signals / ctl tools"| TOOLS["kanshi"]
    SWAY -->|include| FILES
```

The core idea: **apply live over IPC, persist to our own state file, generate our own include files, and only ever read
the user's files.**

The diagram shows the main paths. Every other service and tool is reached the same way, over D-Bus or through files of
our own ([Backends](Backends.md), [Other tools](State-and-Generated-Files.md#other-tools)).

## Cargo workspace

| Crate | Binary | Depends on GTK | Responsibility |
| --- | --- | --- | --- |
| `crates/core` | – | no | Settings registry, state (load, merge, save, history), generators, sway config parser, conflict detection, IPC client, backends, typed sway command builders |
| `crates/cli` | `sway-things` | no | The command line: settings (`get`, `set`, `reset`), `open`, `doctor`, `show-generated`, the hooks the generated config runs, and the commands of the pages that need no window ([Command Line](Command-Line.md)) |
| `crates/gui` | `sway-things-gui` | yes | GTK4 application: shell, sidebar, search, rows built from the registry, custom pages |
| `crates/ui` | – (part of the app) | yes | The components of the app's own look, with their motion, colors and stylesheets, and the gallery that shows them (`just gallery`). It takes plain values and uses only the color math of the core |
| `crates/cli-docs` | – (dev only) | no | Writes the man pages and shell completions in `data/` from the clap definitions of the CLI and of the app's one argument |
| `crates/architecture` | – (dev only) | no | The architecture tests: parses the sources of `core`, `ui`, `cli` and `gui` and checks the [layers](#layers-of-the-core) and cycles of their module graph ([Testing](Testing.md#architecture-tests)) |

All crates share the package metadata and lints of the root `Cargo.toml`: edition 2024, MSRV 1.89, `unsafe_code`
forbidden, clippy pedantic, and no `unwrap`, `expect`, `panic!`, `todo!` or `dbg!` outside tests. The core also denies
`println!` and requires docs for its public API.

`crates/cli-docs` and `crates/architecture` are no default members (`default-members` in the root `Cargo.toml`): a plain
`cargo build` and the distro builds compile only the four shipped crates, never `clap_mangen`, `clap_complete`, `roff`
or `syn`. `--workspace` includes them, so their tests and clippy run with the others.

The CLI deliberately has no GTK dependency, so hooks that run at login or on hotplug start fast and stay small.
`sway-things` with no arguments, or `sway-things open [<link>]`, starts or activates the GUI.

### Module map

Each module starts with a doc comment that says what it is for; this map is where to start reading.

| Crate | Module | What it is |
| --- | --- | --- |
| core | `registry` | every setting, defined once ([Settings registry](Settings-Registry.md#settings-registry)) |
| core | `paths`, `state`, `ui_state`, `watch`, `atomic`, `best_effort` | where Sway Things keeps its files and the XDG directories of the session (`paths::Dirs`), the settings files, the window state, the file watcher, atomic writes, steps whose failure is noted for the caller instead of stopping the whole ([State](State-and-Generated-Files.md#state)) |
| core | `push`, `child`, `channel` | building a `String` with `push!`/`pushln!`, ending and reaping child processes, handing a value to a channel whose receiver may be gone ([Results that may fail](State-and-Generated-Files.md#results-that-may-fail)) |
| core | `shell`, `home` | quoting text and paths for the commands the app shows, which the user runs in a terminal; paths in the home folder with `~`, as they are shown and stored |
| core | `participant` | the seam between the features and what applies, generates and checks every setting: each feature that adds more than its registry lines is a participant ([Participants](#participants)) |
| core | `generate`, `manifest`, `command`, `version` | the generated sway files and the record of every generated file, the typed sway commands, version gating ([Generated files](State-and-Generated-Files.md#generated-files-and-the-file-rule), [command builders](Applying-Settings.md#sway-command-builders)) |
| core | `apply`, `view`, `live` | changing a setting end to end, what a row shows, and what a stateful part may use of the applier for one call with the changes that wait ([Applying Settings](Applying-Settings.md)) |
| core | `ipc`, `devices`, `sway_config`, `include`, `conflict`, `xkb`, `cursor`, `look`, `editor` | reading sway and the user's config ([Reading Sway](Reading-Sway.md), [Conflict Detection](Conflict-Detection.md)) |
| core | `sway_outputs`, `outputs` | the outputs as sway reports them; displays, kanshi, workspace placement, mirroring ([Outputs](Outputs.md)) |
| core | `bindings`, `swayosd` | every key binding of the config and of Sway Things, the bindings the Keyboard Shortcuts page writes, and how a change of them is sent; whether SwayOSD, which the media keys can show, is installed and its server runs ([Key bindings](Reading-Sway.md#key-bindings)) |
| core | `brightness`, `night_light`, `packages` | the backlights through logind, the external monitors through ddcutil, the night light's tools and their location from the time zone, and the install command of the distribution for a missing program ([Backends](Backends-Session-Tools.md#brightness-and-night-light)) |
| core | `helpers` | the catalog of every program Sway Things works with: what it is for, its package, the pages that use it and what starts it, which of them are installed, and which setting that is on lacks its program (`missing_for`). Helper Programs, System Details and the checkup read it; a test fails when a setting or a page needs a program that isn't in it |
| core | `capture` | screenshots, the clipboard history and screen recording: the keys of Screenshots & Clipboard, the tools they run, notifications ([Backends](Backends-Session-Tools.md#screenshots-clipboard-and-recording)) |
| core | `session` | what the commands, hooks and the app share in a sway session: `process` finds the processes Sway Things started in `/proc` again, `lock` keeps two of them from doing one thing at once ([Backends](Backends-Session-Tools.md#screenshots-clipboard-and-recording)) |
| core | `power` | the power profile through power-profiles-daemon and the computer's batteries with their charge limit through UPower ([Power](Backends-Services.md#power)); `power::idle`: swayidle started by its hook with the idle settings, and what swayidle runs (swaylock, the screens over IPC, logind's suspend on one power source); `power::lock_screen`: swaylock's config of the lock screen's look ([Idle and lock](Backends-Session-Tools.md#idle-and-lock)) |
| core | `bluetooth`, `network`, `sound`, `printers`, `scanners`, `region`, `notifications`, `gsettings`, `delegate`, `hook_program`, `dbus` | the services and tools besides sway (the notification daemons: [Notifications](Backends-Session-Tools.md#notifications); `bluetooth::battery`: whether Bluetooth devices charge, from UPower or the kernel), `scanners`: SANE's scanimage, what is missing for scanners, and a PDF writer; `region`: systemd-timedated, the time zones from tzdata, geoclue, the installed locales and systemd-localed; and the D-Bus helpers BlueZ, NetworkManager and the printers share ([Backends](Backends.md)) |
| core | `environment` | Sway Things' environment.d file, collected from the settings that declare variables, and whether the session read it; `syntax` reads and expands environment.d's syntax, `files` every environment.d file in systemd's order ([Environment](Backends-Desktop-Integration.md#environment)); `portals` checks the XDG desktop portals and makes Sway Things' portal configuration ([XDG desktop portals](Backends-Desktop-Integration.md#xdg-desktop-portals)) |
| core | `apps` | desktop entries, the installed apps, the apps with open windows (`apps::windows`, for the app picker), the terminal and launcher, the default apps, the autostart entries and their runners, and the files of other programs they need ([Apps and autostart](Backends-Desktop-Integration.md#apps-and-autostart)) |
| core | `wallpaper` | wallpapers set outside sway's `output … bg`, by an `exec` line of the user's config; the wallpaper keys are `registry::wallpaper` |
| core | `bar` | the bar: waybar's files, what starts and runs it, the import of the user's config, swaybar's lines ([Bar](Backends-Bar.md#bar)) |
| core | `doctor`, `system`, `os_release`, `systemd` | the checkup and the system details ([Doctor](Command-Line.md#doctor)), the distribution's os-release(5), asking the systemd user manager |
| core | `i18n`, `theme` | translations, colors and contrast, the palette of a picture (`theme::palette`) ([Internationalization](UI-Architecture.md#internationalization)) |
| cli | `lib`, `main`, `change`, `hook`, `capture`, `notify`, `light`, `idle`, `power`, `wallpaper`, `backup`, `displays`, `doctor`, `output`, `stream`, `prompt`, `spinner` | the arguments and `run`; get, set, reset and show-generated; the hooks; screenshot, record and clipboard; `notifications` and the hooks of the notification daemon; `brightness`, `night-light` and its hook; `hook idle` and what swayidle runs; `power-profile`; `hook wallpaper` and `wallpaper next`; `history`, `export` and `import`; the displays a command names; the doctor's report, `get`'s output, stdout and stderr that keep their first write error, the safety-net prompt, the spinner ([Command Line](Command-Line.md)) |
| ui | `motion`, `wait`, `tokens`, `style` | durations and the spring everything moves with; what a control shows between a click and the system's answer; the colors and sizes of a look; its stylesheet, above the user's `gtk.css` |
| ui | `Message`, `Unfold`, `Drain`, `Busy` | errors, warnings and notes that unfold from what they are about, with the parts that move in them ([UI Components](UI-Components.md#messages-that-unfold)) |
| ui | `Check`, `Segments`, `Meter` | a check box whose tick draws itself, two or three options with one highlight that glides between them, and a bar or ring with its value in it |
| ui | `Switch`, `WaitButton` | a switch and a button that show when the system is still working ([UI Components](UI-Components.md#controls-that-wait)) |
| ui | `Row`, `RowLayout`, `Group`, `Folding`, `PageHeader`, `Pinned`, `Empty`, `NotePlace` | what a page is made of: rows with their control, groups that unfold, the title, a head that stays in view, a page without content, the note with _Undo_ |
| ui | `Sidebar`, `Search`, `Scene`, `Pages`, `tabs`, `Swap`, `reveal`, `appear` | the way around the app and what moves on it: pages, tabs and texts that give way to the next one, scrolling to a row that was searched |
| ui | `Radio`, `Toggle`, `Slider`, `number`, `Field`, `choices`, `Checklist`, `SmallDesktop`, `KeyPicture`, `Password`, `Shortcut`, `ColorPicker`, `FontPicker`, `DatePicker`, `loupe`, `TurnButton`, `ask` | the other controls, the pickers and questions |
| ui | `Reorder`, `Room`, `Places`, `Shelf`, `tile` | what is dragged to another place, and pictures in rows |
| ui | `Glyph`, `Disc`, `Swatch`, `Ink`, `Code`, `tip` | icons that follow a state, numbers, samples and levels, the text of a file, tooltips |
| gui | `app`, `args`, `window`, `model`, `stalls` | the application, its argument, the main window, the settings behind it, the log of a blocked main context ([UI Architecture](UI-Architecture.md)) |
| gui | `widgets` | every building block and custom page, one module each |
| gui | `theme`, `style`, `icons`, `contrast`, `i18n`, `names`, `xkb`, `themes`, `apps`, `editor`, `cell`, `draw` | colors, the style sheet, bundled icons, the runtime contrast check, translations, how a text names a setting, the XKB names, the installed themes and apps (each read once at startup, off the main context), opening the editor, filling a widget's cells once in its constructor, ending a cairo drawing step |

### Layers of the core

Every top-level module of the core belongs to one layer. A module may use its own layer and the ones below it, never a
higher one, and no two top-level modules may depend on each other in a cycle; the architecture test enforces both
([Testing](Testing.md#architecture-tests)). The table is `CORE_LAYERS` in `crates/architecture/src/rules.rs`; a new
top-level module fails the test until it has a layer there and here.

| Layer | Core modules |
| --- | --- |
| 0 foundation | `i18n`, `atomic`, `shared`, `delegate`, `hook_program`, `dbus`, `systemd`, `version`, `watch`, `session`, `manifest`, `best_effort`, `push`, `child`, `channel`, `os_release`, `shell`, `home` |
| 1 sway | `command`, `sway_config`, `ipc` |
| 2 registry | `registry` |
| 3 state | `paths`, `state`, `include`, `ui_state`, `devices`, `gsettings`, `conflict`, `live`, `sway_outputs` |
| 4 features | `apps`, `bar`, `bindings`, `bluetooth`, `brightness`, `capture`, `cursor`, `editor`, `environment`, `helpers`, `look`, `network`, `night_light`, `notifications`, `outputs`, `packages`, `power`, `printers`, `region`, `scanners`, `sound`, `swayosd`, `system`, `theme`, `wallpaper`, `xkb` |
| 5 assembly | `participant`, `generate`, `view` |
| 6 use cases | `apply`, `doctor` |

A layer is assigned per top-level module, its submodules included. Features may use each other as long as no cycle
forms. `apply` and `generate` reach a feature only through the [participants](#participants); `doctor` checks the
features itself, and the architecture test wants a reason for each one it leaves out.

The front ends (`cli`, `gui`) don't use the sway layer or the participants, so what is sent to sway, read from it and
watched is decided in the core. Only the core holds a sway client: the applier, or a use case of the core that connects
by itself (the watches of the devices, outputs and reloads, the hooks of the displays, what a screenshot captures, the
notification click). The front ends reach the applier's session through its operations and those it lends
(`sessions_mut()`: the displays, the bar, the wallpaper, the keyboards, autostart), never through a client of their own.
They may use the values of the sway layer that talk to nothing and that pages show or the command line maps from (a
color, an input type, a display's mode, the types of a binding line, the user's config as read, the errors of values,
the compositor), listed in `FRONT_END_VALUES` in `crates/architecture/src/rules.rs` (`R3-front-ends`,
[Testing](Testing.md#architecture-tests)). A core function whose signature names any other item of the sway layer (a
`Client`, a `SwayCmd`, sway's IPC types) is no front-end API.

The UI library (`crates/ui`) uses nothing of the core but `theme` and `command::Color` (`R10-ui-library`), so a
component can be shown, tried and tested without a setting, a service or sway.

In `cli`, `ui` and `gui`, cycles are allowed only inside one top-level module, and in the GUI only inside one
`widgets::<x>`, one per page or building block (`widgets::apps::autostart` and `widgets::apps::dialogs` may use each
other; `widgets::keyboard` and `widgets::xkb_options`, or `window` and `widgets`, may not). A violation that can't be
repaired at once is listed, with its reason, in `crates/architecture/baseline.toml`, which is empty today.

## Participants

A feature that adds something beyond the registry's lines is a participant (`core::participant`), and `PARTICIPANTS`
lists them, in the order of their lines in each file. A participant adds lines to the generated files (pure, from the
stored settings, with `Line::plain`, `Line::rendered` and `Line::comment`); names the files of other programs it keeps
(`other_files`, kept like the generated files through `manifest::keep`) and what happens once one of them changed
(`when_written`); says whether a key is applied as a change of the bindings (`binds`); makes what its lines name exist
before they are written (`prepare`, the wallpaper's links); and says what follows a change in the running session
(`follow_ups`). Follow-ups are data (`FollowUp`: the clipboard history's watcher, the night light's tool, the timer of
the automatic style, swayidle, the lid's switch, the timers of the wallpaper collections, the names of the open
workspaces, the user manager reading environment.d again, the portals and the screen sharing restarting); only the
applier runs them, off its executor (`FollowUp::run`), and returns what they say (`Done`, a value the front ends may
use): `Applier::persist` the ones of the files it wrote, `Applier::after_change` the ones of a change. A new follow-up
is added in its participant only. So `generate` and `apply` don't name the features or the keys of their settings, and
the architecture test holds them to it (`R7-participants`), with the few uses it allows by name and reason (`apply`
works out a change of the bindings with `bindings::live`, on the whole table across the participants). The doctor does
name them, by design; a feature it doesn't look at has a reason in `NOT_CHECKED`. A participant also says when a change
it holds takes effect only at a reload (`waits_for_reload`: swaybar's font taken away).

A feature that keeps state between changes or does async work around persisting is a part of `participant::Sessions`
instead (the notification daemon, `notifications::Session`; the bar, `bar::Session`): the applier calls each part
through the same hooks and lends it a `live::Live` for the call ([Applying Settings](Applying-Settings.md)).

## Version and fork gating

- `GET_VERSION` tells sway from SwayFX and gives the version; SwayFX also reports the sway it is based on
  (`sway_original_version`). Minimum: **sway 1.10** (Debian 13 ships 1.10.1) and **SwayFX 0.5**. SwayFX bases: 0.5 →
  sway 1.10.1, 0.5.2/0.5.3 → 1.11, 0.6 → 1.12 (adds animations).
- Registry entries carry `min_sway(...)` / `swayfx_only()`, and every built command its minimum sway version (some
  values need a newer sway than their directive) and, for SwayFX directives, its minimum SwayFX version. Controls the
  running compositor doesn't support show as disabled with a reason, instead of disappearing.
- SwayFX settings go to `90-effects.conf`. While vanilla sway runs, the generator writes a comment per stored effect
  instead of the directive, so a vanilla sway config stays valid (sway rejects SwayFX directives).

## Security model

**Runs as the user. No privileged code, no daemon, no network** but the download of the wallpaper photos, which the user
starts ([Wallpaper photos](Backends-Desktop-Integration.md#wallpaper-photos)). These rules are the app's: the CLI, the
GUI and what they generate. A bar template that reaches the network is the user's script once added, run by Waybar,
never by Sway Things, and added only after a dialog says what it sends where
([rule 7](../CONTRIBUTING.md#engineering-rules-non-negotiable), [Templates](Backends-Bar.md#bar)). The install script
(`scripts/install-from-obs.sh`, served at sway-things.org/install) is distribution tooling outside them, as a package
manager is: run once by the user, it becomes root (directly, through `sudo` or `doas`) to add the repository and install
the package, and it downloads from the openSUSE Build Service. Its own row in the table says what protects it.

| Threat | Mitigation |
| --- | --- |
| Command injection via external strings (device names, **SSIDs**, **Bluetooth names**, **printer names, models and job titles**, **scanner device names and models**, file names, workspace names, window titles) | Typed sway command builders with escaping and quoting; processes started with argument arrays, never `sh -c`; the editor command is split into words without a shell and expands nothing; mako runs its `on-button-left` binding through its own `sh -c` with a fixed string of ours and the notification's numeric id only, and swaync runs our hooks as fixed commands with the notification in their environment, which the hooks only compare; xdg-desktop-portal-wlr runs its `chooser_cmd` through `sh -c`, so only fixed commands are written there and an output name is a plain word |
| Malicious or broken `settings.toml` from shared dotfiles | Schema validation; `exec`/`bindsym … exec` lines shown verbatim in _Generated Config_; generated sway config validated with `sway --validate` |
| Corrupting the user's config | We never write user files, except the one file the user picks in a Save dialog for something made in the app (a scan, the cheat sheet of the shortcuts), replaced only after the dialog asked and written next to it first; atomic writes; manifest hashes detect foreign edits to our files |
| A tampered or hostile download of the wallpaper photos | Only on a click after a dialog, or by `sway-things wallpaper download`; curl as an argument array with `--proto =https`, no redirects and a size limit; only the fixed source and the tag of the built-in index; paths of the index checked to be plain relative names of pictures; a file kept only if its SHA-256 matches the index, renamed into place in Sway Things' own folder |
| Locking the user out (no display, no keyboard) | Safety net with auto-revert; last-output and last-keyboard protection |
| Privilege escalation | Only existing polkit-guarded D-Bus services (timedated, localed, NetworkManager, BlueZ, power-profiles-daemon, cups-pk-helper) and CUPS's own authorization (its administrator group, checked through the socket's peer credentials); root-owned files such as `logind.conf` are **read-only**, with a copyable command |
| Hostile answers of CUPS or printers (IPP is binary, and printers and other users choose names, models, messages and job titles) | The IPP decoder has no `unsafe`, never panics, limits nesting and answer size, and is property-tested on arbitrary bytes; strings are cleaned of control characters and only ever set as label text; requests go only to this computer's CUPS, never to a printer |
| Hostile scanners, backends or scan files (names, models and announcements come from devices and the network; the image files from backends) | scanimage runs as an argument array, the device name one argument after `--device-name=`, a name with control characters left out; output and error output read no further than 1 MiB and 16 KiB; the PDF writer parses JPEG and PNM headers with every bound checked and never panics; scans go into a private directory (0700) and only the file the user picks in the file chooser is written, next to it and renamed into place |
| Exposing the computer without the user knowing (a shared printer, Bluetooth visibility, a listening service) | Nothing is exposed by default: what opens a port, shares something on the network or makes the computer or its data visible to others starts off, even where the service would turn it on by itself (CUPS shares a new queue while `DefaultShared` is on, so a printer is added with `printer-is-shared=false`), and only a switch the user turns on changes that, for that one thing |
| Parser exploits | `unsafe_code` forbidden in every crate, limits on what a config expands to, files read no further than 8 MiB and only if they are regular files, fuzzing (on every change and daily), never executes during parsing |
| A tampered install script or repository (the install script runs as root and downloads) | Served from the repository's own site over HTTPS; downloads over HTTPS only, with no fallback; the signing key's fingerprint is pinned in the script and checked before the key is trusted, computed without gpg from the key packet; a key file with a second key or a subkey is refused, since rpm and apt would trust every key in it; the package manager then checks every package against that key; everything runs from the script's last line, so a download cut off halfway runs nothing; `--dry-run` prints every command first |
| Supply chain | `cargo-deny` (advisories, licenses, sources), lockfile committed, vendored release tarballs, GitHub Actions pinned to commit SHAs with least-privilege permissions, CI tools and dprint plugins pinned with checksums |

## Platform floor

| Component | Minimum | Reason |
| --- | --- | --- |
| sway | 1.10 | Debian 13 (trixie) ships 1.10.1 |
| GTK | 4.18 | Debian 13 ships 4.18.6 |
| gtk4-layer-shell | 1.0 | Debian 13 ships 1.0.4; the crate (0.7, for gtk4 0.10) is used without the features of 1.3 |
| Rust (MSRV) | 1.89 | zbus 6 needs it. Raised only on demand, at most to the `rustc-web` of Debian 13 (currently 1.96) |
