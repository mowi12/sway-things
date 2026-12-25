// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the app tells the user in words: that something failed, may not work or is worth knowing.
//!
//! A message has a [`Kind`], which picks its sign and colors, and a [`Placement`]. It unfolds from
//! what it is about and folds away again. The text keeps the normal color, so the sign and the
//! words say what kind it is, never the color alone.

use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

/// What a message is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    /// A note without a sign.
    #[default]
    Plain,
    /// Worth knowing; nothing is wrong.
    Info,
    /// A suggestion.
    Tip,
    /// Something worked or is as it should be.
    Success,
    /// Something may not work as the user expects.
    Warning,
    /// Something failed.
    Error,
}

impl Kind {
    /// Every kind.
    pub const ALL: [Self; 6] = [
        Self::Plain,
        Self::Info,
        Self::Tip,
        Self::Success,
        Self::Warning,
        Self::Error,
    ];

    /// Its style class.
    pub fn class(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Info => "info",
            Self::Tip => "tip",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }

    /// The icon of its sign, if it has one.
    pub fn icon(self) -> Option<&'static str> {
        match self {
            Self::Plain => None,
            Self::Info => Some("help-about-symbolic"),
            Self::Tip => Some("dialog-information-symbolic"),
            Self::Success => Some("object-select-symbolic"),
            Self::Warning => Some("dialog-warning-symbolic"),
            Self::Error => Some("dialog-error-symbolic"),
        }
    }
}

/// Where a message stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    /// In a card, below the row it is about.
    Row,
    /// Below a field of a form.
    Field,
    /// Between the cards of a page.
    Page,
    /// Above the page.
    Banner,
    /// Over the bottom of the page, for a while.
    Note,
}

impl Placement {
    fn class(self) -> &'static str {
        match self {
            Self::Row => "at-row",
            Self::Field => "at-field",
            Self::Page => "on-page",
            Self::Banner => "banner",
            Self::Note => "note",
        }
    }
}

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};
    use std::sync::OnceLock;

    use gtk::glib;
    use gtk::glib::Properties;
    use gtk::glib::subclass::Signal;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use super::Kind;
    use crate::drain::Drain;
    use crate::unfold::Unfold;

    /// Gives `widget` the focus without scrolling to it, and says whether it took it.
    fn focus_quietly(widget: &gtk::Widget) -> bool {
        let around = std::iter::successors(widget.parent(), WidgetExt::parent);
        let views: Vec<gtk::Viewport> = around
            .filter_map(|part| part.downcast().ok())
            .filter(gtk::Viewport::is_scroll_to_focus)
            .collect();
        for view in &views {
            view.set_scroll_to_focus(false);
        }
        let took = widget.grab_focus();
        for view in &views {
            view.set_scroll_to_focus(true);
        }
        took
    }

    #[derive(Default, Properties)]
    #[properties(wrapper_type = super::Message)]
    pub struct Message {
        /// Whether it is unfolded or on its way there.
        #[property(get = Self::is_open, set = Self::set_open, explicit_notify)]
        open: Cell<bool>,
        pub kind: Cell<Kind>,
        pub sign: gtk::Image,
        pub text: gtk::Label,
        pub buttons: gtk::Box,
        pub close: gtk::Button,
        pub drain: Drain,
        pub unfold: OnceCell<Unfold>,
        /// The control the message explains.
        pub about: glib::WeakRef<gtk::Widget>,
        /// What had the focus last, apart from the message itself.
        came_from: glib::WeakRef<gtk::Widget>,
        /// Listens to where the focus goes in the window.
        watch: RefCell<Option<(glib::WeakRef<gtk::Window>, glib::SignalHandlerId)>>,
        /// The control that has the message as its description now.
        described: RefCell<Option<glib::WeakRef<gtk::Widget>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Message {
        const NAME: &'static str = "StMessage";
        type Type = super::Message;
        type ParentType = gtk::Box;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-message");
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for Message {
        fn signals() -> &'static [Signal] {
            static SIGNALS: OnceLock<Vec<Signal>> = OnceLock::new();
            SIGNALS.get_or_init(|| vec![Signal::builder("dismissed").build()])
        }

        fn constructed(&self) {
            self.parent_constructed();
            let message = self.obj();
            // Decoration: the text says what happened.
            self.sign
                .set_accessible_role(gtk::AccessibleRole::Presentation);
            self.sign.add_css_class("st-sign");
            self.sign.set_valign(gtk::Align::Start);
            self.text.set_wrap(true);
            self.text.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            self.text.set_natural_wrap_mode(gtk::NaturalWrapMode::None);
            self.text.set_xalign(0.0);
            self.text.set_hexpand(true);
            self.text.set_valign(gtk::Align::Center);
            self.buttons.set_valign(gtk::Align::Center);
            self.buttons.set_visible(false);
            self.close.set_icon_name("window-close-symbolic");
            self.close.add_css_class("flat");
            self.close.add_css_class("st-close");
            self.close.set_valign(gtk::Align::Center);
            self.close.set_visible(false);
            self.close.connect_clicked(glib::clone!(
                #[weak]
                message,
                move |_| {
                    message.set_open(false);
                    message.emit_by_name::<()>("dismissed", &[]);
                }
            ));
            self.drain.set_visible(false);
            let body = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            body.add_css_class("st-body");
            body.append(&self.sign);
            body.append(&self.text);
            body.append(&self.buttons);
            body.append(&self.close);
            let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
            frame.add_css_class("st-frame");
            frame.set_overflow(gtk::Overflow::Hidden);
            frame.append(&body);
            frame.append(&self.drain);
            let unfold = Unfold::new(&frame);
            unfold.set_hexpand(true);
            message.append(&unfold);
            self.unfold.get_or_init(|| unfold);
        }
    }

    impl WidgetImpl for Message {
        fn root(&self) {
            self.parent_root();
            let message = self.obj();
            let Some(window) = message.root().and_downcast::<gtk::Window>() else {
                return;
            };
            self.remember(&window);
            let watch = window.connect_focus_widget_notify(glib::clone!(
                #[weak]
                message,
                move |window| message.imp().remember(window)
            ));
            // Weak: the window holds the message, and would stay for good once it closes.
            self.watch.replace(Some((window.downgrade(), watch)));
        }

        fn unroot(&self) {
            if let Some((window, watch)) = self.watch.take() {
                if let Some(window) = window.upgrade() {
                    window.disconnect(watch);
                }
            }
            self.parent_unroot();
        }
    }
    impl BoxImpl for Message {}

    impl Message {
        fn is_open(&self) -> bool {
            self.open.get()
        }

        fn set_open(&self, open: bool) {
            if self.open.replace(open) == open {
                return;
            }
            let message = self.obj();
            if open {
                message.add_css_class("open");
            } else {
                message.remove_css_class("open");
                self.leave();
            }
            self.describe(open);
            if let Some(unfold) = self.unfold.get() {
                unfold.set_open(open);
            }
            message.notify_open();
        }

        /// Notes what has the focus, unless it is a part of the message.
        fn remember(&self, window: &gtk::Window) {
            let focus = gtk::prelude::GtkWindowExt::focus(window);
            if let Some(focus) = focus.filter(|focus| !focus.is_ancestor(&*self.obj())) {
                self.came_from.set(Some(&focus));
            }
        }

        /// Gives the focus back to where it came from, so it isn't lost with the message. The page
        /// stays where it is.
        fn leave(&self) {
            let message = self.obj();
            let Some(window) = message.root().and_downcast::<gtk::Window>() else {
                return;
            };
            let has_focus = gtk::prelude::GtkWindowExt::focus(&window)
                .is_some_and(|focus| focus.is_ancestor(&*message));
            if !has_focus {
                return;
            }
            let before = self
                .came_from
                .upgrade()
                .filter(|before| before.is_mapped() && before.root() == message.root());
            if !before.is_some_and(|before| focus_quietly(&before)) {
                gtk::prelude::GtkWindowExt::set_focus(&window, None::<&gtk::Widget>);
            }
        }

        /// Makes the text the description of the control it is about, for as long as it shows.
        fn describe(&self, open: bool) {
            let old = self.described.take().and_then(|control| control.upgrade());
            if let Some(control) = old {
                control.reset_relation(gtk::AccessibleRelation::DescribedBy);
            }
            let Some(control) = self.about.upgrade().filter(|_| open) else {
                return;
            };
            control.update_relation(&[gtk::accessible::Relation::DescribedBy(&[self
                .text
                .upcast_ref()])]);
            self.described.replace(Some(control.downgrade()));
        }
    }
}

glib::wrapper! {
    /// A message, folded away until it is opened.
    ///
    /// In CSS it is `st-message` with the class of its kind (`error`), that of its placement
    /// (`at-row`) and `open`. Its surface is `.st-frame`, its sign `.st-sign`.
    pub struct Message(ObjectSubclass<imp::Message>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl Message {
    /// A message of `kind` at `placement` with `text`.
    pub fn new(kind: Kind, placement: Placement, text: &str) -> Self {
        let message: Self = glib::Object::new();
        message.add_css_class(placement.class());
        message.imp().text.set_text(text);
        message.set_kind(kind);
        message
    }

    /// Says `text` as a message of `kind`: unfolds it if needed, and screen readers hear it.
    pub fn say(&self, kind: Kind, text: &str) {
        self.set_kind(kind);
        self.set_text(text);
        self.set_open(true);
        if self.is_mapped() {
            self.announce(text, gtk::AccessibleAnnouncementPriority::Medium);
        }
    }

    /// What it is about.
    pub fn kind(&self) -> Kind {
        self.imp().kind.get()
    }

    /// Changes what it is about.
    pub fn set_kind(&self, kind: Kind) {
        let imp = self.imp();
        for other in Kind::ALL {
            self.remove_css_class(other.class());
        }
        self.add_css_class(kind.class());
        imp.kind.set(kind);
        imp.sign.set_icon_name(kind.icon());
        imp.sign.set_visible(kind.icon().is_some());
    }

    /// Its text.
    pub fn text(&self) -> String {
        self.imp().text.text().into()
    }

    /// Changes the text without telling screen readers, for a part that counts.
    pub fn set_text(&self, text: &str) {
        self.imp().text.set_text(text);
    }

    /// Adds `button` at its end, for the next step.
    pub fn add_button(&self, button: &impl IsA<gtk::Widget>) {
        let buttons = &self.imp().buttons;
        buttons.append(button);
        buttons.set_visible(true);
    }

    /// Has the text wrap at the width of what is around, instead of asking for more.
    pub(crate) fn keep_narrow(&self) {
        self.imp().text.set_max_width_chars(1);
    }

    /// Adds a button that closes it, which `label` names.
    pub fn set_closable(&self, label: &str) {
        let close = &self.imp().close;
        close.set_tooltip_text(Some(label));
        close.update_property(&[gtk::accessible::Property::Label(label)]);
        close.set_visible(true);
    }

    /// Makes it the description of `control` for screen readers while it is open.
    pub fn set_about(&self, control: &impl IsA<gtk::Widget>) {
        self.imp().about.set(Some(control.as_ref()));
    }

    /// Shows how `total` runs out, or stops that. The text has to say it as well.
    pub fn count_down(&self, total: Option<Duration>) {
        let drain = &self.imp().drain;
        drain.set_visible(total.is_some());
        drain.run(total);
    }

    /// Calls `dismissed` when the user closes it.
    pub fn connect_dismissed(&self, dismissed: impl Fn(&Self) + 'static) -> glib::SignalHandlerId {
        self.connect_closure(
            "dismissed",
            false,
            glib::closure_local!(move |message: &Self| dismissed(message)),
        )
    }

    /// Whether it is folding or unfolding now.
    pub fn is_moving(&self) -> bool {
        self.imp()
            .unfold
            .get()
            .is_some_and(crate::unfold::Unfold::is_moving)
    }
}
