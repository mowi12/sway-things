// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Menus, lists of choices and dialogs that fade in with a slight rise, and small parts that fade
//! in where they are.

use gtk::glib;
use gtk::prelude::*;

/// Has `widget` appear with a movement each time it is shown: it gets the class `st-appear` then.
pub fn appear(widget: &impl IsA<gtk::Widget>) {
    widget.connect_map(|widget| widget.add_css_class("st-appear"));
    widget.connect_unmap(|widget| widget.remove_css_class("st-appear"));
}

/// Has `widget`, a small part of something that is seen already, fade in when it is shown there: it
/// gets the class `st-fades-in` then. It comes with its page without a movement.
pub fn fades_in(widget: &impl IsA<gtk::Widget>) {
    widget.connect_visible_notify(|widget| {
        if widget.get_visible() && widget.parent().is_some_and(|around| around.is_mapped()) {
            widget.add_css_class("st-fades-in");
        }
    });
    widget.connect_unmap(|widget| widget.remove_css_class("st-fades-in"));
}

/// Has the list of `choices` appear with a movement each time it opens, within the window.
pub(crate) fn appear_below(choices: &gtk::DropDown) {
    let mut list = None;
    let mut button = None;
    let mut part = choices.first_child();
    while let Some(widget) = part {
        part = widget.next_sibling();
        match widget.downcast::<gtk::Popover>() {
            Ok(popover) => list = Some(popover),
            Err(widget) => button = button.or(Some(widget)),
        }
    }
    let (Some(list), Some(button)) = (list, button) else {
        return;
    };
    appear(&list);
    line_up(&button, &list);
}

/// Has the popover of `button` open to the side of the window that has more room.
pub fn open_inward(button: &gtk::MenuButton) {
    if let (Some(inside), Some(popover)) = (button.first_child(), button.popover()) {
        line_up(&inside, &popover);
    }
}

fn line_up(button: &gtk::Widget, list: &impl IsA<gtk::Popover>) {
    let list = list.as_ref();
    // The button is checked right before the list opens. Later, the list would jump.
    button.connect_state_flags_changed(glib::clone!(
        #[weak]
        list,
        move |button, before| {
            let checked = gtk::StateFlags::CHECKED;
            if button.state_flags().contains(checked) && !before.contains(checked) {
                list.set_halign(side_with_room(button));
            }
        }
    ));
}

/// The side of `button` that what opens from it lines up with, so that it grows to where the
/// window has more room. It is left or right, whatever the direction of the text.
fn side_with_room(button: &gtk::Widget) -> gtk::Align {
    let window = button.root();
    let middle = window.as_ref().and_then(|window| {
        let bounds = button.compute_bounds(window)?;
        Some(f64::from(bounds.center().x()) / f64::from(window.width().max(1)))
    });
    if middle.is_some_and(|middle| middle > 0.5) {
        gtk::Align::End
    } else {
        gtk::Align::Start
    }
}
