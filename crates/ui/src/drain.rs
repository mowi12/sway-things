// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A line that gets shorter while time runs out. It only shows the time: whoever starts it also
//! keeps the time and says it in words.

use std::time::{Duration, Instant};

use gtk::glib;
use gtk::subclass::prelude::*;

mod imp {
    use std::cell::{Cell, RefCell};
    use std::time::{Duration, Instant};

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{glib, graphene};

    use crate::motion::{self, Ticker};

    #[derive(Default)]
    pub struct Drain {
        /// When it began, and how long it takes.
        pub run: Cell<Option<(Instant, Duration)>>,
        ticker: Ticker,
        /// Steps it once a second where nothing may move.
        steps: RefCell<Option<glib::SourceId>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Drain {
        const NAME: &'static str = "StDrain";
        type Type = super::Drain;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-drain");
            klass.set_accessible_role(gtk::AccessibleRole::Presentation);
        }
    }

    impl ObjectImpl for Drain {
        fn dispose(&self) {
            self.forget_steps();
        }
    }

    impl WidgetImpl for Drain {
        fn map(&self) {
            self.parent_map();
            self.go();
        }

        fn unmap(&self) {
            self.forget_steps();
            self.parent_unmap();
        }

        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_precision_loss,
            reason = "the size of a line in pixels"
        )]
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let drain = self.obj();
            let Some(left) = self.left() else {
                return;
            };
            let (width, height) = (drain.width() as f32, drain.height() as f32);
            let long = width * left as f32;
            let start = if drain.direction() == gtk::TextDirection::Rtl {
                width - long
            } else {
                0.0
            };
            snapshot.append_color(
                &drain.color(),
                &graphene::Rect::new(start, 0.0, long, height),
            );
        }
    }

    impl Drain {
        /// How much of the time is left, from 1 to 0.
        fn left(&self) -> Option<f64> {
            let (began, total) = self.run.get()?;
            let gone = began.elapsed().as_secs_f64() / total.as_secs_f64().max(0.001);
            (gone < 1.0).then_some(1.0 - gone)
        }

        fn forget_steps(&self) {
            if let Some(steps) = self.steps.take() {
                steps.remove();
            }
        }

        pub fn go(&self) {
            let drain = self.obj();
            drain.queue_draw();
            self.forget_steps();
            if !drain.is_mapped() || self.left().is_none() {
                return;
            }
            if motion::enabled(&*drain) {
                self.ticker.run(&*drain, |drain, _| {
                    drain.queue_draw();
                    if drain.imp().left().is_some() {
                        glib::ControlFlow::Continue
                    } else {
                        glib::ControlFlow::Break
                    }
                });
                return;
            }
            let steps = glib::timeout_add_seconds_local(
                1,
                glib::clone!(
                    #[weak]
                    drain,
                    #[upgrade_or]
                    glib::ControlFlow::Break,
                    move || {
                        drain.queue_draw();
                        if drain.imp().left().is_some() {
                            return glib::ControlFlow::Continue;
                        }
                        drain.imp().steps.take();
                        glib::ControlFlow::Break
                    }
                ),
            );
            self.steps.replace(Some(steps));
        }
    }
}

glib::wrapper! {
    /// The line. In CSS it is `st-drain`, and `color` is its color.
    pub struct Drain(ObjectSubclass<imp::Drain>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Drain {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl Drain {
    /// Starts it at its full length, to be gone after `total`; without one, it stops.
    pub fn run(&self, total: Option<Duration>) {
        self.imp()
            .run
            .set(total.map(|total| (Instant::now(), total)));
        self.imp().go();
    }
}
