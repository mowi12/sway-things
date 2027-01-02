// SPDX-FileCopyrightText: 2027 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A thing in a list that is known by how it looks, such as a bar used before: a picture over the
//! whole width, and below it what it is called, more about it, and a button.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use crate::Row;

mod imp {
    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use crate::Row;

    #[derive(Debug)]
    pub struct PictureRow {
        /// Where the picture goes.
        pub frame: gtk::Box,
        pub row: Row,
    }

    impl Default for PictureRow {
        fn default() -> Self {
            Self {
                // The texts say what it is.
                frame: gtk::Box::builder()
                    .accessible_role(gtk::AccessibleRole::Presentation)
                    .can_target(false)
                    .can_focus(false)
                    .overflow(gtk::Overflow::Hidden)
                    .build(),
                row: Row::item(""),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PictureRow {
        const NAME: &'static str = "StPictureRow";
        type Type = super::PictureRow;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-picture-row");
            klass.set_layout_manager_type::<gtk::BoxLayout>();
            klass.set_accessible_role(gtk::AccessibleRole::Group);
        }
    }

    impl ObjectImpl for PictureRow {
        fn constructed(&self) {
            self.parent_constructed();
            let whole = self.obj();
            if let Some(layout) = whole.layout_manager().and_downcast::<gtk::BoxLayout>() {
                layout.set_orientation(gtk::Orientation::Vertical);
            }
            self.frame.add_css_class("st-picture");
            self.frame.set_parent(&*whole);
            self.row.set_parent(&*whole);
            let title: &gtk::Accessible = self.row.title().upcast_ref();
            whole.update_relation(&[gtk::accessible::Relation::LabelledBy(&[title])]);
        }

        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for PictureRow {}
}

glib::wrapper! {
    /// The picture with the texts and the button below it. In CSS it is `st-picture-row`, and the
    /// place of its picture `.st-picture`.
    pub struct PictureRow(ObjectSubclass<imp::PictureRow>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl PictureRow {
    /// A row called `title`, with `text` below the title and `button` at the end. Its picture is an
    /// empty place until [`set_picture`](Self::set_picture).
    pub fn new(title: &str, text: &str, button: &gtk::Button) -> Self {
        let whole: Self = glib::Object::new();
        let row = &whole.imp().row;
        row.title().set_text(title);
        Row::say(row.hint(), text);
        button.set_valign(gtk::Align::Center);
        row.controls().append(button);
        // Every row has the same button: which one it is for.
        let title: &gtk::Accessible = row.title().upcast_ref();
        button.update_relation(&[gtk::accessible::Relation::DescribedBy(&[title])]);
        whole
    }

    /// Shows `picture`, over the whole width. It takes no clicks and no focus, whatever it is made of.
    pub fn set_picture(&self, picture: &impl IsA<gtk::Widget>) {
        let frame = &self.imp().frame;
        while let Some(old) = frame.first_child() {
            frame.remove(&old);
        }
        picture.set_hexpand(true);
        frame.append(picture);
    }
}
