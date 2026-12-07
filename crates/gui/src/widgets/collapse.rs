// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A part that folds, such as details or more entries. Its title has the chevron at the end,
//! like the header of a section that collapses, so every folding part looks alike.

use gtk::prelude::*;

use crate::style;

/// A folding part titled `title`, folded.
pub fn expander(title: &str) -> gtk::Expander {
    let label = gtk::Label::new(Some(title));
    label.set_xalign(0.0);
    label.set_hexpand(true);
    label.set_wrap(true);
    let chevron = gtk::Image::from_icon_name(icon_name(false));
    chevron.add_css_class(style::DIM);
    chevron.set_accessible_role(gtk::AccessibleRole::Presentation);
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    header.append(&label);
    header.append(&chevron);
    let expander = gtk::Expander::new(None);
    expander.set_label_widget(Some(&header));
    expander.add_css_class("st-expander");
    expander.connect_expanded_notify(move |expander| {
        chevron.set_icon_name(Some(icon_name(expander.is_expanded())));
    });
    expander
}

/// Gives `expander`, made by [`expander`], the title `title`.
pub fn set_title(expander: &gtk::Expander, title: &str) {
    if let Some(label) = expander
        .label_widget()
        .and_then(|header| header.first_child())
        .and_downcast::<gtk::Label>()
    {
        label.set_text(title);
    }
}

/// The name of the chevron's icon while the part is `expanded` or not.
fn icon_name(expanded: bool) -> &'static str {
    if expanded {
        "pan-down-symbolic"
    } else {
        "pan-end-symbolic"
    }
}
