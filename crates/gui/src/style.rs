// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The style sheet of the app: what its pages need beside the look of the components
//! (`sway-things-ui`), from the same colors and sizes.
//!
//! All of it lies above the user's own `gtk.css`, whose rules for every button or label would
//! change what the app says with them.

use gtk::gdk;

/// The CSS of the app.
pub const CSS: &str = include_str!("style.css");

/// The priority of [`CSS`]: above the look of the components.
const PAGES: u32 = gtk::STYLE_PROVIDER_PRIORITY_USER + 2;
/// The priority of the bar's own colors in its previews.
pub(crate) const PREVIEWS: u32 = PAGES + 1;
/// The priority of the user's own stylesheet for the bar, in the preview that shows it.
pub(crate) const USERS_BAR: u32 = PREVIEWS + 1;

/// The style class for secondary text.
pub const DIM: &str = "st-dim";

/// The style class of a row a deep link points to: tinted with the accent for a moment.
pub const HIGHLIGHT: &str = "st-highlight";

/// Loads the look and the style sheet for the default display. Call it once, after GTK is
/// initialized.
pub fn load() {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    crate::theme::load(&display);
    let provider = gtk::CssProvider::new();
    provider.load_from_string(CSS);
    gtk::style_context_add_provider_for_display(&display, &provider, PAGES);
}
