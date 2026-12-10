// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! System details for bug reports: what Sway Things runs with, for the About section and
//! `sway-things doctor`.
//!
//! Only what helps sorting out a bug and can be read cheaply and reliably, in four groups:
//! software (the versions of Sway Things, the compositor, GTK, the distribution and the kernel),
//! services (NetworkManager, the sound server, UPower, which says whether Bluetooth devices
//! charge, CUPS, and whether cups-pk-helper is there), hardware (the graphics cards, the displays
//! and the input devices, without serial numbers; see [`hardware`]) and tools (whether the
//! programs the pages delegate to or run are installed, and how to install those that aren't). Not BlueZ (no version on D-Bus, and
//! `bluetoothd` lives in a different place per distribution) and not wlroots (neither sway's IPC
//! nor `sway --version` report it).

pub mod hardware;

use std::fs;
use std::path::{Path, PathBuf};

use crate::bluetooth::Bluez;
use crate::dbus::clean;
use crate::delegate::{self, Tool};
use crate::i18n::{Msg, Text};
use crate::ipc::Compositor;
use crate::msg;
use crate::network::NetworkManager;
use crate::os_release::{OS_RELEASE, field as os_release_field};
use crate::packages::{self, Manager};
use crate::printers::Cups;
use crate::sound::Sound;
use hardware::{Display, Gpu, InputDevice};

/// The version of GTK the app at `gui` was built with, as its `--version` says.
async fn app_gtk(gui: &Path) -> Option<String> {
    let output = async_process::Command::new(gui)
        .arg("--version")
        .stdin(async_process::Stdio::null())
        .stderr(async_process::Stdio::null())
        .output()
        .await
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    output
        .status
        .success()
        .then(|| gtk_from_app_version(&text))?
}

/// The version of Sway Things.
pub const SWAY_THINGS_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The kernel release, as `uname -r` prints it.
const KERNEL_RELEASE: &str = "/proc/sys/kernel/osrelease";

/// The tools the pages delegate to, then those the keys of Screenshots & Clipboard run, in the
/// order they are listed.
pub const TOOLS: [Tool; 13] = [
    delegate::NM_CONNECTION_EDITOR,
    delegate::BLUEMAN,
    delegate::PWVUCONTROL,
    delegate::PAVUCONTROL,
    delegate::SYSTEM_CONFIG_PRINTER,
    Tool { program: "grim" },
    Tool { program: "slurp" },
    Tool { program: "wl-copy" },
    Tool {
        program: "cliphist",
    },
    Tool { program: "swappy" },
    Tool { program: "satty" },
    Tool {
        program: "wf-recorder",
    },
    Tool {
        program: "wl-screenrec",
    },
];

/// Where D-Bus finds the system services it starts on demand, cups-pk-helper among them.
const SYSTEM_SERVICES: [&str; 2] = [
    "/usr/share/dbus-1/system-services",
    "/usr/local/share/dbus-1/system-services",
];

/// The heading of the details in `doctor`.
pub fn heading() -> Msg {
    msg!("System")
}

/// The system details. A `None` is a value that couldn't be found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Details {
    /// The running compositor, or without a session the installed one.
    pub compositor: Option<Compositor>,
    /// The version of GTK the app runs with.
    pub gtk: Option<String>,
    /// The distribution's `PRETTY_NAME`.
    pub distribution: Option<String>,
    /// NetworkManager's version; `None` while it isn't running.
    pub network_manager: Option<String>,
    /// The sound server's name with its version (`PulseAudio (on PipeWire 1.6.9)`); `None` while
    /// none runs.
    pub sound_server: Option<String>,
    /// UPower's version; `None` while it isn't running. Without it, whether Bluetooth devices
    /// charge comes from the kernel's power supplies, or isn't known.
    pub upower: Option<String>,
    /// CUPS's version (`2.4`); `None` while it isn't running.
    pub cups: Option<String>,
    /// Whether cups-pk-helper is installed, which makes printer changes for users CUPS doesn't
    /// let make them.
    pub cups_pk_helper: bool,
    /// The kernel release.
    pub kernel: Option<String>,
    /// The graphics cards.
    pub gpus: Vec<Gpu>,
    /// The displays of the running sway; `None` without a session.
    pub displays: Option<Vec<Display>>,
    /// The input devices of the running sway; `None` without a session.
    pub inputs: Option<Vec<InputDevice>>,
    /// Whether each of [`TOOLS`] is installed, in that order.
    pub tools: Vec<(Tool, bool)>,
    /// The package manager of the distribution, for the commands that install missing tools.
    pub manager: Option<Manager>,
}

/// A group of the details.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// Its heading.
    pub title: Msg,
    /// Its lines.
    pub lines: Vec<Line>,
}

/// A line of the details: a label and a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// What it is: a name like `Kernel`, or the name of a program or a device.
    pub label: Text,
    /// Its value.
    pub value: Value,
    /// For a tool: what the pages use it for.
    pub purpose: Option<Msg>,
    /// For a tool that isn't installed: the command that installs it on this distribution, if
    /// it packages the tool.
    pub install: Option<String>,
}

impl Line {
    fn new(label: impl Into<Text>, value: Value) -> Self {
        Self {
            label: label.into(),
            value,
            purpose: None,
            install: None,
        }
    }

    /// The value as the copied text shows it, with the install command after a missing tool.
    pub fn value_text(&self) -> Text {
        match &self.install {
            // TRANSLATORS: A missing tool in the system details, with the command that installs
            // it: "not installed (sudo zypper install swappy)".
            Some(command) => Text::new(msg!("{value} ({command})"))
                .text("value", self.value.text())
                .arg("command", command),
            None => self.value.text(),
        }
    }
}

/// What each tool of [`TOOLS`] is for.
pub fn purpose(tool: Tool) -> Msg {
    match tool.program {
        // TRANSLATORS: What a tool is for, in the system details.
        "nm-connection-editor" => msg!("Advanced network settings"),
        // TRANSLATORS: What a tool is for, in the system details.
        "blueman-manager" => msg!("Advanced Bluetooth settings"),
        // TRANSLATORS: What a tool is for, in the system details.
        "pwvucontrol" | "pavucontrol" => msg!("Advanced sound settings"),
        // TRANSLATORS: What a tool is for, in the system details.
        "system-config-printer" => msg!("Advanced printer settings"),
        // TRANSLATORS: What a tool is for, in the system details.
        "grim" => msg!("Takes screenshots"),
        // TRANSLATORS: What a tool is for, in the system details.
        "slurp" => msg!("Selects an area of the displays"),
        // TRANSLATORS: What a tool is for, in the system details.
        "wl-copy" => msg!("Copies to the clipboard"),
        // TRANSLATORS: What a tool is for, in the system details.
        "cliphist" => msg!("Keeps the clipboard history"),
        // TRANSLATORS: What a tool is for, in the system details.
        "swappy" | "satty" => msg!("Edits screenshots"),
        // TRANSLATORS: What a tool is for, in the system details.
        "wf-recorder" | "wl-screenrec" => msg!("Records the screen"),
        // TRANSLATORS: What a tool is for, in the system details, for one Sway Things doesn't
        // describe.
        _ => msg!("Used by a page"),
    }
}

/// What a line of the details shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// A version or a name.
    Text(String),
    /// A version or a name with words that are translated: `SwayFX 0.5 (based on sway 1.11)`.
    Translated(Text),
    /// It couldn't be found.
    Unknown,
    /// The service isn't running.
    NotRunning,
    /// The tool is installed.
    Installed,
    /// The tool isn't installed.
    NotInstalled,
    /// It is only known in a running sway session.
    NoSession,
    /// The running sway reports none.
    None,
}

impl Value {
    /// The value: the text, `unknown`, `not running`, `installed` or `not installed`.
    pub fn text(&self) -> Text {
        match self {
            Self::Text(text) => Text::data(text),
            Self::Translated(text) => text.clone(),
            // TRANSLATORS: A value of the system details: a version that couldn't be found.
            Self::Unknown => msg!("unknown").into(),
            // TRANSLATORS: A value of the system details: a service that isn't running.
            Self::NotRunning => msg!("not running").into(),
            // TRANSLATORS: A value of the system details: a tool that is installed.
            Self::Installed => msg!("installed").into(),
            // TRANSLATORS: A value of the system details: a tool that isn't installed.
            Self::NotInstalled => msg!("not installed").into(),
            // TRANSLATORS: A value of the system details: the displays or the input devices,
            // which only a running sway reports.
            Self::NoSession => msg!("no sway session").into(),
            // TRANSLATORS: A value of the system details: sway reports no displays or no input
            // devices.
            Self::None => msg!("none").into(),
        }
    }
}

impl Details {
    /// Details where nothing is known yet: what a page shows until they are read.
    pub fn unknown() -> Self {
        Self {
            compositor: None,
            gtk: None,
            distribution: None,
            network_manager: None,
            sound_server: None,
            upower: None,
            cups: None,
            cups_pk_helper: false,
            kernel: None,
            gpus: Vec::new(),
            displays: None,
            inputs: None,
            tools: TOOLS.iter().map(|tool| (*tool, false)).collect(),
            manager: None,
        }
    }

    /// The details for the user who runs Sway Things, with `compositor`: the version of GTK the
    /// app at `gui` reports (`--version`), the displays and input devices of the sway session
    /// (`$SWAYSOCK`), NetworkManager and UPower on the system bus, the sound server on its own
    /// connection and CUPS on its socket, each left out if it isn't there.
    pub async fn for_user(compositor: Option<Compositor>, gui: Option<&Path>) -> Self {
        let gtk = match gui {
            Some(gui) => app_gtk(gui).await,
            None => None,
        };
        let network_manager = NetworkManager::connect().await.ok();
        let sound = Sound::connect().ok();
        let bluez = Bluez::connect().await.ok();
        let cups = Cups::local().ok();
        let sway = std::env::var_os("SWAYSOCK")
            .filter(|socket| !socket.is_empty())
            .map(PathBuf::from);
        Self::read(
            compositor,
            sway.as_deref(),
            gtk,
            network_manager.as_ref(),
            sound.as_ref(),
            bluez.as_ref(),
            cups.as_ref(),
        )
        .await
    }

    /// Reads the details. `compositor` and `gtk` come from the caller, which knows them; the
    /// displays and input devices from the sway that listens on `sway`, none without one;
    /// NetworkManager is asked on `network_manager`'s bus, the sound server on the `sound`
    /// connection, UPower on `bluez`'s bus and CUPS through `cups`, if there are those.
    pub async fn read(
        compositor: Option<Compositor>,
        sway: Option<&Path>,
        gtk: Option<String>,
        network_manager: Option<&NetworkManager>,
        sound: Option<&Sound>,
        bluez: Option<&Bluez>,
        cups: Option<&Cups>,
    ) -> Self {
        let network_manager = match network_manager {
            Some(nm) => nm.version().await,
            None => None,
        };
        let sound_server = match sound {
            Some(sound) => sound.server().await.ok().map(|server| server.label()),
            None => None,
        };
        let upower = match bluez {
            Some(bluez) => bluez.upower_version().await,
            None => None,
        };
        let cups = match cups {
            Some(cups) => cups.version().await,
            None => None,
        };
        // Files, sysfs and `PATH`: on the blocking pool.
        let local = blocking::unblock(Local::read).await;
        let client = match sway {
            Some(socket) => crate::ipc::Client::connect_to(socket).await.ok(),
            None => None,
        };
        let (displays, inputs) = match client {
            Some(mut client) => (
                client
                    .outputs()
                    .await
                    .ok()
                    .map(|found| hardware::displays(&found)),
                client
                    .inputs()
                    .await
                    .ok()
                    .map(|found| hardware::input_devices(&found)),
            ),
            None => (None, None),
        };
        Self {
            compositor,
            gtk,
            distribution: local.distribution,
            network_manager,
            sound_server,
            upower,
            cups,
            cups_pk_helper: local.cups_pk_helper,
            kernel: local.kernel,
            gpus: local.gpus,
            displays,
            inputs,
            tools: local.tools,
            manager: local.manager,
        }
    }

    /// The groups of lines, in the order of the copied block: software, services, hardware and
    /// tools. Names of programs and devices are labels that stay as they are.
    pub fn groups(&self) -> Vec<Group> {
        let found = |value: Option<String>| value.map_or(Value::Unknown, Value::Text);
        let running = |value: Option<String>| value.map_or(Value::NotRunning, Value::Text);
        let software = vec![
            Line::new(
                Text::data("Sway Things"),
                Value::Text(SWAY_THINGS_VERSION.to_owned()),
            ),
            self.compositor_line(),
            Line::new(Text::data("GTK"), found(self.gtk.clone())),
            self.distribution_line(),
            // TRANSLATORS: A label of the system details: the version of the Linux kernel.
            Line::new(msg!("Kernel"), found(self.kernel.clone())),
        ];
        let services = vec![
            Line::new(
                Text::data("NetworkManager"),
                running(self.network_manager.clone()),
            ),
            Line::new(
                // TRANSLATORS: A label of the system details: PipeWire's or PulseAudio's server.
                msg!("Sound server"),
                running(self.sound_server.clone()),
            ),
            Line::new(Text::data("UPower"), running(self.upower.clone())),
            Line::new(Text::data("CUPS"), running(self.cups.clone())),
            Line::new(
                Text::data("cups-pk-helper"),
                if self.cups_pk_helper {
                    Value::Installed
                } else {
                    Value::NotInstalled
                },
            ),
        ];
        let hardware = self.hardware_lines();
        let tools = self.tool_lines();
        vec![
            Group {
                // TRANSLATORS: A group of the system details: versions of programs.
                title: msg!("Software"),
                lines: software,
            },
            Group {
                // TRANSLATORS: A group of the system details: services that run in the background.
                title: msg!("Services"),
                lines: services,
            },
            Group {
                // TRANSLATORS: A group of the system details.
                title: msg!("Hardware"),
                lines: hardware,
            },
            Group {
                // TRANSLATORS: A group of the system details: programs the pages use.
                title: msg!("Tools"),
                lines: tools,
            },
        ]
    }

    /// The lines of the hardware: the graphics cards, then the displays and the input devices
    /// of the running sway.
    fn hardware_lines(&self) -> Vec<Line> {
        let mut hardware = Vec::new();
        if self.gpus.is_empty() {
            hardware.push(Line::new(GRAPHICS, Value::Unknown));
        }
        for gpu in &self.gpus {
            hardware.push(Line::new(GRAPHICS, Value::Text(gpu.text())));
        }
        match &self.displays {
            // TRANSLATORS: A label of the system details: the displays sway reports.
            Some(displays) if displays.is_empty() => {
                hardware.push(Line::new(msg!("Displays"), Value::None));
            }
            Some(displays) => hardware.extend(displays.iter().map(|display| {
                Line::new(
                    Text::data(&display.connector),
                    Value::Translated(display.text()),
                )
            })),
            // TRANSLATORS: A label of the system details: the displays sway reports.
            None => hardware.push(Line::new(msg!("Displays"), Value::NoSession)),
        }
        match &self.inputs {
            // TRANSLATORS: A label of the system details: the input devices sway reports.
            Some(inputs) if inputs.is_empty() => {
                hardware.push(Line::new(msg!("Input devices"), Value::None));
            }
            Some(inputs) => {
                hardware.extend(inputs.iter().map(|input| {
                    Line::new(Text::data(&input.name), Value::Translated(input.text()))
                }));
            }
            // TRANSLATORS: A label of the system details: the input devices sway reports.
            None => hardware.push(Line::new(msg!("Input devices"), Value::NoSession)),
        }
        hardware
    }

    /// The lines of the tools: installed or not, with the command that installs a missing one.
    fn tool_lines(&self) -> Vec<Line> {
        self.tools
            .iter()
            .map(|(tool, installed)| {
                let install = (!installed)
                    .then_some(self.manager)
                    .flatten()
                    .and_then(|manager| {
                        packages::package(tool.program, manager)
                            .map(|package| manager.install_command(&[package]))
                    });
                Line {
                    label: Text::data(tool.program),
                    value: if *installed {
                        Value::Installed
                    } else {
                        Value::NotInstalled
                    },
                    purpose: Some(purpose(*tool)),
                    install,
                }
            })
            .collect()
    }

    /// The lines About shows on the page: Sway Things, the compositor, the distribution and
    /// the graphics card that drives the displays.
    pub fn key_lines(&self) -> Vec<Line> {
        vec![
            Line::new(
                Text::data("Sway Things"),
                Value::Text(SWAY_THINGS_VERSION.to_owned()),
            ),
            self.compositor_line(),
            self.distribution_line(),
            Line::new(
                GRAPHICS,
                hardware::primary(&self.gpus).map_or(Value::Unknown, |gpu| {
                    Value::Text(gpu.model.clone().unwrap_or_else(|| gpu.text()))
                }),
            ),
        ]
    }

    fn compositor_line(&self) -> Line {
        Line::new(
            // TRANSLATORS: A label of the system details: the running or installed sway.
            msg!("Compositor"),
            self.compositor.map_or(Value::Unknown, |compositor| {
                Value::Translated(compositor.text())
            }),
        )
    }

    fn distribution_line(&self) -> Line {
        Line::new(
            // TRANSLATORS: A label of the system details: the Linux distribution.
            msg!("Distribution"),
            self.distribution
                .clone()
                .map_or(Value::Unknown, Value::Text),
        )
    }

    /// The plain-text block to paste into a bug report: each group's heading, then a
    /// `Label: value` line each, indented. In English, for the maintainers who read the report.
    pub fn text(&self) -> String {
        let mut text = String::new();
        for group in self.groups() {
            text.push_str(group.title.msgid());
            text.push('\n');
            for line in group.lines {
                text.push_str("  ");
                text.push_str(&line.label.english());
                text.push_str(": ");
                text.push_str(&line.value_text().english());
                text.push('\n');
            }
        }
        text
    }
}

/// The label of a graphics card.
// TRANSLATORS: A label of the system details: a graphics card.
const GRAPHICS: Msg = msg!("Graphics");

/// What [`Details::read`] reads from files, sysfs and `PATH`.
struct Local {
    distribution: Option<String>,
    kernel: Option<String>,
    cups_pk_helper: bool,
    gpus: Vec<Gpu>,
    tools: Vec<(Tool, bool)>,
    manager: Option<Manager>,
}

impl Local {
    /// # Blocking
    ///
    /// Reads os-release, the kernel release, sysfs and `pci.ids`, and looks in `PATH`.
    fn read() -> Self {
        Self {
            distribution: distribution(&OS_RELEASE.map(Path::new)),
            kernel: kernel(Path::new(KERNEL_RELEASE)),
            cups_pk_helper: SYSTEM_SERVICES.iter().any(|dir| {
                Path::new(dir)
                    .join("org.opensuse.CupsPkHelper.Mechanism.service")
                    .exists()
            }),
            gpus: hardware::gpus(Path::new(hardware::DRM), &hardware::PCI_IDS.map(Path::new)),
            tools: TOOLS
                .iter()
                .map(|tool| (*tool, tool.find().is_some()))
                .collect(),
            manager: Manager::detect(),
        }
    }
}

/// The `PRETTY_NAME` of the first of `files` that can be read, or its `NAME`.
fn distribution(files: &[&Path]) -> Option<String> {
    let text = files
        .iter()
        .find_map(|file| fs::read_to_string(file).ok())?;
    let field = |name: &str| os_release_field(&text, name).filter(|value| !value.is_empty());
    field("PRETTY_NAME").or_else(|| field("NAME"))
}

/// The kernel release in `file`.
fn kernel(file: &Path) -> Option<String> {
    let release = clean(&fs::read_to_string(file).ok()?);
    (!release.is_empty()).then_some(release)
}

/// The GTK version in the output of `sway-things-gui --version`: the line `GTK <version>`.
pub fn gtk_from_app_version(output: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let version = clean(line.strip_prefix("GTK ")?);
        let valid = !version.is_empty() && version.chars().all(|c| c.is_ascii_digit() || c == '.');
        valid.then_some(version)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::version::{SwayFxVersion, SwayVersion};

    fn details() -> Details {
        Details {
            compositor: Some(Compositor::SwayFx {
                version: SwayFxVersion::new(0, 5, 3),
                base: SwayVersion::new(1, 10, 1),
            }),
            gtk: Some("4.18.6".to_owned()),
            distribution: Some("openSUSE Tumbleweed".to_owned()),
            network_manager: Some("1.52.0".to_owned()),
            sound_server: Some("PulseAudio (on PipeWire 1.6.9)".to_owned()),
            upower: Some("1.91.5".to_owned()),
            cups: Some("2.4".to_owned()),
            cups_pk_helper: true,
            kernel: Some("6.17.7-1-default".to_owned()),
            gpus: vec![Gpu {
                vendor: Some("Advanced Micro Devices, Inc. [AMD/ATI]".to_owned()),
                model: Some("Krackan [Radeon 840M / 860M Graphics]".to_owned()),
                ids: Some("1002:1114".to_owned()),
                driver: Some("amdgpu".to_owned()),
                drives_displays: true,
            }],
            displays: Some(vec![Display {
                connector: "eDP-1".to_owned(),
                name: "BOE 0x0BCA".to_owned(),
                mode: Some("2880×1800 @ 120 Hz".to_owned()),
                scale: Some("1.75".to_owned()),
                active: true,
            }]),
            inputs: Some(vec![InputDevice {
                name: "Logitech G502 X LS".to_owned(),
                kinds: vec!["pointer".to_owned(), "keyboard".to_owned()],
                ids: "046d:409f".to_owned(),
            }]),
            tools: vec![
                (delegate::NM_CONNECTION_EDITOR, true),
                (delegate::BLUEMAN, false),
                (delegate::PWVUCONTROL, false),
            ],
            manager: Some(Manager::Zypper),
        }
    }

    #[test]
    fn the_block_lists_every_line_in_order() {
        assert_eq!(
            details().text(),
            format!(
                "Software\n  \
                 Sway Things: {SWAY_THINGS_VERSION}\n  \
                 Compositor: SwayFX 0.5.3 (based on sway 1.10.1)\n  \
                 GTK: 4.18.6\n  \
                 Distribution: openSUSE Tumbleweed\n  \
                 Kernel: 6.17.7-1-default\n\
                 Services\n  \
                 NetworkManager: 1.52.0\n  \
                 Sound server: PulseAudio (on PipeWire 1.6.9)\n  \
                 UPower: 1.91.5\n  \
                 CUPS: 2.4\n  \
                 cups-pk-helper: installed\n\
                 Hardware\n  \
                 Graphics: Krackan [Radeon 840M / 860M Graphics] (amdgpu, 1002:1114)\n  \
                 eDP-1: BOE 0x0BCA, 2880×1800 @ 120 Hz, scale 1.75\n  \
                 Logitech G502 X LS: pointer, keyboard · 046d:409f\n\
                 Tools\n  \
                 nm-connection-editor: installed\n  \
                 blueman-manager: not installed (sudo zypper install blueman)\n  \
                 pwvucontrol: not installed\n"
            )
        );
        let key: Vec<String> = details()
            .key_lines()
            .iter()
            .map(|line| line.value.text().english())
            .collect();
        assert_eq!(
            key,
            [
                SWAY_THINGS_VERSION,
                "SwayFX 0.5.3 (based on sway 1.10.1)",
                "openSUSE Tumbleweed",
                "Krackan [Radeon 840M / 860M Graphics]",
            ]
        );
    }

    #[test]
    fn missing_values_are_named() {
        let details = Details {
            compositor: None,
            gtk: None,
            distribution: None,
            network_manager: None,
            sound_server: None,
            upower: None,
            cups: None,
            cups_pk_helper: false,
            kernel: None,
            gpus: Vec::new(),
            displays: None,
            inputs: None,
            manager: None,
            ..details()
        };
        assert_eq!(
            details.text(),
            format!(
                "Software\n  \
                 Sway Things: {SWAY_THINGS_VERSION}\n  \
                 Compositor: unknown\n  \
                 GTK: unknown\n  \
                 Distribution: unknown\n  \
                 Kernel: unknown\n\
                 Services\n  \
                 NetworkManager: not running\n  \
                 Sound server: not running\n  \
                 UPower: not running\n  \
                 CUPS: not running\n  \
                 cups-pk-helper: not installed\n\
                 Hardware\n  \
                 Graphics: unknown\n  \
                 Displays: no sway session\n  \
                 Input devices: no sway session\n\
                 Tools\n  \
                 nm-connection-editor: installed\n  \
                 blueman-manager: not installed\n  \
                 pwvucontrol: not installed\n"
            )
        );
    }

    #[test]
    fn the_distribution_comes_from_the_first_os_release() {
        let dir = tempfile::tempdir().unwrap();
        let etc = dir.path().join("os-release");
        let lib = dir.path().join("lib-os-release");
        let missing = dir.path().join("missing");
        fs::write(
            &lib,
            "NAME=Debian\nPRETTY_NAME=\"Debian GNU/Linux 13 (trixie)\"\n",
        )
        .unwrap();
        assert_eq!(
            distribution(&[&missing, &lib]).as_deref(),
            Some("Debian GNU/Linux 13 (trixie)")
        );
        fs::write(&etc, "NAME=\"Arch Linux\"\nPRETTY_NAME=\"\"\n").unwrap();
        assert_eq!(distribution(&[&etc, &lib]).as_deref(), Some("Arch Linux"));
        assert_eq!(distribution(&[&missing]), None);
    }

    #[test]
    fn the_kernel_release_is_trimmed() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("osrelease");
        fs::write(&file, "6.17.7-1-default\n").unwrap();
        assert_eq!(kernel(&file).as_deref(), Some("6.17.7-1-default"));
        fs::write(&file, "\n").unwrap();
        assert_eq!(kernel(&file), None);
        assert_eq!(kernel(&dir.path().join("missing")), None);
    }

    #[test]
    fn the_gtk_version_is_read_from_the_app() {
        assert_eq!(
            gtk_from_app_version("sway-things-gui 0.2.0\nGTK 4.18.6\n").as_deref(),
            Some("4.18.6")
        );
        assert_eq!(gtk_from_app_version("sway-things-gui 0.2.0\n"), None);
        assert_eq!(gtk_from_app_version("GTK 4.18; rm -rf\n"), None);
    }
}
