// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A number to type, or to change with two buttons that go on while they are held.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;

use crate::field::{Corners, Field};

/// How long a button is held before it goes on by itself.
const HOLD: Duration = Duration::from_millis(400);
/// How long each step takes then.
const REPEAT: Duration = Duration::from_millis(70);
/// The names of the two buttons, translated by the caller.
#[derive(Debug, Clone, Copy)]
pub struct Names<'a> {
    /// Of the button for a smaller number.
    pub less: &'a str,
    /// Of the button for a larger one.
    pub more: &'a str,
}

/// `field` with buttons of our own in the place of GTK's. It keeps what GTK's field can: typing,
/// the arrow keys and, while it has the focus, scrolling.
///
/// In CSS it is `.st-number-field`, and its buttons are `.st-step`.
pub fn number(field: &gtk::SpinButton, names: Names) -> gtk::Box {
    hide_buttons(field);
    crate::wheel::needs_focus(field);
    let [less, more] = [
        ("list-remove-symbolic", names.less, false),
        ("list-add-symbolic", names.more, true),
    ]
    .map(|(sign, name, up)| {
        let button = gtk::Button::from_icon_name(sign);
        button.add_css_class("st-step");
        // The arrow keys do the same in the field, so Tab needs no stop here.
        button.set_focusable(false);
        button.set_tooltip_text(Some(name));
        button.update_property(&[gtk::accessible::Property::Label(name)]);
        steps(&button, field, up);
        button
    });
    let adjustment = field.adjustment();
    let follow = {
        let (less, more) = (less.downgrade(), more.downgrade());
        move |adjustment: &gtk::Adjustment| {
            if let (Some(less), Some(more)) = (less.upgrade(), more.upgrade()) {
                less.set_sensitive(adjustment.value() > adjustment.lower());
                more.set_sensitive(adjustment.value() < adjustment.upper());
            }
        }
    };
    follow(&adjustment);
    adjustment.connect_changed(follow.clone());
    adjustment.connect_value_changed(follow);

    let whole = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    whole.add_css_class("st-number-field");
    whole.append(&Field::with_corners(field, Corners::Left));
    whole.append(&less);
    whole.append(&more);
    // The buttons would still change a number that can't be typed.
    field
        .bind_property("sensitive", &whole, "sensitive")
        .sync_create()
        .build();
    whole
}

/// Takes away GTK's own two buttons of `field`.
pub(crate) fn hide_buttons(field: &gtk::SpinButton) {
    let mut part = field.first_child();
    while let Some(widget) = part {
        if widget.is::<gtk::Button>() {
            widget.set_visible(false);
        }
        part = widget.next_sibling();
    }
}

fn step(field: &gtk::SpinButton, up: bool) {
    let by = field.increments().0;
    // Where it wraps, the first number comes after the last one.
    let way = if up {
        gtk::SpinType::StepForward
    } else {
        gtk::SpinType::StepBackward
    };
    field.spin(way, by);
}

/// Changes `field` with each click on `button`, and on and on while it is held.
pub(crate) fn steps(button: &gtk::Button, field: &gtk::SpinButton, up: bool) {
    let timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::default();
    // Whether it went on by itself: the click at the end of that is no step of its own.
    let went_on = Rc::new(Cell::new(false));
    button.connect_clicked(glib::clone!(
        #[weak]
        field,
        #[strong]
        went_on,
        move |_| {
            if !went_on.take() {
                step(&field, up);
            }
        }
    ));
    button.connect_state_flags_changed(glib::clone!(
        #[weak]
        field,
        move |button, before| {
            let held = button.state_flags().contains(gtk::StateFlags::ACTIVE);
            if held == before.contains(gtk::StateFlags::ACTIVE) {
                return;
            }
            if let Some(timer) = timer.take() {
                timer.remove();
            }
            if !held {
                return;
            }
            went_on.set(false);
            let (field, timer_again, went_on) =
                (field.downgrade(), Rc::clone(&timer), Rc::clone(&went_on));
            let first = glib::timeout_add_local_once(HOLD, move || {
                let again = glib::timeout_add_local(REPEAT, move || {
                    let Some(field) = field.upgrade() else {
                        return glib::ControlFlow::Break;
                    };
                    went_on.set(true);
                    step(&field, up);
                    glib::ControlFlow::Continue
                });
                timer_again.replace(Some(again));
            });
            timer.replace(Some(first));
        }
    ));
}
