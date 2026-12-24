// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The stylesheet of the look, and where GTK takes it from.
//!
//! It styles what is below an element with the class [`ROOT`] and lies above the user's own
//! `gtk.css`, so a theme of the user doesn't change what it sets. Its files hold no color, only
//! [`crate::tokens`].

use gtk::gdk;

use crate::tokens::{self, Wishes};

/// The class of the element whose content is styled.
pub const ROOT: &str = "st-ui";

/// Above the user's `gtk.css`.
const PRIORITY: u32 = gtk::STYLE_PROVIDER_PRIORITY_USER + 1;

/// The names of the files with the rules, below `src/css/`, in their order.
pub const FILES: [&str; 5] = [
    "base.css",
    "controls.css",
    "pickers.css",
    "message.css",
    "sidebar.css",
];

/// The rules.
const RULES: &str = concat!(
    include_str!("css/base.css"),
    include_str!("css/controls.css"),
    include_str!("css/pickers.css"),
    include_str!("css/message.css"),
    include_str!("css/sidebar.css"),
);

/// The stylesheet on a display.
#[derive(Debug, Clone)]
pub struct Sheet {
    provider: gtk::CssProvider,
}

impl Sheet {
    /// Adds an empty stylesheet to `display`.
    pub fn install(display: &gdk::Display) -> Self {
        let provider = gtk::CssProvider::new();
        gtk::style_context_add_provider_for_display(display, &provider, PRIORITY);
        Self { provider }
    }

    /// Takes it away from `display` again.
    pub fn remove(&self, display: &gdk::Display) {
        gtk::style_context_remove_provider_for_display(display, &self.provider);
    }

    /// GTK's provider, to hear about errors in the CSS.
    pub fn provider(&self) -> &gtk::CssProvider {
        &self.provider
    }

    /// Shows the look as `wishes` ask for it.
    pub fn show(&self, wishes: Wishes) {
        self.show_with(wishes, RULES);
    }

    /// Like [`Sheet::show`], but with other `rules` than the built-in ones. The gallery reads them
    /// from disk while they are written.
    pub fn show_with(&self, wishes: Wishes, rules: &str) {
        // GTK puts tooltips beside the content of the window.
        let tokens = tokens::css(wishes, &format!(".{ROOT}, tooltip"));
        self.provider
            .load_from_string(&format!("{tokens}\n{rules}"));
    }
}
