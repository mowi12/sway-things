// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Helpers for the rows a page builds itself: one that looks like a setting row, and following
//! the model and a setting row's device.

use gtk::glib;
use gtk::prelude::*;

use super::SettingRow;
use crate::model::Model;
use crate::style;

/// A row of the page's own that looks like a setting row: a title, a subtitle and `control` on
/// the right.
pub fn plain_row(title: &str, subtitle: Option<&str>, control: &impl IsA<gtk::Widget>) -> gtk::Box {
    let texts = gtk::Box::new(gtk::Orientation::Vertical, 3);
    texts.set_hexpand(true);
    texts.set_valign(gtk::Align::Center);
    let title_label = gtk::Label::new(Some(title));
    title_label.add_css_class("st-row-title");
    texts.append(&title_label);
    if let Some(subtitle) = subtitle {
        let subtitle_label = gtk::Label::new(Some(subtitle));
        subtitle_label.add_css_class(style::DIM);
        texts.append(&subtitle_label);
    }
    let mut child = texts.first_child();
    while let Some(widget) = child {
        if let Some(label) = widget.downcast_ref::<gtk::Label>() {
            label.set_xalign(0.0);
            label.set_wrap(true);
            label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        }
        child = widget.next_sibling();
    }
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 24);
    content.add_css_class("st-plain-row");
    content.append(&texts);
    control.as_ref().set_valign(gtk::Align::Center);
    content.append(control);
    content
}

/// Calls `refresh` now, whenever the model changes and when `row` is pointed at another device.
#[track_caller]
pub fn follow(model: &Model, row: &SettingRow, refresh: impl Fn() + 'static) {
    let refresh = std::rc::Rc::new(refresh);
    refresh();
    model.connect_changed(glib::clone!(
        #[strong]
        refresh,
        move |_| refresh()
    ));
    row.connect_device_changed(move |_| refresh());
}
