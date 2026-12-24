// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Tabs with a line that glides below them, and their pages.

use gtk::prelude::*;

use crate::{Pages, Segments};

/// Tabs and their pages, for a page that puts them in place itself: the tabs as [`Segments`], of
/// which [`Segments::pick`] shows another page, and the pages that follow them.
pub fn tabs_and_pages(pages: &[(&str, &gtk::Widget)]) -> (Segments, Pages) {
    let names: Vec<&str> = pages.iter().map(|(name, _)| *name).collect();
    let bar = Segments::tabs(&names);
    let pages: Vec<&gtk::Widget> = pages.iter().map(|(_, page)| *page).collect();
    let pages = Pages::new(&pages);
    pages.set_head(&bar);
    let shown = pages.clone();
    bar.connect_picked(move |_, index| shown.show_page(index));
    (bar, pages)
}

/// `pages` with their names as tabs above them, the first one shown.
///
/// In CSS the tabs are `st-segments.st-tabs`.
pub fn tabs(pages: &[(&str, &gtk::Widget)]) -> gtk::Box {
    let (bar, pages) = tabs_and_pages(pages);
    let whole = gtk::Box::new(gtk::Orientation::Vertical, 0);
    whole.append(&bar);
    whole.append(&pages);
    whole
}
