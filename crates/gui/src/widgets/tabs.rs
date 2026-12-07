// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Tabs: a `gtk::Notebook` framed like every other box of the app, with 10 px corners, and only
//! as tall as the tab that shows.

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
