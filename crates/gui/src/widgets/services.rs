// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where the pages find the services of the system (BlueZ, NetworkManager, the sound server,
//! timedated, power-profiles-daemon and UPower, CUPS, SANE) and the version of GTK the app runs with. The window holds one
//! [`Services`] and hands it to the pages it builds, so no page reaches for the window.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use sway_things_core::registry::ConfigFile;

use super::{BluetoothBus, NetworkBus, PrintService, ScanService, SoundServer};

/// Where each service is.
#[derive(Debug, Clone, Default)]
pub struct Endpoints {
    /// Where the Bluetooth page finds BlueZ; the About section asks UPower there too.
    pub bluetooth: BluetoothBus,
    /// Where the Network page finds NetworkManager; the About section asks it there too.
    pub network: NetworkBus,
    /// Where the Sound page finds the sound server; the About section asks it there too.
    pub sound: SoundServer,
    /// Where Region & Time finds systemd-timedated.
    pub region: sway_things_core::region::Bus,
    /// Where Power & Battery finds power-profiles-daemon and UPower.
    pub power: sway_things_core::power::Bus,
    /// Where Printers & Scanners finds CUPS; the About section asks it there too.
    pub print: PrintService,
    /// Where Printers & Scanners finds SANE.
    pub scan: ScanService,
}

impl Endpoints {
    /// Every service off: for a window in tests, until one is pointed at a stand-in.
    pub fn off() -> Self {
        Self {
            bluetooth: BluetoothBus::Off,
            network: NetworkBus::Off,
            sound: SoundServer::Off,
            region: sway_things_core::region::Bus::Off,
            power: sway_things_core::power::Bus::Off,
            print: PrintService::Off,
            scan: ScanService::Off,
        }
    }
}

/// The endpoints the window's pages use, shared: a change (a test pointing a page at a stand-in)
/// takes effect when a page is built next.
#[derive(Debug, Clone, Default)]
pub struct Services(Rc<RefCell<Endpoints>>);

impl Services {
    /// The services at `endpoints`.
    pub fn new(endpoints: Endpoints) -> Self {
        Self(Rc::new(RefCell::new(endpoints)))
    }

    /// Where the services are now.
    pub fn endpoints(&self) -> Endpoints {
        self.0.borrow().clone()
    }

    /// Changes where they are.
    pub fn change(&self, change: impl FnOnce(&mut Endpoints)) {
        change(&mut self.0.borrow_mut());
    }
}

/// The version of GTK the app runs with, not the one it was built with.
pub fn gtk_version() -> String {
    format!(
        "{}.{}.{}",
        gtk::major_version(),
        gtk::minor_version(),
        gtk::micro_version()
    )
}

/// The window's action that shows the generated config; its parameter is the name of the file
/// to show, or empty for all of them.
pub const SHOW_GENERATED: &str = "show-generated";

/// The window's action that opens a page or a setting; its parameter is the link
/// ([`Link::parse`](sway_things_core::registry::Link::parse)).
pub const OPEN_LINK: &str = "open-link";

/// The window's action that asks whether to reload sway, and reloads it on yes.
pub const RELOAD_SWAY: &str = "reload-sway";

/// The window's action that shows the instructions for the include line while Sway Things is
/// read-only.
pub const SHOW_INSTRUCTIONS: &str = "show-instructions";

/// Asks the window of `widget` whether to reload sway, as the reload banner does.
pub fn confirm_reload(widget: &impl IsA<gtk::Widget>) {
    ask_window(widget, RELOAD_SWAY, None);
}

/// Asks the window of `widget` to show the instructions for the include line.
pub fn show_instructions(widget: &impl IsA<gtk::Widget>) {
    ask_window(widget, SHOW_INSTRUCTIONS, None);
}

/// Asks the window of `widget` to show the generated config: `file`, or all of them.
pub fn show_generated(widget: &impl IsA<gtk::Widget>, file: Option<ConfigFile>) {
    let name = file.map(ConfigFile::file_name).unwrap_or_default();
    ask_window(widget, SHOW_GENERATED, Some(&name.to_variant()));
}

/// Asks the window of `widget` to open `link`, a page or a setting.
pub fn open_link(widget: &impl IsA<gtk::Widget>, link: &str) {
    ask_window(widget, OPEN_LINK, Some(&link.to_variant()));
}

/// Activates the window's action `name` with `parameter`. A widget that isn't in a window yet has
/// no window to ask, and then there is nothing to show.
fn ask_window(widget: &impl IsA<gtk::Widget>, name: &str, parameter: Option<&gtk::glib::Variant>) {
    #[allow(
        clippy::let_underscore_must_use,
        reason = "only a widget that isn't in a window has nobody to ask, and then nothing is shown"
    )]
    let _ = widget.activate_action(&format!("win.{name}"), parameter);
}
