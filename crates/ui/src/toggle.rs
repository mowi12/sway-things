// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A button that stays pressed while what it stands for is on, such as the mute button beside a
//! volume. What it shows is a picture, so it needs a name. A setting with a text beside it is a
//! [`Switch`](crate::Switch) instead.

use gtk::glib;
use gtk::prelude::*;

mod imp {
    use gtk::glib;
    use gtk::subclass::prelude::*;

    #[derive(Default)]
    pub struct Toggle {}

    #[glib::object_subclass]
    impl ObjectSubclass for Toggle {
        const NAME: &'static str = "StToggle";
        type Type = super::Toggle;
        type ParentType = gtk::ToggleButton;
    }

    impl ObjectImpl for Toggle {}
    impl WidgetImpl for Toggle {}
    impl ButtonImpl for Toggle {}
    impl ToggleButtonImpl for Toggle {}
}

glib::wrapper! {
    /// A button that stays pressed. In CSS it is a `button`, with `:checked` while it is on.
    pub struct Toggle(ObjectSubclass<imp::Toggle>)
        @extends gtk::ToggleButton, gtk::Button, gtk::Widget,
        @implements gtk::Accessible, gtk::Actionable, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Toggle {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl Toggle {
    /// A button named `name` for screen readers, which shows `child`.
    pub fn new(name: &str, child: &impl IsA<gtk::Widget>) -> Self {
        let toggle = Self::default();
        toggle.set_child(Some(child));
        toggle.set_name_for_readers(name);
        toggle
    }

    /// Names it `name` for screen readers. Whether it is on they hear beside that, so the name
    /// stays the same.
    pub fn set_name_for_readers(&self, name: &str) {
        self.update_property(&[gtk::accessible::Property::Label(name)]);
    }
}
