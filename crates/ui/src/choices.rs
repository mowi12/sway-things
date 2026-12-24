// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! GTK's drop-down with a text that fades into the next one when that is chosen, while its width
//! goes along.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{glib, pango};

use crate::appear::appear_below;
use crate::swap::{Swap, Way};

/// How many characters of a choice the list shows in full.
const LONG: usize = 48;

/// The class of the row with the choice that is in effect.
const PICKED: &str = "st-picked";

/// Lets the text of `dropdown`, which has a list of strings, fade into the next one. A drop-down that
/// expands takes the room it gets, any other is as wide as its text.
///
/// In CSS it is `dropdown`, and the row in effect has `.st-choice.st-picked`.
pub fn choices(dropdown: &gtk::DropDown) {
    dropdown.set_factory(Some(&button(dropdown)));
    dropdown.set_list_factory(Some(&rows(dropdown)));
    appear_below(dropdown);
}

fn text_of(item: &gtk::ListItem) -> glib::GString {
    let text = item.item().and_downcast::<gtk::StringObject>();
    text.map_or_else(glib::GString::default, |text| text.string())
}

/// The text on the button, which is one item that shows another choice each time.
fn button(dropdown: &gtk::DropDown) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    let shown: Rc<glib::WeakRef<Swap>> = Rc::default();
    let fill = |text: &Swap, dropdown: &gtk::DropDown| {
        text.set_fills(dropdown.hexpands());
        text.set_hexpand(dropdown.hexpands());
        text.queue_resize();
    };
    dropdown.connect_hexpand_notify(glib::clone!(
        #[strong]
        shown,
        move |dropdown| {
            if let Some(text) = shown.upgrade() {
                fill(&text, dropdown);
            }
        }
    ));
    factory.connect_setup(glib::clone!(
        #[weak]
        dropdown,
        move |_, item| {
            if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
                let text = Swap::default();
                fill(&text, &dropdown);
                shown.set(Some(&text));
                item.set_child(Some(&text));
            }
        }
    ));
    factory.connect_bind(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        if let Some(text) = item.child().and_downcast::<Swap>() {
            text.show_text(&text_of(item), None, Way::Fade);
        }
    });
    factory
}

/// The rows of the list, with a tick at the one in effect.
fn rows(dropdown: &gtk::DropDown) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    let all: Rc<RefCell<Vec<glib::WeakRef<gtk::ListItem>>>> = Rc::default();
    let mark = |item: &gtk::ListItem, dropdown: &gtk::DropDown| {
        let is_picked = item.item().is_some() && item.item() == dropdown.selected_item();
        if let Some(row) = item.child() {
            if is_picked {
                row.add_css_class(PICKED);
            } else {
                row.remove_css_class(PICKED);
            }
        }
    };
    factory.connect_setup(glib::clone!(
        #[strong]
        all,
        move |_, item| {
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            let text = gtk::Label::builder().xalign(0.0).hexpand(true).build();
            let tick = gtk::Image::from_icon_name("object-select-symbolic");
            tick.set_accessible_role(gtk::AccessibleRole::Presentation);
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            row.add_css_class("st-choice");
            row.append(&text);
            row.append(&tick);
            item.set_child(Some(&row));
            all.borrow_mut().push(item.downgrade());
        }
    ));
    factory.connect_bind(glib::clone!(
        #[weak]
        dropdown,
        move |_, item| {
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            let text = item.child().and_then(|row| row.first_child());
            if let Some(text) = text.and_downcast::<gtk::Label>() {
                let says = text_of(item);
                // The list is as wide as its longest text, however narrow the button is. Only what
                // is far too long is cut off.
                if says.chars().count() > LONG {
                    text.set_ellipsize(pango::EllipsizeMode::End);
                    text.set_width_chars(i32::try_from(LONG).unwrap_or(-1));
                } else {
                    text.set_ellipsize(pango::EllipsizeMode::None);
                    text.set_width_chars(-1);
                }
                text.set_label(&says);
            }
            mark(item, &dropdown);
        }
    ));
    dropdown.connect_selected_item_notify(move |dropdown| {
        let mut all = all.borrow_mut();
        all.retain(|item| item.upgrade().is_some());
        for item in all.iter().filter_map(glib::WeakRef::upgrade) {
            mark(&item, dropdown);
        }
    });
    factory
}
