// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the app builds itself instead of taking it from the UI library (R12).
//!
//! The gallery can only show what is in `crates/ui`. A module of the GUI builds a part of its own
//! when it defines a widget, draws one, lets something be dragged, or has buttons that move
//! something up and down. Each such module is in [`OWN_PARTS`] with what it builds, so a new one
//! can't come without somebody deciding that it isn't a component. That can't tell apart what is
//! only put together from the components of the library.

use std::collections::BTreeMap;

use syn::Item;

use crate::graph::Graph;
use crate::{controls, literals};

/// The types of GTK that draw something or let it be dragged.
const TYPES: &[&str] = &["DragSource", "DrawingArea", "DropTarget", "GestureDrag"];

/// The icons of buttons that move something.
const ICONS: &[&str] = &["go-down-symbolic", "go-up-symbolic"];

/// The modules of the GUI that build a part of their own, with what it is.
pub const OWN_PARTS: &[(&str, &str)] = &[
    (
        "gui::widgets::bar::lanes::drag",
        "the rows and groups of the bar's lanes, which are dragged from one to another with `Room`",
    ),
    (
        "gui::widgets::bar::mimic",
        "the sample of the bar, built as Waybar builds it",
    ),
    (
        "gui::widgets::bar::presets",
        "the small pictures of the bar's looks",
    ),
    (
        "gui::widgets::bar::preview",
        "the strip of the desktop the sample bar stands in",
    ),
    (
        "gui::widgets::bar::thumb",
        "the wallpaper under a small picture of the bar",
    ),
    (
        "gui::widgets::beneath",
        "the place of the page below the banners, beneath which it scrolls away",
    ),
    ("gui::widgets::bluetooth", "the Bluetooth page"),
    (
        "gui::widgets::clamp",
        "the column of a page, no wider than its rows read well",
    ),
    (
        "gui::widgets::device_selector",
        "the tabs of the devices with their names, on `Segments`",
    ),
    (
        "gui::widgets::displays::canvas",
        "the arrangement of the displays",
    ),
    (
        "gui::widgets::displays::canvas::drag",
        "dragging a display in the arrangement",
    ),
    (
        "gui::widgets::generated",
        "the page of the generated config",
    ),
    (
        "gui::widgets::layout_list",
        "the keyboard layouts, on `Reorder`",
    ),
    (
        "gui::widgets::layout_picture",
        "the picture of a keyboard layout, on `KeyPicture`",
    ),
    ("gui::widgets::network", "the Network page"),
    (
        "gui::widgets::page_view",
        "a page with its sections and rows",
    ),
    ("gui::widgets::power", "the Power & Battery page"),
    (
        "gui::widgets::power::preview",
        "the sample of the lock screen",
    ),
    ("gui::widgets::printers", "the Printers & Scanners page"),
    ("gui::widgets::region", "the Region & Time page"),
    (
        "gui::widgets::setting_row",
        "the row of a setting with the control for its value, on `Row`",
    ),
    (
        "gui::widgets::sidebar",
        "the search and the pages of the app, on `Sidebar`",
    ),
    ("gui::widgets::sound", "the Sound page"),
    (
        "gui::widgets::test_area",
        "the area to try the pointer and the touchpad in",
    ),
    (
        "gui::widgets::wallpaper::images",
        "the pictures of the wallpaper tiles",
    ),
    (
        "gui::widgets::wallpaper::open",
        "all pictures of a collection, which are sorted by dragging",
    ),
    (
        "gui::widgets::wallpaper::preview",
        "the displays with their wallpapers",
    ),
    (
        "gui::widgets::wallpaper::rows",
        "the row of a folder or collection, on `Shelf`, with the place for dropped files",
    ),
    (
        "gui::widgets::wallpaper::stage",
        "the space the displays stand in on the Wallpaper page",
    ),
    ("gui::widgets::welcome", "the first run"),
    (
        "gui::widgets::window_presets",
        "the small pictures of the window looks",
    ),
    (
        "gui::widgets::xkb_options",
        "the list of the keyboard options",
    ),
    ("gui::window", "the window of the app"),
];

/// The modules of the GUI that build a part of their own, by name, each with what shows it.
pub fn own_parts(graph: &Graph) -> BTreeMap<String, String> {
    let modules = graph.modules();
    let mut found = BTreeMap::new();
    let mut add = |module: usize, why: String| {
        let name = &modules[module].name;
        if name.starts_with("gui::") {
            found.entry(name.clone()).or_insert(why);
        }
    };
    for (index, module) in modules.iter().enumerate() {
        for item in module.items() {
            let Item::Macro(item) = item else { continue };
            let is_wrapper = item
                .mac
                .path
                .segments
                .last()
                .is_some_and(|name| name.ident == "wrapper");
            if is_wrapper && item.mac.tokens.to_string().contains("gtk :: Widget") {
                add(index, "defines a widget".to_owned());
            }
        }
    }
    for named in controls::named(graph) {
        if TYPES.contains(&named.name.as_str()) {
            add(named.module, format!("uses gtk::{}", named.name));
        }
    }
    for literal in literals::literals(graph) {
        if ICONS.contains(&literal.value.as_str()) {
            add(literal.module, format!("has a button {:?}", literal.value));
        }
    }
    found
}
