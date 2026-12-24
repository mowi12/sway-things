// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A radio button: one of a group, of which exactly one is on.

use gtk::glib;
use gtk::prelude::*;

mod imp {
    use gtk::glib;
    use gtk::subclass::prelude::*;

    #[derive(Default)]
    pub struct Radio {}

    #[glib::object_subclass]
    impl ObjectSubclass for Radio {
        const NAME: &'static str = "StRadio";
        type Type = super::Radio;
        type ParentType = gtk::CheckButton;
    }

    impl ObjectImpl for Radio {}
    impl WidgetImpl for Radio {}
    impl CheckButtonImpl for Radio {}
}

glib::wrapper! {
    /// A radio button. In CSS it is a `checkbutton` with a `radio`.
    pub struct Radio(ObjectSubclass<imp::Radio>)
        @extends gtk::CheckButton, gtk::Widget,
        @implements gtk::Accessible, gtk::Actionable, gtk::Buildable, gtk::ConstraintTarget;
}

impl Radio {
    /// A radio button named `label` in the group of `first`; without one it starts a group. An
    /// empty `label` is for a button beside a text of the page's own, which has to name it for
    /// screen readers.
    pub fn new(label: &str, first: Option<&Self>) -> Self {
        let radio: Self = glib::Object::new();
        if !label.is_empty() {
            radio.set_label(Some(label));
        }
        radio.set_group(first);
        radio
    }
}
