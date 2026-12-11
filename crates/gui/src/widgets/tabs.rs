// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Tabs: a `gtk::Notebook` framed like every other box of the app, with 10 px corners, and only
//! as tall as the tab that shows.

use gtk::glib;
use gtk::prelude::*;

/// An empty notebook for tabs.
pub fn notebook() -> gtk::Notebook {
    let notebook = gtk::Notebook::new();
    style(&notebook);
    notebook
}

/// Makes `notebook` look and size like the app's tabs.
pub fn style(notebook: &gtk::Notebook) {
    notebook.add_css_class("st-tabs");
    // The frame's corners clip the row of tabs and the pages.
    notebook.set_overflow(gtk::Overflow::Hidden);
    // A notebook is as tall as its tallest tab; a short tab would end in empty space.
    let mut child = notebook.first_child();
    while let Some(widget) = child {
        if let Some(stack) = widget.downcast_ref::<gtk::Stack>() {
            stack.set_vhomogeneous(false);
        }
        child = widget.next_sibling();
    }
}

/// Tabs with buttons for the tab shown: at the end of the row of tabs, below the tabs where the
/// row is too narrow for both, at the start, as a row puts its controls below its text. The notebook shows only
/// the tabs; the pages and the buttons are stacks that follow it, framed with it as one box.
pub struct WithActions {
    root: gtk::Box,
    tabs: gtk::Notebook,
    pages: gtk::Stack,
    actions: gtk::Stack,
}

impl WithActions {
    /// Tabs without pages yet.
    pub fn new() -> Self {
        let tabs = gtk::Notebook::new();
        tabs.set_show_border(false);
        tabs.add_css_class("st-tab-row");
        tabs.set_valign(gtk::Align::End);
        let actions = gtk::Stack::new();
        actions.set_hhomogeneous(false);
        actions.set_valign(gtk::Align::Center);
        actions.add_css_class("st-tab-actions");
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        bar.add_css_class("st-tab-bar");
        let layout = super::RowLayout::default();
        layout.set_below_at_start(true);
        bar.set_layout_manager(Some(layout));
        bar.append(&tabs);
        bar.append(&actions);
        let pages = gtk::Stack::new();
        pages.set_vhomogeneous(false);
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.add_css_class("st-tabs");
        root.set_overflow(gtk::Overflow::Hidden);
        root.append(&bar);
        root.append(&pages);
        tabs.connect_switch_page(glib::clone!(
            #[weak]
            pages,
            #[weak]
            actions,
            move |_, _, index| {
                let name = index.to_string();
                pages.set_visible_child_name(&name);
                actions.set_visible_child_name(&name);
            }
        ));
        Self {
            root,
            tabs,
            pages,
            actions,
        }
    }

    /// Adds a tab titled `title` that shows `page`, with `actions` beside the tabs while it is
    /// shown.
    pub fn append(&self, page: &impl IsA<gtk::Widget>, title: &str, actions: Option<&gtk::Widget>) {
        let name = self.pages.pages().n_items().to_string();
        self.pages.add_named(page, Some(&name));
        let empty = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        self.actions
            .add_named(actions.unwrap_or(empty.upcast_ref()), Some(&name));
        let tab = gtk::Box::new(gtk::Orientation::Vertical, 0);
        tab.update_property(&[gtk::accessible::Property::Label(title)]);
        self.tabs
            .append_page(&tab, Some(&gtk::Label::new(Some(title))));
    }

    /// The tabs as one widget.
    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }
}

impl Default for WithActions {
    fn default() -> Self {
        Self::new()
    }
}
