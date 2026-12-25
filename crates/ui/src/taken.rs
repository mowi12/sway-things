// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Enter takes what was typed in a field. The field rests then: its outline opens and its cursor
//! goes, as if the focus had left. The focus stays, so Tab goes on from there, and the next key or
//! a click brings both back.

use gtk::prelude::*;
use gtk::{gdk, glib};

/// The class of a field whose text was taken.
const TAKEN: &str = "st-taken";

/// Calls `taken` with whether the text in `field` was taken, each time the user presses a key or
/// clicks there.
pub(crate) fn follow(field: &impl IsA<gtk::Widget>, taken: impl Fn(bool) + Clone + 'static) {
    let field = field.as_ref();
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let pressed = taken.clone();
    keys.connect_key_pressed(glib::clone!(
        #[weak]
        field,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |keys, key, _, _| {
            let event = keys.current_event();
            let event = event.and_then(|event| event.downcast::<gdk::KeyEvent>().ok());
            let is_modifier = event.is_some_and(|event| event.is_modifier());
            match key {
                gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::ISO_Enter => {
                    // On anything else than a text, Enter begins something.
                    let focus = field.root().and_then(|root| root.focus());
                    pressed(focus.is_some_and(|focus| focus.is::<gtk::Text>()));
                }
                gdk::Key::Tab | gdk::Key::ISO_Left_Tab | gdk::Key::Escape => {}
                _ if is_modifier => {}
                _ => pressed(false),
            }
            glib::Propagation::Proceed
        }
    ));
    field.add_controller(keys);
    let click = gtk::GestureClick::new();
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    click.connect_pressed(move |_, _, _, _| taken(false));
    field.add_controller(click);
}

/// Tells the stylesheet whether the text in `field` was taken.
pub(crate) fn mark(field: &impl IsA<gtk::Widget>, taken: bool) {
    if taken {
        field.add_css_class(TAKEN);
    } else {
        field.remove_css_class(TAKEN);
    }
}
