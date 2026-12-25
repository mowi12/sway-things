// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The sidebar with all pages of the app, in a window whose width can be changed.

use gtk::glib;
use gtk::prelude::*;
use sway_things_ui::sidebar::Group;
use sway_things_ui::{Scene, Search, Segments, Sidebar, Switch};

use super::find::name_of;
use super::item::{card, content, label, row};

/// The groups of the sidebar with their pages, as in the app.
const GROUPS: [(&str, &str, &[&str]); 6] = [
    (
        "st-mouse-symbolic",
        "Devices",
        &["Mouse & Touchpad", "Keyboard", "Cursor & Tablet", "Sound"],
    ),
    (
        "st-wifi-symbolic",
        "Connections",
        &["Network", "Bluetooth", "Printers & Scanners"],
    ),
    (
        "st-monitor-symbolic",
        "Screens",
        &["Displays", "Workspaces", "Wallpaper", "Night Light"],
    ),
    (
        "st-palette-symbolic",
        "Appearance",
        &["Windows", "Apps Look & Feel", "Bar"],
    ),
    (
        "st-app-window-symbolic",
        "Desktop",
        &["Window Behavior", "Keyboard Shortcuts", "Notifications"],
    ),
    (
        "st-settings-symbolic",
        "System",
        &["Power & Battery", "Lock Screen", "Region & Time", "About"],
    ),
];

/// A page called `name` with some rows.
fn sample_page(name: &str) -> gtk::Box {
    let rows = ["Natural scrolling", "Tap to click", "Left-handed"];
    // Not the same on every page, so that a change shows.
    let count = 1 + name.len() % rows.len();
    let rows: Vec<_> = rows
        .into_iter()
        .take(count)
        .map(|name| {
            let switch = Switch::new();
            switch.set_active(name != "Left-handed");
            row(name, "", "", &switch)
        })
        .collect();
    let page = gtk::Box::new(gtk::Orientation::Vertical, 16);
    page.set_hexpand(true);
    page.set_margin_top(16);
    page.set_margin_bottom(16);
    page.set_margin_start(16);
    page.set_margin_end(16);
    page.append(&label(name, "st-title"));
    page.append(&card(&rows));
    page
}

/// Lists the pages whose names hold `wanted`.
fn find(list: &gtk::ListBox, wanted: &str) {
    list.remove_all();
    let wanted = wanted.trim().to_lowercase();
    let pages = GROUPS.iter().flat_map(|(_, _, pages)| pages.iter());
    for page in pages.filter(|page| page.to_lowercase().contains(&wanted)) {
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        line.append(&gtk::Label::new(Some(page)));
        list.append(&line);
    }
    if list.row_at_index(0).is_none() {
        let nothing = label("Nothing found", "st-dim");
        list.append(&nothing);
    }
}

/// The group of the page `name`, and its place in it.
fn place_of(name: &str) -> Option<(usize, usize)> {
    GROUPS
        .iter()
        .enumerate()
        .find_map(|(group, (_, _, pages))| {
            let page = pages.iter().position(|page| *page == name)?;
            Some((group, page))
        })
}

/// The column of icons that spreads out into the list, in a window whose width can be changed.
fn sample() -> gtk::Box {
    let scene = Scene::default();
    scene.change_to(&sample_page("Mouse & Touchpad"));
    let texts = [
        "Search settings",
        "Try “wallpaper”",
        "Try “keyboard”",
        "Try “power”",
    ];
    let search = Search::new(&texts, "Clear");
    let found = gtk::ListBox::new();
    found.add_css_class("st-nav");
    found.set_selection_mode(gtk::SelectionMode::None);
    let groups = GROUPS.map(|(icon, name, pages)| Group { icon, name, pages });
    let sidebar = Sidebar::new(&groups, &search, &found, &scene, 720);
    search.entry().connect_changed(glib::clone!(
        #[weak]
        found,
        move |entry| {
            // While it goes away, it shows what it showed.
            if !entry.text().trim().is_empty() {
                find(&found, &entry.text());
            }
        }
    ));
    search.entry().connect_activate(glib::clone!(
        #[weak]
        found,
        move |_| {
            if let Some(first) = found.row_at_index(0) {
                first.emit_activate();
            }
        }
    ));
    found.connect_row_activated(glib::clone!(
        #[weak]
        sidebar,
        move |_, row| {
            if let Some((group, page)) = place_of(&name_of(row)) {
                sidebar.pick(group, page);
                sidebar.leave_to_page();
            }
        }
    ));
    sidebar.set_name("Pages");
    sidebar.mark(Some((0, 0)));
    sidebar.connect_picked(move |_, group, page| {
        let name = GROUPS.get(group).and_then(|(_, _, pages)| pages.get(page));
        scene.change_to(&sample_page(name.copied().unwrap_or_default()));
    });
    sidebar.set_vexpand(true);
    let window = gtk::Box::new(gtk::Orientation::Vertical, 0);
    window.add_css_class("sample-window");
    window.set_overflow(gtk::Overflow::Hidden);
    window.set_halign(gtk::Align::Start);
    window.set_valign(gtk::Align::Start);
    window.append(&sidebar);
    window.set_size_request(560, 460);
    let widths = Segments::new(&["Half a screen", "Wide"]);
    widths.set_halign(gtk::Align::Start);
    widths.connect_picked(glib::clone!(
        #[weak]
        window,
        move |_, index| window.set_size_request(if index == 0 { 560 } else { 900 }, 460)
    ));
    let whole = gtk::Box::new(gtk::Orientation::Vertical, 10);
    whole.append(&widths);
    whole.append(&window);
    whole
}

/// The page.
pub fn page() -> gtk::Box {
    let content = content();
    content.append(&label("Sidebar", "st-title"));
    content.append(&label(
        "In a window of half a screen, click an icon or the glass. The icon stays under the pointer as the heading of its group. The page you pick fades in.",
        "st-dim",
    ));
    content.append(&sample());
    content
}
