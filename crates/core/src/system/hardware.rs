// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The hardware in the system details: the graphics cards from sysfs, named through hwdata's
//! `pci.ids` where it is installed, and the displays and input devices the running sway reports.
//!
//! No serial numbers: the details are meant to be pasted into public bug reports.

use std::fs;
use std::path::Path;

use crate::i18n::{Msg, Text};
use crate::ipc::types::{Input, Output};
use crate::msg;

/// Where the kernel lists the graphics cards and their connectors.
pub const DRM: &str = "/sys/class/drm";

/// Where hwdata's list of PCI ids is installed: Fedora, openSUSE and Arch, then Debian and
/// Ubuntu, then older layouts. The first that exists is read.
pub const PCI_IDS: [&str; 3] = [
    "/usr/share/hwdata/pci.ids",
    "/usr/share/misc/pci.ids",
    "/usr/share/pci.ids",
];

/// A graphics card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gpu {
    /// The vendor's name from `pci.ids`.
    pub vendor: Option<String>,
    /// The model's name from `pci.ids`.
    pub model: Option<String>,
    /// The PCI vendor and device ids, `1002:1114`; `None` for a card that isn't on PCI.
    pub ids: Option<String>,
    /// The kernel driver, `amdgpu`.
    pub driver: Option<String>,
    /// Whether a display is connected to one of its connectors.
    pub drives_displays: bool,
}

impl Gpu {
    /// What the card is, in a line: the model, else the ids, else the driver, with the driver
    /// and the ids after a model.
    pub fn text(&self) -> String {
        let extra: Vec<&str> = [self.driver.as_deref(), self.ids.as_deref()]
            .into_iter()
            .flatten()
            .collect();
        match &self.model {
            Some(model) if extra.is_empty() => model.clone(),
            Some(model) => format!("{model} ({})", extra.join(", ")),
            None if extra.is_empty() => "?".to_owned(),
            None => extra.join(", "),
        }
    }
}

/// The graphics cards under `drm`, in the order of their numbers, named from the first of
/// `pci_ids` that can be read.
///
/// # Blocking
///
/// Reads sysfs and `pci.ids`.
pub fn gpus(drm: &Path, pci_ids: &[&Path]) -> Vec<Gpu> {
    let Ok(entries) = fs::read_dir(drm) else {
        return Vec::new();
    };
    let names: Vec<String> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    let mut cards: Vec<(u32, &str)> = names
        .iter()
        .filter_map(|name| {
            let number = name.strip_prefix("card")?.parse().ok()?;
            Some((number, name.as_str()))
        })
        .collect();
    cards.sort_unstable();
    let ids_text = pci_ids
        .iter()
        .find_map(|file| fs::read_to_string(file).ok());
    cards
        .into_iter()
        .map(|(_, card)| {
            let device = drm.join(card).join("device");
            let id = |file: &str| {
                let text = fs::read_to_string(device.join(file)).ok()?;
                let id = text.trim().trim_start_matches("0x").to_ascii_lowercase();
                (id.len() == 4 && id.chars().all(|c| c.is_ascii_hexdigit())).then_some(id)
            };
            let (vendor_id, device_id) = (id("vendor"), id("device"));
            let (vendor, model) = match (&ids_text, &vendor_id, &device_id) {
                (Some(text), Some(vendor), Some(device)) => pci_names(text, vendor, device),
                _ => (None, None),
            };
            let driver = fs::read_link(device.join("driver")).ok().and_then(|link| {
                link.file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            });
            let prefix = format!("{card}-");
            let drives_displays = names.iter().any(|name| {
                name.starts_with(&prefix)
                    && fs::read_to_string(drm.join(name).join("status"))
                        .is_ok_and(|status| status.trim() == "connected")
            });
            Gpu {
                vendor,
                model,
                ids: vendor_id.zip(device_id).map(|(v, d)| format!("{v}:{d}")),
                driver,
                drives_displays,
            }
        })
        .collect()
}

/// The vendor's and the device's names in the `pci.ids` text `text`: a vendor line starts with
/// its id, its devices follow on lines that start with a tab and their id.
fn pci_names(text: &str, vendor: &str, device: &str) -> (Option<String>, Option<String>) {
    let mut vendor_name = None;
    for line in text.lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('\t') {
            if vendor_name.is_none() || rest.starts_with('\t') {
                continue;
            }
            if let Some(name) = rest.strip_prefix(device).and_then(name_after_id) {
                return (vendor_name, Some(name));
            }
        } else if vendor_name.is_some() {
            // The next vendor: the device isn't listed.
            break;
        } else if let Some(name) = line.strip_prefix(vendor).and_then(name_after_id) {
            vendor_name = Some(name);
        }
    }
    (vendor_name, None)
}

/// The name after an id in a line of `pci.ids`: separated by two spaces.
fn name_after_id(rest: &str) -> Option<String> {
    let name = rest.strip_prefix("  ")?.trim();
    (!name.is_empty()).then(|| crate::dbus::clean(name))
}

/// The card shown in a line of its own: the one that drives the displays, else the first.
pub fn primary(gpus: &[Gpu]) -> Option<&Gpu> {
    gpus.iter()
        .find(|gpu| gpu.drives_displays)
        .or_else(|| gpus.first())
}

/// A display, as sway reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Display {
    /// The connector, `eDP-1`.
    pub connector: String,
    /// The make and the model.
    pub name: String,
    /// The mode, `2880×1800 @ 60.001 Hz`, while it is on.
    pub mode: Option<String>,
    /// The scale, `1.75`, while it is on.
    pub scale: Option<String>,
    /// Whether it is on.
    pub active: bool,
}

impl Display {
    /// The display sway reports as `output`, without its serial number.
    pub fn of(output: &Output) -> Self {
        let name = [output.make.trim(), output.model.trim()]
            .into_iter()
            .filter(|part| !part.is_empty() && *part != "Unknown")
            .collect::<Vec<_>>()
            .join(" ");
        let mode = output.current_mode.filter(|_| output.active).map(|mode| {
            format!(
                "{}×{} @ {} Hz",
                mode.width,
                mode.height,
                hertz(mode.refresh)
            )
        });
        let scale = output.scale.filter(|_| output.active).map(|scale| {
            let text = format!("{scale:.3}");
            text.trim_end_matches('0').trim_end_matches('.').to_owned()
        });
        Self {
            connector: crate::dbus::clean(&output.name),
            name: crate::dbus::clean(&name),
            mode,
            scale,
            active: output.active,
        }
    }

    /// What the display is and how it runs, in a line: `Dell U2723QE, 3840×2160 @ 60 Hz,
    /// scale 1.5`, or `…, off`.
    pub fn text(&self) -> Text {
        let mut parts = vec![if self.name.is_empty() {
            "?".to_owned()
        } else {
            self.name.clone()
        }];
        parts.extend(self.mode.clone());
        let line = parts.join(", ");
        match (&self.scale, self.active) {
            // TRANSLATORS: A display in the system details: "Dell U2723QE, 3840×2160 @ 60 Hz,
            // scale 1.5".
            (Some(scale), true) => Text::new(msg!("{display}, scale {scale}"))
                .arg("display", line)
                .arg("scale", scale),
            (None, true) => Text::data(line),
            // TRANSLATORS: A display in the system details that is turned off.
            (_, false) => Text::new(msg!("{display}, off")).arg("display", line),
        }
    }
}

/// `millihertz` in hertz, with up to three decimals: `60001` → `60.001`, `60000` → `60`.
fn hertz(millihertz: i32) -> String {
    let whole = millihertz / 1000;
    let rest = (millihertz % 1000).abs();
    if rest == 0 {
        whole.to_string()
    } else {
        format!("{whole}.{rest:03}")
            .trim_end_matches('0')
            .to_owned()
    }
}

/// An input device: what sway reports for it, merged where one device shows up as several
/// (a mouse with keys, a touchpad that is also a mouse).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputDevice {
    /// Its name.
    pub name: String,
    /// What it is, in sway's words (`keyboard`, `pointer`, `touchpad`, `tablet_tool`,
    /// `tablet_pad`, `touch`), each once.
    pub kinds: Vec<String>,
    /// The USB or Bluetooth vendor and product ids, `046d:409f`.
    pub ids: String,
}

impl InputDevice {
    /// What the device is and its ids, in a line: `Pointer, keyboard · 046d:409f`.
    pub fn text(&self) -> Text {
        let kinds = Text::join(
            self.kinds.iter().map(|kind| Text::from(kind_name(kind))),
            ", ",
        );
        // TRANSLATORS: An input device in the system details: what it is, then its vendor
        // and product ids, "pointer, keyboard · 046d:409f".
        Text::new(msg!("{kinds} · {ids}"))
            .text("kinds", kinds)
            .arg("ids", &self.ids)
    }
}

/// The name of the kind of input device `kind`, as sway calls it.
fn kind_name(kind: &str) -> Msg {
    match kind {
        // TRANSLATORS: A kind of input device in the system details.
        "keyboard" => msg!("keyboard"),
        // TRANSLATORS: A kind of input device in the system details: a mouse or a trackpoint.
        "pointer" => msg!("pointer"),
        // TRANSLATORS: A kind of input device in the system details.
        "touchpad" => msg!("touchpad"),
        // TRANSLATORS: A kind of input device in the system details: a drawing tablet's pen.
        "tablet_tool" => msg!("tablet"),
        // TRANSLATORS: A kind of input device in the system details: the buttons of a tablet.
        "tablet_pad" => msg!("tablet pad"),
        // TRANSLATORS: A kind of input device in the system details: a touch screen.
        "touch" => msg!("touch screen"),
        // TRANSLATORS: A kind of input device in the system details that Sway Things doesn't know.
        _ => msg!("other"),
    }
}

/// The ends of names that one device's parts add to its name: "ELAN06BB:00 04F3:3327 Touchpad"
/// and "… Mouse" are one touchpad.
const PART_NAMES: [&str; 5] = [
    " mouse",
    " touchpad",
    " keyboard",
    " consumer control",
    " system control",
];

/// The input devices among `inputs` that a bug report may need: no switches (lid, tablet mode),
/// no devices without a vendor id (the ACPI buttons, the video bus), and one entry per device.
pub fn input_devices(inputs: &[Input]) -> Vec<InputDevice> {
    let mut devices: Vec<(i32, i32, String, InputDevice)> = Vec::new();
    for input in inputs {
        let (Some(vendor), Some(product)) = (input.vendor, input.product) else {
            continue;
        };
        if input.input_type == "switch" || vendor == 0 {
            continue;
        }
        let name = crate::dbus::clean(&input.name);
        let lower = name.to_lowercase();
        let base = PART_NAMES
            .iter()
            .find_map(|part| lower.strip_suffix(part))
            .unwrap_or(&lower)
            .to_owned();
        let kind = input.input_type.clone();
        match devices
            .iter_mut()
            .find(|(v, p, b, _)| *v == vendor && *p == product && *b == base)
        {
            Some((_, _, _, device)) => {
                if !device.kinds.contains(&kind) {
                    device.kinds.push(kind);
                }
            }
            None => devices.push((
                vendor,
                product,
                base,
                InputDevice {
                    name,
                    kinds: vec![kind],
                    ids: format!("{:04x}:{:04x}", vendor & 0xffff, product & 0xffff),
                },
            )),
        }
    }
    devices
        .into_iter()
        .map(|(_, _, _, device)| device)
        .collect()
}

/// The displays among `outputs`, the real ones: without those that aren't for the desktop
/// (VR headsets).
pub fn displays(outputs: &[Output]) -> Vec<Display> {
    outputs
        .iter()
        .filter(|output| !output.non_desktop)
        .map(Display::of)
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    const PCI_IDS_TEXT: &str = "# comment\n\
        1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\
        \t1114  Krackan [Radeon 840M / 860M Graphics]\n\
        \t\t17aa 50c5  ThinkPad\n\
        10de  NVIDIA Corporation\n\
        \t2860  AD106M [GeForce RTX 4070 Max-Q / Mobile]\n";

    fn card(drm: &Path, name: &str, ids: Option<(&str, &str)>, driver: &str) {
        let device = drm.join(name).join("device");
        fs::create_dir_all(&device).unwrap();
        if let Some((vendor, product)) = ids {
            fs::write(device.join("vendor"), format!("0x{vendor}\n")).unwrap();
            fs::write(device.join("device"), format!("0x{product}\n")).unwrap();
        }
        let target = drm.join("drivers").join(driver);
        fs::create_dir_all(&target).unwrap();
        std::os::unix::fs::symlink(&target, device.join("driver")).unwrap();
    }

    fn connector(drm: &Path, name: &str, status: &str) {
        fs::create_dir_all(drm.join(name)).unwrap();
        fs::write(drm.join(name).join("status"), format!("{status}\n")).unwrap();
    }

    #[test]
    fn graphics_cards_are_named_from_pci_ids() {
        let dir = tempfile::tempdir().unwrap();
        let drm = dir.path().join("drm");
        card(&drm, "card1", Some(("1002", "1114")), "amdgpu");
        card(&drm, "card2", Some(("10de", "2860")), "nvidia");
        card(&drm, "card0", None, "simple-framebuffer");
        connector(&drm, "card1-eDP-1", "connected");
        connector(&drm, "card2-DP-1", "disconnected");
        fs::create_dir_all(drm.join("renderD128")).unwrap();
        let ids = dir.path().join("pci.ids");
        fs::write(&ids, PCI_IDS_TEXT).unwrap();
        let missing = dir.path().join("missing");

        let found = gpus(&drm, &[&missing, &ids]);
        assert_eq!(found.len(), 3);
        assert_eq!(found[0].text(), "simple-framebuffer");
        assert_eq!(
            found[1].text(),
            "Krackan [Radeon 840M / 860M Graphics] (amdgpu, 1002:1114)"
        );
        assert_eq!(
            found[1].vendor.as_deref(),
            Some("Advanced Micro Devices, Inc. [AMD/ATI]")
        );
        assert_eq!(
            found[2].model.as_deref(),
            Some("AD106M [GeForce RTX 4070 Max-Q / Mobile]")
        );
        assert_eq!(primary(&found), Some(&found[1]));

        // Without pci.ids, the ids stand in for the name.
        let unnamed = gpus(&drm, &[&missing]);
        assert_eq!(unnamed[1].text(), "amdgpu, 1002:1114");
        assert_eq!(gpus(&missing, &[&ids]), Vec::<Gpu>::new());
    }

    #[test]
    fn an_unknown_device_has_its_vendor_but_no_model() {
        assert_eq!(
            pci_names(PCI_IDS_TEXT, "1002", "ffff"),
            (
                Some("Advanced Micro Devices, Inc. [AMD/ATI]".to_owned()),
                None
            )
        );
        assert_eq!(pci_names(PCI_IDS_TEXT, "abcd", "1114"), (None, None));
    }

    fn output(name: &str, make: &str, active: bool) -> Output {
        serde_json::from_value(serde_json::json!({
            "id": 1, "name": name, "make": make, "model": "U2723QE", "serial": "SECRET123",
            "active": active, "dpms": true, "power": true, "primary": false,
            "scale": 1.5, "subpixel_hinting": "rgb", "transform": "normal",
            "current_workspace": "1", "modes": [],
            "current_mode": {"width": 3840, "height": 2160, "refresh": 59997},
            "rect": {"x": 0, "y": 0, "width": 2560, "height": 1440},
            "focus": [], "focused": false
        }))
        .unwrap()
    }

    #[test]
    fn displays_leave_out_the_serial() {
        let on = Display::of(&output("DP-3", "Dell Inc.", true));
        assert_eq!(on.connector, "DP-3");
        assert_eq!(
            on.text().english(),
            "Dell Inc. U2723QE, 3840×2160 @ 59.997 Hz, scale 1.5"
        );
        assert!(!on.text().english().contains("SECRET"));
        let off = Display::of(&output("HDMI-A-1", "Unknown", false));
        assert_eq!(off.text().english(), "U2723QE, off");
        assert_eq!(hertz(60000), "60");
        assert_eq!(hertz(60001), "60.001");
        assert_eq!(hertz(59940), "59.94");
    }

    fn input(name: &str, kind: &str, vendor: i32, product: i32) -> Input {
        serde_json::from_value(serde_json::json!({
            "identifier": format!("{vendor}:{product}:{}", name.replace(' ', "_")),
            "name": name, "type": kind, "vendor": vendor, "product": product,
            "xkb_layout_names": [], "scroll_factor": 1.0
        }))
        .unwrap()
    }

    #[test]
    fn input_devices_are_merged_and_buttons_left_out() {
        let found = input_devices(&[
            input("Logitech G502 X LS", "pointer", 1133, 16543),
            input("Logitech G502 X LS", "keyboard", 1133, 16543),
            input("ELAN06BB:00 04F3:3327 Touchpad", "touchpad", 1267, 13095),
            input("ELAN06BB:00 04F3:3327 Mouse", "pointer", 1267, 13095),
            input("AT Translated Set 2 keyboard", "keyboard", 1, 1),
            input("gpio-keys", "keyboard", 1, 1),
            input("Sleep Button", "keyboard", 0, 3),
            input("Video Bus", "keyboard", 0, 6),
            input("Lid Switch", "switch", 0, 5),
        ]);
        let lines: Vec<(String, String)> = found
            .iter()
            .map(|device| (device.name.clone(), device.text().english()))
            .collect();
        assert_eq!(
            lines,
            [
                (
                    "Logitech G502 X LS".to_owned(),
                    "pointer, keyboard · 046d:409f".to_owned()
                ),
                (
                    "ELAN06BB:00 04F3:3327 Touchpad".to_owned(),
                    "touchpad, pointer · 04f3:3327".to_owned()
                ),
                (
                    "AT Translated Set 2 keyboard".to_owned(),
                    "keyboard · 0001:0001".to_owned()
                ),
                ("gpio-keys".to_owned(), "keyboard · 0001:0001".to_owned()),
            ]
        );
    }
}
