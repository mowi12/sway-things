// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The rows a page has for the settings of other pages it points to ([`Page::links`]): each
//! shows the setting's title above the name of its page, and opens it there.

use gtk::prelude::*;
use sway_things_core::registry::{Page, Registry};

use crate::i18n::tr;
use crate::widgets::list;

/// The list of the rows of the settings `page` points to, titled `title`. `None` if it points
/// to none.
pub fn list(page: Page, title: &str) -> Option<gtk::ListBox> {
    let keys: Vec<&'static str> = page
        .links()
        .iter()
        .copied()
        .filter(|key| Registry::builtin().get(key).is_some())
        .collect();
    if keys.is_empty() {
        return None;
    }
    let rows = list::section_list(title);
    for key in &keys {
        rows.append(&row(key));
    }
    rows.connect_row_activated(move |rows, row| {
        if let Some(key) = usize::try_from(row.index())
            .ok()
            .and_then(|index| keys.get(index))
        {
            crate::widgets::open_link(rows, key);
        }
    });
    Some(rows)
}

/// The row of the setting `key`: its title above its page's title, and a chevron.
fn row(key: &str) -> gtk::ListBoxRow {
    let setting = Registry::builtin().get(key);
    let title = setting.map_or("", |setting| tr(setting.title()));
    let page = setting.map_or("", |setting| tr(setting.page().title()));
    let title_label = gtk::Label::new(Some(title));
    let page_label = gtk::Label::new(Some(page));
    page_label.add_css_class(crate::style::DIM);
    let line = list::row(&title_label, &page_label, &[list::chevron().upcast_ref()]);
    let item = gtk::ListBoxRow::new();
    item.set_child(Some(&line));
    item.update_property(&[gtk::accessible::Property::Label(&format!(
        "{title}, {page}"
    ))]);
    item
}
