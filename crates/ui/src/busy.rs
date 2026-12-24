// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The ring of a control that waits, alone: beside a text that names what is being done.

use gtk::glib;

mod imp {
    use std::cell::Cell;

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use crate::motion::{self, Ticker};
    use crate::ring::{self, Ring};

    #[derive(Default)]
    pub struct Busy {
        ticker: Ticker,
        turned: Cell<f64>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Busy {
        const NAME: &'static str = "StBusy";
        type Type = super::Busy;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-busy");
            // The text beside it says it.
            klass.set_accessible_role(gtk::AccessibleRole::Presentation);
        }
    }

    impl ObjectImpl for Busy {}

    impl WidgetImpl for Busy {
        fn map(&self) {
            self.parent_map();
            let busy = self.obj();
            if !motion::enabled(&*busy) {
                return;
            }
            self.ticker.run(&*busy, |busy, passed| {
                let imp = busy.imp();
                let turn = passed.as_secs_f64() / motion::TURN.as_secs_f64();
                imp.turned.set((imp.turned.get() + turn).rem_euclid(1.0));
                busy.queue_draw();
                if busy.is_mapped() && motion::enabled(busy) {
                    glib::ControlFlow::Continue
                } else {
                    glib::ControlFlow::Break
                }
            });
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let busy = self.obj();
            let (width, height) = (f64::from(busy.width()), f64::from(busy.height()));
            let center = (width / 2.0, height / 2.0);
            let radius = width.min(height) / 2.0;
            if !motion::enabled(&*busy) {
                ring::draw_still(snapshot, center, radius, &busy.color());
                return;
            }
            Ring {
                center,
                dot: radius,
                opened: radius,
                open: 1.0,
                turned: self.turned.get(),
            }
            .draw(snapshot, &busy.color());
        }
    }
}

glib::wrapper! {
    /// The ring. In CSS it is `st-busy`, and `color` is its color.
    pub struct Busy(ObjectSubclass<imp::Busy>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Busy {
    fn default() -> Self {
        glib::Object::new()
    }
}
