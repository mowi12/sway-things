// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The wheel over a number. On a page that scrolls it passes over many of them, so it only
//! changes the one with the focus, and scrolls the page over every other one.

use gtk::glib;
use gtk::prelude::*;

/// Lets the wheel change `widget` only while the focus is in it. Otherwise what is around it
/// scrolls.
pub(crate) fn needs_focus(widget: &impl IsA<gtk::Widget>) {
    let wheels = wheels(widget);
    let focus = gtk::EventControllerFocus::new();
    let follow = move |focus: &gtk::EventControllerFocus| {
        for (wheel, phase) in &wheels {
            if let Some(wheel) = wheel.upgrade() {
                wheel.set_propagation_phase(if focus.contains_focus() {
                    *phase
                } else {
                    gtk::PropagationPhase::None
                });
            }
        }
    };
    follow(&focus);
    focus.connect_contains_focus_notify(follow);
    widget.add_controller(focus);
}

/// Keeps `widget` itself from hearing the wheel.
pub(crate) fn ignore(widget: &impl IsA<gtk::Widget>) {
    for wheel in wheels(widget)
        .iter()
        .filter_map(|(wheel, _)| wheel.upgrade())
    {
        wheel.set_propagation_phase(gtk::PropagationPhase::None);
    }
}

/// What hears the wheel on `widget`, GTK's own too, and when it does.
fn wheels(
    widget: &impl IsA<gtk::Widget>,
) -> Vec<(
    glib::WeakRef<gtk::EventControllerScroll>,
    gtk::PropagationPhase,
)> {
    let controllers = widget.observe_controllers();
    controllers
        .iter::<glib::Object>()
        .filter_map(|one| one.ok()?.downcast::<gtk::EventControllerScroll>().ok())
        .map(|wheel| (wheel.downgrade(), wheel.propagation_phase()))
        .collect()
}
