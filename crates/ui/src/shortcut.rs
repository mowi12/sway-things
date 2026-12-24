// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A button that shows a shortcut, and waits for the keys of a new one after a click.
//!
//! It only shows: which keys count, and what they do, is up to the caller.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use crate::tip::keys;

mod imp {
    use std::cell::Cell;

    use gtk::glib;
    use gtk::subclass::prelude::*;

    #[derive(Default)]
    pub struct Shortcut {
        pub listens: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Shortcut {
        const NAME: &'static str = "StShortcut";
        type Type = super::Shortcut;
        type ParentType = gtk::Button;
    }

    impl ObjectImpl for Shortcut {}
    impl WidgetImpl for Shortcut {}
    impl ButtonImpl for Shortcut {}
}

glib::wrapper! {
    /// The button, with nothing around its keys until the pointer comes. In CSS it is
    /// `button.st-shortcut`, with `.st-listening` while it waits.
    pub struct Shortcut(ObjectSubclass<imp::Shortcut>)
        @extends gtk::Button, gtk::Widget,
        @implements gtk::Accessible, gtk::Actionable, gtk::Buildable, gtk::ConstraintTarget;
}

impl Shortcut {
    /// A button named `name` with the `names` of the keys that are pressed together.
    pub fn new(name: &str, names: &[&str]) -> Self {
        let shortcut: Self = glib::Object::new();
        shortcut.add_css_class("st-shortcut");
        shortcut.update_property(&[gtk::accessible::Property::Label(name)]);
        shortcut.show_keys(names);
        shortcut
    }

    /// Shows the keys, which come in one after the other if it waited for them.
    pub fn show_keys(&self, names: &[&str]) {
        let waited = self.imp().listens.replace(false);
        self.remove_css_class("st-listening");
        let shown = keys(names);
        shown.set_halign(gtk::Align::Center);
        if waited {
            shown.add_css_class("st-appear");
        }
        self.set_child(Some(&shown));
        let text = names.join("+");
        self.update_property(&[gtk::accessible::Property::Description(&text)]);
    }

    /// Waits for keys, and says `text` meanwhile.
    pub fn listen(&self, text: &str) {
        self.imp().listens.set(true);
        self.add_css_class("st-listening");
        self.set_child(Some(&gtk::Label::new(Some(text))));
        self.announce(text, gtk::AccessibleAnnouncementPriority::Medium);
    }

    /// Whether it waits.
    pub fn listens(&self) -> bool {
        self.imp().listens.get()
    }
}
