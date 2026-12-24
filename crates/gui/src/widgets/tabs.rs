// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The tabs of the UI library with buttons for the tab shown.

use gtk::prelude::*;
use sway_things_ui::tabs_and_pages;

/// `pages` with their titles as tabs above them, and with buttons for the page shown: at the end
/// of the row of tabs, or below the tabs, at the start, where the row is too narrow for both.
pub fn with_actions(pages: &[(&str, &gtk::Widget, &gtk::Widget)]) -> gtk::Box {
    let named: Vec<(&str, &gtk::Widget)> = pages
        .iter()
        .map(|(title, page, _)| (*title, *page))
        .collect();
    let (tabs, shown) = tabs_and_pages(&named);
    let actions = gtk::Stack::new();
    actions.set_hhomogeneous(false);
    actions.set_valign(gtk::Align::Center);
    actions.set_transition_type(gtk::StackTransitionType::Crossfade);
    actions.set_transition_duration(sway_things_ui::motion::milliseconds(
        sway_things_ui::motion::STATE,
    ));
    actions.add_css_class("st-tab-actions");
    for (index, (_, _, buttons)) in pages.iter().enumerate() {
        actions.add_named(*buttons, Some(&index.to_string()));
    }
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    bar.add_css_class("st-tab-bar");
    let layout = super::RowLayout::default();
    layout.set_below_at_start(true);
    bar.set_layout_manager(Some(layout));
    tabs.set_valign(gtk::Align::End);
    bar.append(&tabs);
    bar.append(&actions);
    tabs.connect_picked(move |_, index| actions.set_visible_child_name(&index.to_string()));
    let whole = gtk::Box::new(gtk::Orientation::Vertical, 0);
    whole.add_css_class("st-tabs");
    whole.append(&bar);
    whole.append(&shown);
    whole
}
