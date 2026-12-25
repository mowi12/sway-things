// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A part with a title above it that folds it away and unfolds it again: a section of a page, or
//! details that only some need. The chevron at the end of the title turns with it.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use crate::Unfold;

mod imp {
    use std::cell::OnceCell;
    use std::sync::OnceLock;

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use crate::glyph::Shape;
    use crate::{Glyph, Unfold};

    #[derive(Debug)]
    pub struct Folding {
        pub head: gtk::Button,
        pub title: gtk::Label,
        pub chevron: Glyph,
        pub body: OnceCell<Unfold>,
    }

    impl Default for Folding {
        fn default() -> Self {
            Self {
                head: gtk::Button::new(),
                title: gtk::Label::new(None),
                chevron: Glyph::new(Shape::Chevron, 0.0),
                body: OnceCell::new(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Folding {
        const NAME: &'static str = "StFolding";
        type Type = super::Folding;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-folding");
            klass.set_layout_manager_type::<gtk::BoxLayout>();
        }
    }

    impl ObjectImpl for Folding {
        fn signals() -> &'static [glib::subclass::Signal] {
            static SIGNALS: OnceLock<Vec<glib::subclass::Signal>> = OnceLock::new();
            SIGNALS.get_or_init(|| {
                vec![
                    glib::subclass::Signal::builder("turned")
                        .param_types([bool::static_type(), bool::static_type()])
                        .build(),
                ]
            })
        }

        fn constructed(&self) {
            self.parent_constructed();
            let folding = self.obj();
            if let Some(layout) = folding.layout_manager().and_downcast::<gtk::BoxLayout>() {
                layout.set_orientation(gtk::Orientation::Vertical);
            }
            self.title.set_xalign(0.0);
            self.title.set_wrap(true);
            self.title.set_natural_wrap_mode(gtk::NaturalWrapMode::None);
            self.chevron.set_valign(gtk::Align::Center);
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            line.append(&self.title);
            line.append(&self.chevron);
            self.head.set_child(Some(&line));
            self.head.set_halign(gtk::Align::Start);
            self.head.add_css_class("st-heading-button");
            self.head.set_parent(&*folding);
            self.head.connect_clicked(glib::clone!(
                #[weak]
                folding,
                move |_| folding.turn(!folding.is_open(), true)
            ));
        }

        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Folding {}
}

glib::wrapper! {
    /// A title that folds what is below it. In CSS it is `st-folding`, with `st-detail` for a
    /// part that isn't a section.
    pub struct Folding(ObjectSubclass<imp::Folding>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Folding {
    /// Details titled `title` above `child`, folded.
    pub fn new(title: &str, child: &impl IsA<gtk::Widget>) -> Self {
        let folding: Self = glib::Object::new();
        folding.add_css_class("st-detail");
        folding.set_title(title);
        let body = Unfold::new(child);
        body.set_parent(&folding);
        folding.imp().body.get_or_init(|| body);
        folding.say(false);
        folding
    }

    /// A section of a page titled `title` with `child` below it, unfolded.
    pub fn section(title: &str, child: &impl IsA<gtk::Widget>) -> Self {
        let folding = Self::new(title, child);
        folding.remove_css_class("st-detail");
        folding.set_open_at_once(true);
        folding
    }

    /// Gives it another title.
    pub fn set_title(&self, title: &str) {
        self.imp().title.set_text(title);
    }

    /// Its title.
    pub fn title(&self) -> String {
        self.imp().title.text().into()
    }

    /// The button with its title: a click, Enter or Space folds and unfolds it.
    pub fn head(&self) -> &gtk::Button {
        &self.imp().head
    }

    /// Whether it is unfolded or on its way there.
    pub fn is_open(&self) -> bool {
        self.imp().body.get().is_some_and(Unfold::is_open)
    }

    /// Unfolds it or folds it away.
    pub fn set_open(&self, open: bool) {
        self.turn(open, false);
    }

    /// Like [`set_open`](Self::set_open), without a movement: for something inside that is shown
    /// next, such as the row a link leads to.
    pub fn set_open_at_once(&self, open: bool) {
        self.set_open(open);
        if let Some(body) = self.imp().body.get() {
            body.arrive();
        }
    }

    /// Calls `turned` when it unfolds (`true`) or folds away, and whether the user did it.
    pub fn connect_turned(
        &self,
        turned: impl Fn(&Self, bool, bool) + 'static,
    ) -> glib::SignalHandlerId {
        self.connect_closure(
            "turned",
            false,
            glib::closure_local!(move |folding: &Self, open: bool, by_user: bool| {
                turned(folding, open, by_user);
            }),
        )
    }

    fn turn(&self, open: bool, by_user: bool) {
        let Some(body) = self.imp().body.get() else {
            return;
        };
        if body.is_open() == open {
            return;
        }
        body.set_open(open);
        self.say(open);
        self.emit_by_name::<()>("turned", &[&open, &by_user]);
    }

    /// Shows and tells screen readers whether it is `open`.
    fn say(&self, open: bool) {
        let imp = self.imp();
        imp.chevron.set_level(if open { 1.0 } else { 0.0 });
        imp.head
            .update_state(&[gtk::accessible::State::Expanded(Some(open))]);
    }
}
