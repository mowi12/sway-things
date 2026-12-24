// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! How far a task is or how much there is of something, with its value in words on a tag at the end
//! of the filled part, which travels with it from edge to edge.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

mod imp {
    use std::cell::Cell;

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{glib, graphene, gsk};

    use crate::motion::{self, Spring, Ticker};

    pub struct Meter {
        way: Cell<Spring>,
        ticker: Ticker,
        line: gtk::Box,
        /// The filled part of the line.
        fill: gtk::Box,
        pub tag: gtk::Label,
    }

    impl Default for Meter {
        fn default() -> Self {
            let part = |class: &str| {
                let part = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                part.add_css_class(class);
                part
            };
            Self {
                way: Cell::new(Spring::new(0.0, motion::MOVE)),
                ticker: Ticker::default(),
                line: part("st-line"),
                fill: part("st-fill"),
                tag: gtk::Label::new(None),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Meter {
        const NAME: &'static str = "StMeter";
        type Type = super::Meter;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-meter");
            klass.set_accessible_role(gtk::AccessibleRole::Meter);
        }
    }

    impl ObjectImpl for Meter {
        fn constructed(&self) {
            self.parent_constructed();
            let meter = self.obj();
            meter.set_overflow(gtk::Overflow::Hidden);
            for part in self.parts() {
                part.set_parent(&*meter);
            }
        }

        fn dispose(&self) {
            for part in self.parts() {
                part.unparent();
            }
        }
    }

    impl WidgetImpl for Meter {
        fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let (_, tag, _, _) = self.tag.measure(orientation, -1);
            (tag, tag, -1, -1)
        }

        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_precision_loss,
            reason = "places of the parts of a control in pixels"
        )]
        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            let mirrored = self.obj().direction() == gtk::TextDirection::Rtl;
            let put = |part: &gtk::Widget, start: i32, top: i32, long: i32, high: i32| {
                let (least, _, _, _) = part.measure(gtk::Orientation::Horizontal, -1);
                let long = long.max(least);
                let start = if mirrored {
                    width - start - long
                } else {
                    start
                };
                let place = graphene::Point::new(start as f32, top as f32);
                let place = gsk::Transform::new().translate(&place);
                part.allocate(long, high, -1, Some(place));
            };
            let (_, tag, _, _) = self.tag.measure(gtk::Orientation::Horizontal, -1);
            let (_, thick, _, _) = self.line.measure(gtk::Orientation::Vertical, -1);
            // The tag goes from edge to edge, so it moves with every step.
            let shown = self.way.get().value().clamp(0.0, 1.0);
            let start = (f64::from((width - tag).max(0)) * shown).round() as i32;
            let top = (height - thick) / 2;
            put(self.line.upcast_ref(), 0, top, width, thick);
            put(self.fill.upcast_ref(), 0, top, start + tag / 2, thick);
            if !self.tag.is_visible() {
                self.fill.set_child_visible(start > 0);
                return;
            }
            put(self.tag.upcast_ref(), start, 0, tag, height);
        }

        fn unmap(&self) {
            let mut way = self.way.get();
            way.jump(way.target());
            self.way.set(way);
            self.parent_unmap();
        }
    }

    impl Meter {
        fn parts(&self) -> [&gtk::Widget; 3] {
            [
                self.line.upcast_ref(),
                self.fill.upcast_ref(),
                self.tag.upcast_ref(),
            ]
        }

        /// How much of it is filled once it rests.
        pub fn target(&self) -> f64 {
            self.way.get().target()
        }

        pub fn set(&self, fraction: f64) {
            let meter = self.obj();
            let mut way = self.way.get();
            if !meter.is_mapped() || !motion::enabled(&*meter) {
                way.jump(fraction);
                self.way.set(way);
                meter.queue_allocate();
                return;
            }
            way.aim(fraction);
            self.way.set(way);
            self.ticker.run(&*meter, |meter, passed| {
                let way = &meter.imp().way;
                let mut spring = way.get();
                spring.step(passed);
                way.set(spring);
                meter.queue_allocate();
                if spring.at_rest() {
                    glib::ControlFlow::Break
                } else {
                    glib::ControlFlow::Continue
                }
            });
        }
    }
}

glib::wrapper! {
    /// A meter. In CSS it is `st-meter`, with `.low` for what is almost used up. Its line is
    /// `.st-line`, the filled part of that `.st-fill`, and its tag a `label`.
    pub struct Meter(ObjectSubclass<imp::Meter>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Meter {
    fn default() -> Self {
        Self::new()
    }
}

impl Meter {
    /// An empty meter.
    pub fn new() -> Self {
        let meter: Self = glib::Object::new();
        meter.update_property(&[
            gtk::accessible::Property::ValueMin(0.0),
            gtk::accessible::Property::ValueMax(1.0),
        ]);
        meter
    }

    /// A line without a tag, for a level that changes all the time, such as that of a microphone:
    /// nobody could read its number. In CSS it is `.bare`.
    pub fn bare() -> Self {
        let meter = Self::new();
        meter.add_css_class("bare");
        meter.imp().tag.set_visible(false);
        meter
    }

    /// How much of it is filled, from 0 to 1.
    pub fn fraction(&self) -> f64 {
        self.imp().target()
    }

    /// Shows that `fraction` (0 to 1) of it is filled, which `text` says in words.
    pub fn set(&self, fraction: f64, text: &str) {
        let fraction = fraction.clamp(0.0, 1.0);
        let imp = self.imp();
        imp.tag.set_text(text);
        self.update_property(&[
            gtk::accessible::Property::ValueNow(fraction),
            gtk::accessible::Property::ValueText(text),
        ]);
        imp.set(fraction);
    }
}
