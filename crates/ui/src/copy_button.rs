// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A button that copies, and says so: its icon gives way to a tick that draws itself.

use std::cell::RefCell;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;

use crate::check::Tick;
use crate::motion;

/// How long the tick stays.
const STAYS: Duration = Duration::from_secs(2);

/// The names of the button, translated by the caller.
#[derive(Debug, Clone)]
pub struct Names {
    /// What a click does.
    pub copy: String,
    /// What is said once it is done.
    pub copied: String,
}

/// A button that calls `copy` when it is clicked.
pub fn copy_button(names: Names, copy: impl Fn(&gtk::Button) + 'static) -> gtk::Button {
    let tick = Tick::default();
    tick.add_css_class("st-copied");
    tick.set_halign(gtk::Align::Center);
    tick.set_valign(gtk::Align::Center);
    let icon = gtk::Image::from_icon_name("edit-copy-symbolic");
    let stack = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::Crossfade)
        .build();
    stack.add_child(&icon);
    stack.add_child(&tick);
    let button = gtk::Button::builder().child(&stack).build();
    button.add_css_class("flat");
    button.add_css_class("image-button");
    let name = |button: &gtk::Button, name: &str| {
        button.set_tooltip_text(Some(name));
        button.update_property(&[gtk::accessible::Property::Label(name)]);
    };
    name(&button, &names.copy);
    let timer: RefCell<Option<glib::SourceId>> = RefCell::default();
    let timer = std::rc::Rc::new(timer);
    button.connect_clicked(move |button| {
        copy(button);
        let time = motion::STATE.mul_f64(motion::slowdown());
        stack.set_transition_duration(u32::try_from(time.as_millis()).unwrap_or(0));
        stack.set_visible_child(&tick);
        tick.draw(true);
        name(button, &names.copied);
        button.announce(&names.copied, gtk::AccessibleAnnouncementPriority::Medium);
        let back = glib::timeout_add_local_once(
            STAYS,
            glib::clone!(
                #[weak]
                button,
                #[weak]
                stack,
                #[weak]
                icon,
                #[weak]
                tick,
                #[strong]
                timer,
                #[strong(rename_to = copy)]
                names.copy,
                move || {
                    timer.take();
                    stack.set_visible_child(&icon);
                    tick.draw(false);
                    name(&button, &copy);
                }
            ),
        );
        if let Some(old) = timer.replace(Some(back)) {
            old.remove();
        }
    });
    button
}
