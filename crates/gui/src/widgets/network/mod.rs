// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Network page: Wi-Fi with its networks, the wired devices and the VPNs, live from
//! NetworkManager.
//!
//! The page reads a new snapshot whenever NetworkManager reports a change, at most every
//! [`THROTTLE`], and updates its rows in place. By default it asks for a scan every
//! [`SCAN_EVERY`] while it is on screen and Wi-Fi is on; with the preference set to manual, only
//! for one with _Search_, which shows only then. A search stops once the page leaves the screen, Wi-Fi goes off or another
//! adapter is chosen. While it is on screen, and until a connection it started has
//! finished, our secret agent is registered, so a wrong or changed password brings up a dialog.
//!
//! SSIDs and connection names are untrusted and only ever set as plain label text.

mod actions;
mod add_vpn;
pub(crate) mod dialogs;
mod enterprise;
mod form;
mod plugin_vpn;
mod prompts;
mod rows;
mod scan;
mod text;
mod wireguard;

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use sway_things_core::delegate;
use sway_things_core::network::{
    ActiveConnection, AgentEvent, Connection, Device, Error, Network, NetworkManager, SavedNetwork,
    Snapshot,
};
use sway_things_ui::message::Placement;
use sway_things_ui::{Glyph, Switch, WaitButton};

use super::{placeholder, search_button};
use crate::i18n::{Rich, msg, tr, tr_rich, trf};
use crate::style;
use crate::widgets::list::{heading, hint, labels_in, list_row, passive, section, style_heading};
use crate::widgets::live::{follow_changes, follow_screen};
use crate::widgets::message;
use crate::widgets::problem::Problem;
use crate::widgets::rows::plain_row;
use crate::widgets::system_switch::SystemSwitch;

/// How long to collect a burst of changes before reading the snapshot again.
const THROTTLE: Duration = Duration::from_millis(200);
/// How often to ask for a scan while the page is on screen, as GNOME Settings does.
const SCAN_EVERY: u32 = 15;
/// How often to look whether the scan asked for with _Search_ is done.
const SCAN_POLL: Duration = Duration::from_millis(500);
/// How long a search asked for with _Search_ waits at most for the new list.
const SCAN_TIMEOUT: Duration = Duration::from_secs(15);
/// The key of the hidden network's connection, which has no row.
const HIDDEN: &str = "hidden";

/// Where the page finds NetworkManager; with `Off` it shows it as unavailable (windows in tests that
/// don't need it).
pub type Bus = sway_things_core::dbus::Endpoint;

/// What a row stands for, found again by its key in the latest snapshot.
#[allow(
    clippy::large_enum_variant,
    reason = "made for one action at a time and never stored"
)]
enum Target {
    /// A Wi-Fi network the selected device sees.
    Network(Network, Device),
    /// A saved Wi-Fi network that isn't around.
    Away(SavedNetwork),
    /// A wired device.
    Wired(Device),
    /// A VPN or WireGuard connection, and its active connection while it is on.
    Vpn(Connection, Option<ActiveConnection>),
}

/// What runs on a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Work {
    Connect,
    Disconnect,
    Forget,
    Remove,
}

impl Work {
    /// What the row says meanwhile.
    fn text(self) -> &'static str {
        tr(match self {
            Self::Connect => msg!("Connecting…"),
            Self::Disconnect => msg!("Disconnecting…"),
            Self::Forget => msg!("Forgetting…"),
            Self::Remove => msg!("Removing…"),
        })
    }
}

/// The widgets of a row, kept across refreshes so focus and state stay. A row uses its button or
/// its switch, not both.
#[derive(Debug, Clone)]
struct NetRow {
    row: gtk::ListBoxRow,
    /// How strong a Wi-Fi is, on the tile in front of the name.
    signal: Glyph,
    tile: gtk::Box,
    name: gtk::Label,
    status: gtk::Label,
    button: WaitButton,
    switch: SystemSwitch,
    /// What went wrong with the row, below its line.
    problem: Problem,
    menu: gtk::MenuButton,
    details: gtk::Button,
    edit: gtk::Button,
    /// _Forget Sign-In_, on a VPN that remembers its user name or password.
    forget_sign_in: gtk::Button,
    forget: gtk::Button,
}

mod imp {
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::rc::Rc;

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use sway_things_core::network::{NetworkManager, Snapshot};

    use sway_things_ui::{Busy, Row};

    use super::{NetRow, SystemSwitch, Work};
    use crate::widgets::dialog::Opened;
    use crate::widgets::live::{Reader, Works};
    use crate::widgets::problem::Problem;
    use sway_things_core::network::Keep;

    #[derive(Default)]
    pub struct NetworkPage {
        /// Set while the page looks for the kinds of VPN to offer.
        pub choosing_vpn: Cell<bool>,
        /// The only child: holds the placeholder and the controls.
        pub content: gtk::Box,
        /// Shown instead of the controls while there is nothing to show.
        pub missing: gtk::Box,
        /// The sections.
        pub controls: gtk::Box,
        /// The note about a captive portal.
        pub portal: sway_things_ui::Message,
        pub portal_open: gtk::Button,
        /// What went wrong with the page as a whole.
        pub error: gtk::Label,
        /// The Wi-Fi section: the adapter drop-down and the switch.
        pub wifi: gtk::ListBox,
        /// Shown instead of the Wi-Fi section without a Wi-Fi adapter.
        pub wifi_hint: gtk::Label,
        /// The adapter drop-down's row, shown with two or more adapters.
        pub adapter_row: gtk::ListBoxRow,
        pub adapters: gtk::DropDown,
        pub adapter_names: gtk::StringList,
        pub power: SystemSwitch,
        pub power_row: Row,
        /// Shown instead of the known and other networks while Wi-Fi is off.
        pub off: gtk::Box,
        /// Whether `off` shows a hardware block; `None` while it is empty.
        pub off_shown: Cell<Option<bool>>,
        pub known_heading: gtk::Label,
        pub known: gtk::ListBox,
        pub known_hint: gtk::Label,
        pub others_heading: gtk::Box,
        pub searching: gtk::Box,
        pub searching_label: gtk::Label,
        /// _Search_, or _Stop_ while a scan asked for with it runs.
        pub search: sway_things_ui::TurnButton,
        /// Whether the page asks for scans only after _Search_.
        pub manual: Cell<bool>,
        /// The scan asked for with _Search_, until NetworkManager has the new list.
        pub requested: RefCell<Option<glib::JoinHandle<()>>>,
        pub busy: Busy,
        pub others: gtk::ListBox,
        /// The last row of the other networks.
        pub hidden_row: gtk::ListBoxRow,
        /// The ring of the hidden network's row while it connects, its line, and what went wrong.
        pub hidden_busy: sway_things_ui::Busy,
        pub hidden_line: gtk::Label,
        pub hidden_problem: Problem,
        pub others_hint: gtk::Label,
        pub wired_heading: gtk::Label,
        pub wired: gtk::ListBox,
        pub vpn_heading: gtk::Label,
        pub vpns: gtk::ListBox,
        /// The last row of the VPNs.
        pub add_vpn_row: gtk::ListBoxRow,
        /// The "Advanced…" button for the page header, if nm-connection-editor is installed.
        pub advanced: RefCell<Option<gtk::Button>>,
        /// Whether nm-connection-editor is installed.
        pub editor: Cell<bool>,

        pub nm: RefCell<Option<NetworkManager>>,
        /// What the page shows.
        pub snapshot: RefCell<Option<Snapshot>>,
        /// Who owns NetworkManager's name: when it changes, NetworkManager restarted.
        pub owner: RefCell<Option<String>>,
        /// The path of the Wi-Fi device the page shows.
        pub selected: RefCell<Option<String>>,
        /// The rows by key.
        pub(super) rows: RefCell<HashMap<String, NetRow>>,
        /// What runs on which row (its key).
        pub(super) running: Works<Work>,
        /// The device each connection the page started runs on.
        pub(super) connecting: RefCell<HashMap<String, String>>,
        /// Reads NetworkManager, one read at a time.
        pub(super) reader: Rc<Reader>,
        /// The open dialog of the secret agent, and the connection it is about.
        pub prompt: RefCell<Option<(String, Opened)>>,
        /// What becomes of the sign-in of each VPN (by path) once it is up.
        pub(super) keep: RefCell<HashMap<String, Keep>>,
        /// Where the agent looks for the VPN plugins instead, set by tests.
        pub vpn_plugins: RefCell<Option<Vec<PathBuf>>>,
        /// The openconnect the agent runs instead, set by tests.
        pub openconnect: RefCell<Option<PathBuf>>,
        /// The nmcli an import runs instead, set by tests.
        pub nmcli: RefCell<Option<PathBuf>>,
        /// The open dialog of the page itself (a password, a hidden network, details).
        pub dialog: RefCell<Option<gtk::Window>>,
        /// Whether our agent is registered (or on its way).
        pub agent: Cell<bool>,
        /// How many connections the page started are still on their way.
        pub pending: Cell<u32>,
        /// The scans while the page is on screen.
        pub scan: RefCell<Option<glib::SourceId>>,
        /// Follow NetworkManager and the agent for as long as the page lives.
        pub tasks: RefCell<Vec<glib::JoinHandle<()>>>,
        /// Whether the adapter drop-down is being filled (its signal isn't a choice then).
        pub filling: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for NetworkPage {
        const NAME: &'static str = "StNetworkPage";
        type Type = super::NetworkPage;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-network");
            klass.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for NetworkPage {
        fn constructed(&self) {
            self.parent_constructed();
            self.content.set_parent(&*self.obj());
            self.obj().build();
        }

        fn dispose(&self) {
            for task in self.tasks.take() {
                task.abort();
            }
            if let Some(scan) = self.scan.take() {
                scan.remove();
            }
            if let Some(search) = self.requested.take() {
                search.abort();
            }
            if let Some((_, dialog)) = self.prompt.take() {
                dialog.close();
            }
            if let Some(dialog) = self.dialog.take() {
                dialog.destroy();
            }
            // NetworkManager also forgets the agent when our connection closes.
            if self.agent.replace(false)
                && let Some(nm) = self.nm.borrow().clone()
            {
                glib::spawn_future_local(async move {
                    #[allow(
                        clippy::let_underscore_must_use,
                        reason = "NetworkManager also forgets the agent when our connection closes"
                    )]
                    let _ = nm.unregister_agent().await;
                });
            }
            self.content.unparent();
        }
    }

    impl WidgetImpl for NetworkPage {}
}

glib::wrapper! {
    /// Wi-Fi, wired and VPN connections, live from NetworkManager.
    pub struct NetworkPage(ObjectSubclass<imp::NetworkPage>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl NetworkPage {
    /// The page on `bus`, which connects to NetworkManager right away and follows it.
    pub fn new(bus: &Bus) -> Self {
        let page: Self = glib::Object::new();
        page.follow(bus.clone());
        page
    }

    /// The "Advanced…" button for the page header: it starts nm-connection-editor. `None` if it
    /// isn't installed.
    pub fn advanced_button(&self) -> Option<gtk::Button> {
        let imp = self.imp();
        if imp.advanced.borrow().is_none() && imp.editor.get() {
            let button = gtk::Button::with_label(tr(msg!("Advanced…")));
            button.set_tooltip_text(Some(tr(msg!(
                "Open nm-connection-editor for VPNs, 802.1X networks and more"
            ))));
            let weak = self.downgrade();
            button.connect_clicked(move |_| {
                if let Some(page) = weak.upgrade() {
                    page.open_editor(&[]);
                }
            });
            imp.advanced.replace(Some(button));
        }
        imp.advanced.borrow().clone()
    }

    /// Our name on the bus, which the agent's questions go to; for tests.
    pub fn bus_name(&self) -> Option<String> {
        self.imp()
            .nm
            .borrow()
            .as_ref()
            .and_then(NetworkManager::unique_name)
    }

    /// The Wi-Fi switch, for tests.
    pub fn wifi_switch(&self) -> &Switch {
        self.imp().power.widget()
    }

    /// The adapter drop-down, for tests.
    pub fn adapter_choice(&self) -> &gtk::DropDown {
        &self.imp().adapters
    }

    /// Whether the note about a captive portal shows, and its button; for tests.
    pub fn portal_note(&self) -> (bool, bool) {
        let imp = self.imp();
        (imp.portal.is_visible(), imp.portal_open.is_visible())
    }

    /// The name, status and button label (or what a click on it does while it waits, or the
    /// switch's position) of each row of a list: `known`, `others`, `wired` or `vpns`; for tests.
    pub fn rows(&self, list: &str) -> Vec<(String, String, String)> {
        let imp = self.imp();
        let list = match list {
            "known" => &imp.known,
            "others" => &imp.others,
            "wired" => &imp.wired,
            _ => &imp.vpns,
        };
        let rows = imp.rows.borrow();
        let mut out = Vec::new();
        let mut child = list.first_child();
        while let Some(widget) = child {
            if let Some(row) = rows
                .values()
                .find(|row| row.row.upcast_ref::<gtk::Widget>() == &widget)
            {
                let switch = row.switch.widget();
                let control = if switch.is_visible() {
                    if switch.active() { "on" } else { "off" }.to_owned()
                } else if row.button.is_visible() {
                    row.button
                        .tooltip_text()
                        .map_or_else(|| row.button.text(), Into::into)
                } else {
                    String::new()
                };
                out.push((
                    row.name.text().to_string(),
                    row.status.text().to_string(),
                    control,
                ));
            }
            child = widget.next_sibling();
        }
        out
    }

    /// The last row of the VPNs, "Add VPN…", for tests.
    pub fn add_vpn_row(&self) -> gtk::ListBoxRow {
        self.imp().add_vpn_row.clone()
    }

    /// The button of the row named `name`, for tests.
    pub fn row_button(&self, name: &str) -> Option<gtk::Button> {
        self.find_row(name).map(|row| row.button.upcast())
    }

    /// Whether the page waits for the VPN at `path` to come up to keep or forget its sign-in,
    /// for tests.
    pub fn keeps_sign_in(&self, path: &str) -> bool {
        self.imp().keep.borrow().contains_key(path)
    }

    /// The labels of the items the ⋮ menu of the row named `name` shows when it opens, for tests.
    pub fn row_menu(&self, name: &str) -> Vec<String> {
        self.find_row(name)
            .map(|row| {
                [row.details, row.edit, row.forget_sign_in, row.forget]
                    .iter()
                    .filter(|item| item.get_visible())
                    .filter_map(gtk::Button::label)
                    .map(|label| label.to_string())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The switch of the row named `name`, for tests.
    pub fn row_switch(&self, name: &str) -> Option<Switch> {
        self.find_row(name).map(|row| row.switch.widget().clone())
    }

    /// What went wrong with the row named `name`, as it says below it, for tests.
    pub fn row_problem(&self, name: &str) -> String {
        self.find_row(name)
            .map(|row| row.problem.text())
            .unwrap_or_default()
    }

    /// Makes the agent look for the VPN plugins in `dirs`, for tests with fake plugins (see
    /// `NetworkManager::use_vpn_plugin_dirs`).
    pub fn use_vpn_plugin_dirs(&self, dirs: Vec<PathBuf>) {
        if let Some(nm) = self.imp().nm.borrow().as_ref() {
            nm.use_vpn_plugin_dirs(dirs.clone());
        }
        self.imp().vpn_plugins.replace(Some(dirs));
    }

    /// Makes the agent sign in to OpenConnect VPNs with `program`, for tests with a fake one
    /// (see `NetworkManager::use_openconnect`).
    pub fn use_openconnect(&self, program: PathBuf) {
        if let Some(nm) = self.imp().nm.borrow().as_ref() {
            nm.use_openconnect(program.clone());
        }
        self.imp().openconnect.replace(Some(program));
    }

    /// Makes an import run `program` instead of nmcli, for tests with a fake one (see
    /// `NetworkManager::use_nmcli`).
    pub fn use_nmcli(&self, program: PathBuf) {
        if let Some(nm) = self.imp().nm.borrow().as_ref() {
            nm.use_nmcli(program.clone());
        }
        self.imp().nmcli.replace(Some(program));
    }

    /// The row that connects to a hidden network, for tests.
    pub fn hidden_row(&self) -> &gtk::ListBoxRow {
        &self.imp().hidden_row
    }

    /// What the row of the hidden network says, and whether it waits; for tests.
    pub fn hidden_says(&self) -> (String, bool) {
        let imp = self.imp();
        (imp.hidden_line.text().into(), imp.hidden_busy.is_visible())
    }

    /// The window of the open dialog: the agent's, else the page's own; for tests.
    pub fn open_dialog(&self) -> Option<gtk::Window> {
        let imp = self.imp();
        imp.prompt
            .borrow()
            .as_ref()
            .map(|(_, dialog)| dialog.window().clone())
            .or_else(|| imp.dialog.borrow().clone())
    }

    /// Everything that went wrong, as the page and its rows say it; empty without a problem. For
    /// tests.
    pub fn error_text(&self) -> String {
        let imp = self.imp();
        let mut texts = vec![imp.power.problem().text(), imp.hidden_problem.text()];
        texts.extend(imp.rows.borrow().values().map(|row| row.problem.text()));
        if imp.error.is_visible() {
            texts.push(imp.error.text().into());
        }
        texts.retain(|text| !text.is_empty());
        texts.join("\n")
    }

    /// Whether a turning ring shows, next to the heading or in the Search button; for
    /// tests.
    pub fn is_searching(&self) -> bool {
        let imp = self.imp();
        imp.busy.is_mapped() || imp.search.works()
    }

    /// The row named `name`.
    fn find_row(&self, name: &str) -> Option<NetRow> {
        self.imp()
            .rows
            .borrow()
            .values()
            .find(|row| row.name.text() == name)
            .cloned()
    }

    /// Lays out the widgets.
    fn build(&self) {
        let imp = self.imp();
        let page = self.downgrade();
        follow_screen(self, move || {
            if let Some(page) = page.upgrade() {
                page.update_scan();
                page.update_agent();
            }
        });
        imp.editor
            .set(delegate::NM_CONNECTION_EDITOR.find().is_some());
        imp.content.set_orientation(gtk::Orientation::Vertical);
        imp.content.append(&imp.missing);
        imp.content.append(&imp.controls);
        imp.missing.set_orientation(gtk::Orientation::Vertical);
        imp.missing.set_visible(false);
        imp.controls.set_visible(false);
        imp.controls.set_orientation(gtk::Orientation::Vertical);

        self.build_portal();
        imp.controls.append(&imp.portal);
        imp.error.set_visible(false);
        let error = message::wrap(message::Kind::Error, &imp.error);
        error.set_margin_bottom(12);
        imp.controls.append(&error);

        imp.controls.append(&heading(tr(msg!("Wi-Fi")), true));
        self.build_wifi();
        imp.controls.append(&imp.wifi);
        hint(&imp.wifi_hint);
        imp.wifi_hint.set_text(tr(msg!(
            "No Wi-Fi adapter. Plug one in. This page updates automatically."
        )));
        imp.controls.append(&imp.wifi_hint);

        imp.off.set_orientation(gtk::Orientation::Vertical);
        imp.off.set_margin_top(24);
        imp.off.set_visible(false);
        imp.controls.append(&imp.off);

        imp.known_heading.set_label(tr(msg!("Known Networks")));
        style_heading(&imp.known_heading, false);
        imp.controls.append(&imp.known_heading);
        section(&imp.known, tr(msg!("Known Networks")));
        imp.controls.append(&imp.known);
        hint(&imp.known_hint);
        imp.controls.append(&imp.known_hint);

        imp.others_heading
            .set_orientation(gtk::Orientation::Horizontal);
        // The heading and the ring, with the margins of every heading line; the Search button
        // lies over the line (see `search_button::over`).
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        line.set_margin_top(24);
        line.set_margin_bottom(8);
        let others = heading(tr(msg!("Other Networks")), false);
        others.set_margin_top(0);
        others.set_margin_bottom(0);
        line.append(&others);
        imp.searching.set_spacing(6);
        imp.busy.set_valign(gtk::Align::Center);
        imp.searching.append(&imp.busy);
        imp.searching_label.set_text(tr(msg!("Searching")));
        imp.searching_label.add_css_class(style::DIM);
        imp.searching.append(&imp.searching_label);
        line.append(&imp.searching);
        search_button::setup(&imp.search);
        let weak = self.downgrade();
        imp.search.connect_clicked(move |_| {
            if let Some(page) = weak.upgrade() {
                page.search_clicked();
            }
        });
        let overlay = search_button::over(&line, &others, &imp.search);
        overlay.set_hexpand(true);
        imp.others_heading.append(&overlay);
        self.update_search_button();
        self.set_manual_search(false);
        imp.controls.append(&imp.others_heading);
        section(&imp.others, tr(msg!("Other Networks")));
        self.build_hidden_row();
        imp.controls.append(&imp.others);
        hint(&imp.others_hint);
        imp.controls.append(&imp.others_hint);

        imp.wired_heading.set_label(tr(msg!("Wired")));
        style_heading(&imp.wired_heading, false);
        imp.controls.append(&imp.wired_heading);
        section(&imp.wired, tr(msg!("Wired")));
        imp.controls.append(&imp.wired);

        imp.vpn_heading.set_label(tr(msg!("VPN")));
        style_heading(&imp.vpn_heading, false);
        imp.controls.append(&imp.vpn_heading);
        section(&imp.vpns, tr(msg!("VPN")));
        self.build_add_vpn_row();
        imp.controls.append(&imp.vpns);
    }

    /// The note about a captive portal, with the button that opens the login page.
    fn build_portal(&self) {
        let imp = self.imp();
        imp.portal_open.set_label(tr(msg!("Open Login Page")));
        imp.portal.set_placement(Placement::Page);
        imp.portal.set_kind(message::Kind::Info);
        imp.portal.hold(&crate::widgets::text::wrapped(tr_rich(msg!(
            "This network wants you to sign in"
        ))));
        imp.portal.add_button(&imp.portal_open);
        imp.portal.set_margin_bottom(16);
        imp.portal.set_visible(false);
        let weak = self.downgrade();
        imp.portal_open.connect_clicked(move |_| {
            if let Some(page) = weak.upgrade() {
                page.open_portal();
            }
        });
    }

    /// The Wi-Fi section: the adapter drop-down and the switch.
    fn build_wifi(&self) {
        let imp = self.imp();
        section(&imp.wifi, tr(msg!("Wi-Fi")));
        sway_things_ui::choices(&imp.adapters);
        imp.adapters.set_model(Some(&imp.adapter_names));
        imp.adapters.set_valign(gtk::Align::Center);
        imp.adapters
            .update_property(&[gtk::accessible::Property::Label(tr(msg!("Adapter")))]);
        let weak = self.downgrade();
        imp.adapters.connect_selected_notify(move |_| {
            if let Some(page) = weak.upgrade() {
                page.adapter_chosen();
            }
        });
        imp.adapter_row.set_child(Some(&plain_row(
            tr(msg!("Adapter")),
            Some(tr(msg!("The Wi-Fi adapter this page shows"))),
            &imp.adapters,
        )));
        passive(&imp.adapter_row);
        imp.adapter_row.set_visible(false);
        imp.wifi.append(&imp.adapter_row);

        imp.power
            .widget()
            .update_property(&[gtk::accessible::Property::Label(tr(msg!("Wi-Fi")))]);
        let weak = self.downgrade();
        let done = self.downgrade();
        imp.power.connect(
            move |on| actions::switch_wifi(weak.clone(), on),
            || {},
            move || {
                if let Some(page) = done.upgrade() {
                    page.render();
                }
            },
        );
        imp.power_row.title().set_text(tr(msg!("Wi-Fi")));
        imp.power_row.controls().append(imp.power.widget());
        imp.wifi.append(&list_row(&imp.power.row(&imp.power_row)));
    }

    /// The last row of the other networks: "Connect to Hidden Network…".
    fn build_hidden_row(&self) {
        let imp = self.imp();
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        imp.hidden_line.set_xalign(0.0);
        imp.hidden_line.set_hexpand(true);
        imp.hidden_line
            .set_ellipsize(gtk::pango::EllipsizeMode::End);
        line.append(&imp.hidden_line);
        line.append(&imp.hidden_busy);
        line.append(&crate::widgets::list::chevron());
        imp.hidden_row
            .set_child(Some(&imp.hidden_problem.below(&line, &imp.hidden_row)));
        self.show_hidden(None);
        imp.others.append(&imp.hidden_row);
        let weak = self.downgrade();
        imp.others.connect_row_activated(move |_, row| {
            if let Some(page) = weak.upgrade()
                && row == &page.imp().hidden_row
            {
                page.hidden_clicked();
            }
        });
    }

    /// Shows that the hidden network `connecting` is on its way, or offers to connect to one.
    fn show_hidden(&self, connecting: Option<&str>) {
        let imp = self.imp();
        let text = match connecting {
            Some(network) => trf(msg!("Connecting to “{network}”…"), &[("network", &network)]),
            None => tr(msg!("Connect to Hidden Network…")).to_owned(),
        };
        imp.hidden_line.set_text(&text);
        imp.hidden_busy.set_visible(connecting.is_some());
        let row = &imp.hidden_row;
        row.set_tooltip_text(connecting.map(|_| tr(msg!("Cancel"))));
        row.update_property(&[gtk::accessible::Property::Label(&text)]);
        row.update_state(&[gtk::accessible::State::Busy(connecting.is_some())]);
    }

    /// The last row of the VPNs: "Add VPN…".
    fn build_add_vpn_row(&self) {
        let imp = self.imp();
        imp.add_vpn_row
            .set_child(Some(&action_line(tr(msg!("Add VPN…")))));
        imp.add_vpn_row
            .update_property(&[gtk::accessible::Property::Label(tr(msg!("Add VPN…")))]);
        imp.vpns.append(&imp.add_vpn_row);
        let weak = self.downgrade();
        imp.vpns.connect_row_activated(move |_, row| {
            if let Some(page) = weak.upgrade()
                && row == &page.imp().add_vpn_row
            {
                page.ask_add_vpn();
            }
        });
    }

    /// Connects to NetworkManager, shows what it reports and follows its changes and the agent's
    /// questions until the page goes.
    fn follow(&self, bus: Bus) {
        let weak = self.downgrade();
        let task = glib::spawn_future_local(async move {
            let nm = NetworkManager::at(&bus).await;
            let nm = match nm {
                Ok(nm) => nm,
                Err(error) => {
                    if let Some(page) = weak.upgrade() {
                        page.show(Err(error));
                    }
                    return;
                }
            };
            let Some(page) = weak.upgrade() else {
                return;
            };
            if let Some(dirs) = page.imp().vpn_plugins.borrow().clone() {
                nm.use_vpn_plugin_dirs(dirs);
            }
            if let Some(program) = page.imp().openconnect.borrow().clone() {
                nm.use_openconnect(program);
            }
            if let Some(program) = page.imp().nmcli.borrow().clone() {
                nm.use_nmcli(program);
            }
            page.imp().nm.replace(Some(nm.clone()));
            page.follow_agent(&nm);
            drop(page);
            // Subscribed before the first snapshot, so no change between the two gets lost.
            let changes = nm.changes().await;
            if !refresh(&weak, &nm).await {
                return;
            }
            let changes = match changes {
                Ok(changes) => changes,
                Err(error) => {
                    if let Some(page) = weak.upgrade() {
                        page.show_error(&trf(
                            msg!("The page doesn't update on its own: {error}"),
                            &[("error", &error.text().translated())],
                        ));
                    }
                    return;
                }
            };
            follow_changes(changes, THROTTLE, || refresh(&weak, &nm)).await;
        });
        self.imp().tasks.borrow_mut().push(task);
    }

    /// Shows the agent's questions as dialogs while the page lives.
    fn follow_agent(&self, nm: &NetworkManager) {
        let events = nm.agent_events();
        let weak = self.downgrade();
        let task = glib::spawn_future_local(async move {
            while let Ok(event) = events.recv().await {
                let Some(page) = weak.upgrade() else {
                    return;
                };
                match event {
                    AgentEvent::Prompt(prompt) => page.prompt(prompt),
                    AgentEvent::Vpn(prompt) => page.vpn_prompt(prompt),
                    AgentEvent::SignIn(sign_in) => page.sign_in(sign_in),
                    AgentEvent::Cancel(connection) => page.close_prompt_of(&connection),
                }
            }
        });
        self.imp().tasks.borrow_mut().push(task);
    }

    /// Shows `snapshot`, or why there is none.
    fn show(&self, snapshot: Result<Snapshot, Error>) {
        let imp = self.imp();
        match snapshot {
            Ok(snapshot) => {
                let selected = imp.selected.borrow().clone();
                let keep = selected
                    .filter(|path| snapshot.wifi_devices().any(|device| device.path == *path));
                let selected =
                    keep.or_else(|| snapshot.wifi_devices().next().map(|d| d.path.clone()));
                imp.selected.replace(selected);
                imp.snapshot.replace(Some(snapshot));
                self.keep_sign_ins();
            }
            Err(error) => {
                imp.snapshot.replace(None);
                imp.selected.replace(None);
                // NetworkManager is gone, and with it our agent.
                imp.agent.set(false);
                self.close_prompt();
                let (title, text, command) = match error {
                    Error::Unavailable(_) => (
                        tr(msg!("NetworkManager isn't running")),
                        Rich::from(tr(msg!(
                            "The network service isn't running. This command starts it now and \
                             after every restart. This page updates automatically."
                        ))),
                        Some("sudo systemctl enable --now NetworkManager"),
                    ),
                    other => (
                        tr(msg!("The network can't be read")),
                        other.text().rich(),
                        None,
                    ),
                };
                self.show_missing("network-offline-symbolic", title, text, command, false);
                self.update_scan();
                return;
            }
        }
        self.fill_adapters();
        self.render();
        self.update_scan();
        self.update_agent();
    }

    /// Puts the Wi-Fi devices into the drop-down, the selected one chosen.
    fn fill_adapters(&self) {
        let imp = self.imp();
        let snapshot = imp.snapshot.borrow();
        let Some(snapshot) = snapshot.as_ref() else {
            return;
        };
        let devices: Vec<&Device> = snapshot.wifi_devices().collect();
        let names: Vec<&str> = devices.iter().map(|d| d.interface.as_str()).collect();
        let current: Vec<String> = (0..imp.adapter_names.n_items())
            .filter_map(|i| imp.adapter_names.string(i).map(|s| s.to_string()))
            .collect();
        let selected = imp.selected.borrow().clone();
        let position = devices
            .iter()
            .position(|device| Some(&device.path) == selected.as_ref())
            .and_then(|i| u32::try_from(i).ok())
            .unwrap_or(0);
        imp.filling.set(true);
        if names != current {
            imp.adapter_names
                .splice(0, imp.adapter_names.n_items(), &names);
        }
        if imp.adapters.selected() != position {
            imp.adapters.set_selected(position);
        }
        imp.filling.set(false);
        imp.adapter_row.set_visible(devices.len() > 1);
    }

    /// The user chose another Wi-Fi adapter.
    fn adapter_chosen(&self) {
        let imp = self.imp();
        if imp.filling.get() {
            return;
        }
        let path = imp.snapshot.borrow().as_ref().and_then(|snapshot| {
            let index = usize::try_from(imp.adapters.selected()).ok()?;
            snapshot.wifi_devices().nth(index).map(|d| d.path.clone())
        });
        if path.is_some() && path != *imp.selected.borrow() {
            self.end_search();
            imp.selected.replace(path);
            self.show_error("");
            self.render();
            self.update_scan();
        }
    }

    /// Opens NetworkManager's connectivity check address in the browser, where a captive portal
    /// shows its login page.
    fn open_portal(&self) {
        let uri = self
            .imp()
            .snapshot
            .borrow()
            .as_ref()
            .and_then(|s| s.connectivity_uri.clone());
        let Some(uri) = uri else {
            return;
        };
        let window = self.root().and_downcast::<gtk::Window>();
        let weak = self.downgrade();
        gtk::UriLauncher::new(&uri).launch(
            window.as_ref(),
            gtk::gio::Cancellable::NONE,
            move |result| {
                if let (Err(error), Some(page)) = (result, weak.upgrade()) {
                    page.show_error(&trf(
                        msg!("The login page can't be opened: {error}"),
                        &[("error", &error)],
                    ));
                }
            },
        );
    }

    /// Starts nm-connection-editor with `args`.
    fn open_editor(&self, args: &[&str]) {
        match delegate::NM_CONNECTION_EDITOR.launch_with(args) {
            Ok(child) => {
                // Waiting reaps it once it ends, so it doesn't stay behind as a zombie.
                glib::spawn_future_local(sway_things_core::child::reap(child));
            }
            Err(error) => {
                self.show_error(&trf(
                    msg!("nm-connection-editor can't be started: {error}"),
                    &[("error", &error)],
                ));
            }
        }
    }

    /// Shows a placeholder instead of the controls, with a "Turn On" button for networking if
    /// `turn_on`.
    /// Shows the placeholder for Wi-Fi that is off (with whether a hardware switch keeps it off)
    /// instead of the known and other networks, or nothing for `None`.
    fn show_off(&self, off: Option<bool>) {
        let imp = self.imp();
        imp.off.set_visible(off.is_some());
        if imp.off_shown.replace(off) == off {
            return;
        }
        while let Some(child) = imp.off.first_child() {
            imp.off.remove(&child);
        }
        let Some(hard) = off else {
            return;
        };
        let text = tr(if hard {
            msg!("It's turned off by a hardware switch or key. Use it to turn Wi-Fi back on.")
        } else {
            msg!("Turn it on with the switch above to see and connect to networks")
        });
        let placeholder = placeholder::new(
            "network-wireless-disabled-symbolic",
            tr(msg!("Wi-Fi is off")),
            text,
        );
        placeholder.set_hexpand(true);
        imp.off.append(&placeholder);
    }

    /// The texts of the placeholder shown while Wi-Fi is off; `None` while the networks show.
    pub fn off_placeholder(&self) -> Option<Vec<String>> {
        let off = &self.imp().off;
        off.is_visible().then(|| labels_in(off.upcast_ref()))
    }

    /// Shows the placeholder with `icon`, `title`, `text` and the `command` that helps instead
    /// of the controls, with a button that turns networking on if `turn_on`.
    fn show_missing(
        &self,
        icon: &str,
        title: &str,
        text: impl Into<Rich>,
        command: Option<&str>,
        turn_on: bool,
    ) {
        let imp = self.imp();
        let placeholder = placeholder::new(icon, title, text);
        if let Some(command) = command {
            placeholder::add_command(&placeholder, command);
        }
        if placeholder::replace_in(&placeholder, &imp.missing) && turn_on {
            let button = WaitButton::new(tr(msg!("Turn On")));
            button.add_css_class("suggested-action");
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            line.set_halign(gtk::Align::Center);
            line.append(&button);
            let problem = Problem::default();
            imp.missing.append(&problem.below(&line, &button));
            let weak = self.downgrade();
            button.connect_clicked(move |button| {
                if let Some(page) = weak.upgrade() {
                    page.turn_on_networking(button, &problem);
                }
            });
        }
        imp.controls.set_visible(false);
        imp.missing.set_visible(true);
    }

    /// Shows `message` at the top, or hides it when empty.
    fn show_error(&self, message: &str) {
        let error = &self.imp().error;
        error.set_text(message);
        error.set_visible(!message.is_empty());
    }
}

/// Shows the ⋮ menu's `items` of `row`, named `name`: Details…, Edit… and Forget… (Remove… for a
/// VPN), each if
/// true; the menu itself if it has any, usable while nothing runs (`idle`).
fn update_menu(row: &NetRow, name: &str, items: [bool; 3], idle: bool) {
    let [details, edit, forget] = items;
    row.details.set_visible(details);
    row.edit.set_visible(edit);
    row.forget.set_visible(forget);
    // A VPN row shows it after this, if its sign-in is remembered.
    row.forget_sign_in.set_visible(false);
    row.menu.set_visible(details || edit || forget);
    row.menu.set_sensitive(idle);
    row.menu
        .update_property(&[gtk::accessible::Property::Label(&trf(
            msg!("More actions for {network}"),
            &[("network", &name)],
        ))]);
}

/// Marks what runs on the row with `key` and shows it.
fn set_running(page: &glib::WeakRef<NetworkPage>, key: &str, work: Option<Work>) {
    let Some(page) = page.upgrade() else {
        return;
    };
    match work {
        Some(work) => page.imp().running.begin(key, work),
        None => page.imp().running.end(key),
    }
    page.render();
}

/// Reads a new snapshot and shows it on the page. False once the page is gone.
async fn refresh(page: &glib::WeakRef<NetworkPage>, nm: &NetworkManager) -> bool {
    let Some(reader) = page.upgrade().map(|page| Rc::clone(&page.imp().reader)) else {
        return false;
    };
    reader.read(|| read_and_show(page, nm)).await
}

async fn read_and_show(page: &glib::WeakRef<NetworkPage>, nm: &NetworkManager) -> bool {
    let snapshot = nm.snapshot().await;
    let owner = nm.owner().await;
    let Some(page) = page.upgrade() else {
        return false;
    };
    let imp = page.imp();
    if *imp.owner.borrow() != owner {
        // A new NetworkManager: it doesn't know our agent.
        imp.owner.replace(owner);
        imp.agent.set(false);
    }
    page.show(snapshot);
    true
}

/// The content of a row that opens a dialog: `label` and an arrow.
fn action_line(label: &str) -> gtk::Box {
    let label = gtk::Label::new(Some(label));
    label.set_xalign(0.0);
    label.set_hexpand(true);
    let arrow = gtk::Image::from_icon_name("go-next-symbolic");
    arrow.set_accessible_role(gtk::AccessibleRole::Presentation);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    line.append(&label);
    line.append(&arrow);
    line
}
