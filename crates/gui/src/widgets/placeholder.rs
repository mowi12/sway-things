// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The body of a page that isn't built yet.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use crate::i18n::{Rich, msg, tr};
use crate::style;

mod imp {
    use std::cell::RefCell;

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    #[derive(Debug)]
    pub struct Placeholder {
        pub icon: gtk::Image,
        pub title: gtk::Label,
        pub text: gtk::Label,
        /// The command below the text, if one helps.
        pub command: RefCell<Option<super::super::CopyBlock>>,
    }

    impl Default for Placeholder {
        fn default() -> Self {
            Self {
                // Decorative: the title says it all.
                icon: gtk::Image::builder()
                    .accessible_role(gtk::AccessibleRole::Presentation)
                    .build(),
                title: gtk::Label::builder()
                    .accessible_role(gtk::AccessibleRole::Heading)
                    .build(),
                text: gtk::Label::default(),
                command: RefCell::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Placeholder {
        const NAME: &'static str = "StPlaceholder";
        type Type = super::Placeholder;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-placeholder");
            klass.set_layout_manager_type::<gtk::BoxLayout>();
            klass.set_accessible_role(gtk::AccessibleRole::Group);
        }
    }

    impl ObjectImpl for Placeholder {
        fn constructed(&self) {
            self.parent_constructed();
            let placeholder = self.obj();
            if let Some(layout) = placeholder
                .layout_manager()
                .and_downcast::<gtk::BoxLayout>()
            {
                layout.set_orientation(gtk::Orientation::Vertical);
                layout.set_spacing(6);
            }
            self.icon.set_parent(&*placeholder);
            self.title.set_parent(&*placeholder);
            self.text.set_parent(&*placeholder);
        }

        fn dispose(&self) {
            self.icon.unparent();
            self.title.unparent();
            self.text.unparent();
            if let Some(command) = self.command.take() {
                command.widget().unparent();
            }
        }
    }

    impl WidgetImpl for Placeholder {}
}

glib::wrapper! {
    /// A centered icon, title and explanation in place of a page's content.
    pub struct Placeholder(ObjectSubclass<imp::Placeholder>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Placeholder {
    /// A placeholder in place of a page's content with an icon, `title` and an explanation.
    pub fn new(icon_name: &str, title: &str, text: impl Into<Rich>) -> Self {
        let placeholder: Self = glib::Object::new();
        placeholder.set_valign(gtk::Align::Start);
        placeholder.add_css_class("st-empty");
        let imp = placeholder.imp();
        imp.title.add_css_class("st-empty-title");
        imp.text.add_css_class(style::DIM);
        for label in [&imp.title, &imp.text] {
            crate::widgets::text::wrap_centered(label);
        }
        placeholder.set(icon_name, title, text);
        placeholder
    }

    /// A page's placeholder for what failed: the error sign, `title` and `text`, which says why.
    pub fn failed(title: &str, text: impl Into<Rich>) -> Self {
        Self::new("dialog-error-symbolic", title, text)
    }

    /// Shows the icon `icon_name`, `title` and `text`.
    pub fn set(&self, icon_name: &str, title: &str, text: impl Into<Rich>) {
        let imp = self.imp();
        imp.icon.set_icon_name(Some(icon_name));
        imp.title.set_text(title);
        super::verbatim::set(&imp.text, text);
    }

    /// Adds `command`, to copy and run in a terminal, below the text: for a page that shows
    /// something once the user ran it.
    pub fn add_command(&self, command: &str) {
        let block = super::CopyBlock::command(command);
        block.widget().set_margin_top(6);
        block.widget().set_parent(self);
        if let Some(old) = self.imp().command.replace(Some(block)) {
            old.widget().unparent();
        }
    }

    /// Shows this placeholder in `slot` instead of what it holds. A placeholder there that says the
    /// same stays, so a page that looks again every few seconds doesn't take the focus or the
    /// _Copied_ from its copy button. Whether `slot` changed.
    pub fn replace_in(&self, slot: &gtk::Box) -> bool {
        let says = |placeholder: &Self| {
            let command = placeholder.imp().command.borrow();
            (
                command.as_ref().map(super::CopyBlock::text),
                placeholder.imp().icon.icon_name(),
                super::list::labels_in(placeholder.upcast_ref()),
            )
        };
        let old = slot.first_child().and_downcast::<Self>();
        if old.is_some_and(|old| says(&old) == says(self)) {
            return false;
        }
        while let Some(child) = slot.first_child() {
            slot.remove(&child);
        }
        self.set_hexpand(true);
        slot.append(self);
        true
    }

    /// The placeholder for a page that isn't built yet.
    pub fn unbuilt() -> Self {
        Self::new(
            "emblem-system-symbolic",
            tr(msg!("Not built yet")),
            tr(msg!(
                "This page is planned for a later version of Sway Things"
            )),
        )
    }
}
