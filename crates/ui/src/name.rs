// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A name that a click turns into a field, and a button for a single emoji.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib, pango};

use crate::appear::open_inward;
use crate::field::Field;
use crate::glyph::Shape;
use crate::{Glyph, motion};

/// How wide a name is at least and at most, and its cursor, in pixels.
const LEAST: i32 = 8;
const MOST: i32 = 280;
const CURSOR: i32 = 3;

/// The names of the button beside a [`name`], translated by the caller.
#[derive(Debug, Clone)]
pub struct Names {
    /// What a click does while it is a text.
    pub change: String,
    /// What it does while it is a field.
    pub done: String,
}

/// `text` with a pen at its end. A click on either turns it into a field. Enter, or a click
/// elsewhere, takes the name, and Escape keeps the old one. Meanwhile the pen is the arrow of the
/// Enter key, and a tick follows once the name is another one. GTK's label in it tells about the
/// change: its `editing` and its `text`.
///
/// In CSS it is `.st-name-field`, with `.editing` while it is a field and `.st-saved` while the
/// tick shows.
pub fn name(text: &gtk::EditableLabel, names: Names) -> Field {
    let pen = Glyph::new(Shape::Pen, 0.0);
    let button = gtk::Button::builder()
        .child(&pen)
        .focus_on_click(false)
        .valign(gtk::Align::Center)
        .build();
    button.add_css_class("flat");
    button.add_css_class("image-button");
    // The text itself can be reached with Tab.
    button.set_focusable(false);
    text.set_hexpand(true);
    // As wide as its text, which ends at the pen.
    text.set_alignment(1.0);
    if let Some(label) = label_in(text.upcast_ref()) {
        label.set_xalign(1.0);
        label.set_ellipsize(pango::EllipsizeMode::End);
    }
    text.set_width_chars(1);
    text.set_max_width_chars(1);
    fit(text);
    text.connect_changed(fit);
    // Only now its font is known.
    text.connect_map(fit);
    let whole = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    whole.add_css_class("st-name-field");
    whole.append(text);
    whole.append(&button);
    let before = RefCell::new(text.text());
    // Counts the changes, so that the end of an old tick doesn't disturb a new one.
    let round = Rc::new(Cell::new(0_u32));
    let follow = glib::clone!(
        #[weak]
        whole,
        #[weak]
        button,
        #[weak]
        pen,
        move |text: &gtk::EditableLabel| {
            let edits = text.is_editing();
            round.set(round.get().wrapping_add(1));
            whole.remove_css_class("st-saved");
            let name = if edits { &names.done } else { &names.change };
            button.set_tooltip_text(Some(name));
            button.update_property(&[gtk::accessible::Property::Label(name)]);
            if edits {
                before.replace(text.text());
                whole.add_css_class("editing");
                pen.set_level(-1.0);
                return;
            }
            whole.remove_css_class("editing");
            if text.text() == *before.borrow() {
                pen.set_level(0.0);
                return;
            }
            whole.add_css_class("st-saved");
            pen.set_level(-2.0);
            let (mine, round) = (round.get(), Rc::clone(&round));
            glib::timeout_add_local_once(motion::SAID.mul_f64(motion::slowdown()), move || {
                if round.get() == mine {
                    whole.remove_css_class("st-saved");
                    // The same tick, from which the way to the pen is the short one.
                    pen.place(1.0);
                    pen.set_level(0.0);
                }
            });
        }
    );
    follow(text);
    text.connect_editing_notify(follow);
    button.connect_clicked(glib::clone!(
        #[weak]
        text,
        move |_| {
            if text.is_editing() {
                text.stop_editing(true);
            } else {
                text.start_editing();
            }
        }
    ));
    let field = Field::new(&whole);
    field.set_halign(gtk::Align::End);
    // The focus goes back to the label, whichever way the name was taken.
    text.connect_editing_notify(glib::clone!(
        #[weak]
        field,
        move |text| field.set_taken(!text.is_editing())
    ));
    field
}

/// Makes `text` as wide as what it says, within limits.
fn fit(text: &gtk::EditableLabel) {
    let (wide, _) = text
        .create_pango_layout(Some(text.text().as_str()))
        .pixel_size();
    // With room for the cursor behind it.
    text.set_width_request((wide + CURSOR).clamp(LEAST, MOST));
}

/// The label that GTK shows while the text isn't edited.
fn label_in(widget: &gtk::Widget) -> Option<gtk::Label> {
    let mut child = widget.first_child();
    while let Some(part) = child {
        if !part.is::<gtk::Popover>() {
            let found = part.clone().downcast().ok().or_else(|| label_in(&part));
            if found.is_some() {
                return found;
            }
        }
        child = part.next_sibling();
    }
    None
}

/// A button with one emoji, which opens GTK's list of them. Without one it shows a faint face.
/// Calls `picked` with the emoji the user picks, or with nothing once they take it away: with the
/// button `none` below the list, or with Delete on this one.
///
/// In CSS it is `menubutton.st-emoji-button`.
pub fn emoji_button(
    name: &str,
    none: &str,
    emoji: Option<&str>,
    picked: impl Fn(Option<&str>) + 'static,
) -> gtk::MenuButton {
    let list = gtk::EmojiChooser::new();
    let button = gtk::MenuButton::builder().popover(&list).build();
    button.add_css_class("st-emoji-button");
    open_inward(&button);
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    let picked = Rc::new(picked);
    let clear = gtk::Button::with_label(none);
    clear.add_css_class(CLEARS);
    if let Some(inside) = list.child().and_downcast::<gtk::Box>() {
        inside.append(&clear);
    }
    show_emoji(&button, emoji);
    list.connect_emoji_picked(glib::clone!(
        #[weak]
        button,
        #[strong]
        picked,
        move |_, emoji| {
            show_emoji(&button, Some(emoji));
            picked(Some(emoji));
        }
    ));
    let take_away = glib::clone!(
        #[weak]
        button,
        move || {
            button.popdown();
            show_emoji(&button, None);
            picked(None);
        }
    );
    let clicked = take_away.clone();
    clear.connect_clicked(move |_| clicked());
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(glib::clone!(
        #[weak]
        button,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, _| {
            // Not while the list is open, where it changes the search.
            let is_closed = button.popover().is_none_or(|list| !list.is_visible());
            let takes = matches!(key, gdk::Key::Delete | gdk::Key::BackSpace);
            if is_closed && takes && button.child().is_some_and(|shown| shown.is::<gtk::Label>()) {
                take_away();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        }
    ));
    button.add_controller(keys);
    button
}

/// The class of the button that takes the emoji away.
const CLEARS: &str = "st-no-emoji";

/// Shows another emoji on a button made by [`emoji_button`], or none.
pub fn show_emoji(button: &gtk::MenuButton, emoji: Option<&str>) {
    let inside = button.popover().and_then(|list| list.child());
    let clear = inside.and_then(|inside| inside.last_child());
    if let Some(clear) = clear.filter(|clear| clear.has_css_class(CLEARS)) {
        clear.set_visible(emoji.is_some());
    }
    // A new child each time: so it pops in.
    let shown: gtk::Widget = if let Some(emoji) = emoji {
        let label = gtk::Label::new(Some(emoji));
        let size = pango::AttrList::new();
        size.insert(pango::AttrFloat::new_scale(1.3));
        label.set_attributes(Some(&size));
        label.upcast()
    } else {
        let face = gtk::Image::from_icon_name("face-smile-symbolic");
        face.add_css_class("st-dim");
        face.upcast()
    };
    shown.set_halign(gtk::Align::Center);
    if button.child().is_some() {
        shown.add_css_class("st-pops");
    }
    button.set_child(Some(&shown));
    let text = emoji.unwrap_or_default();
    button.update_property(&[gtk::accessible::Property::Description(text)]);
}
