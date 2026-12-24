// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A check box whose tick draws itself: it starts as a dot and stretches into the tick. Going off,
//! it runs out the same way it came, so the line never turns back.

use gtk::glib;
use gtk::subclass::prelude::*;

mod tick {
    //! The box with the tick.

    use std::cell::Cell;

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{glib, graphene, gsk};

    use crate::motion::{self, Spring, Ticker};

    /// The width of the line, of the height of the box.
    const LINE: f32 = 0.12;

    /// The length from which on the line gets thinner, of the whole tick.
    const TAPER: f64 = 0.35;

    pub struct Tick {
        /// How far the front of the line is, and how far its end has followed.
        front: Cell<Spring>,
        end: Cell<Spring>,
        /// A line instead of a tick: some of what it stands for is on.
        pub mixed: Cell<bool>,
        ticker: Ticker,
    }

    impl Default for Tick {
        fn default() -> Self {
            Self {
                front: Cell::new(Spring::new(0.0, motion::LEAD)),
                end: Cell::new(Spring::new(0.0, motion::LEAD)),
                mixed: Cell::default(),
                ticker: Ticker::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Tick {
        const NAME: &'static str = "StTick";
        type Type = super::Tick;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-tick");
            klass.set_accessible_role(gtk::AccessibleRole::Presentation);
        }
    }

    impl ObjectImpl for Tick {}

    impl WidgetImpl for Tick {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_precision_loss,
            reason = "the size of a check box in pixels"
        )]
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let tick = self.obj();
            let front = self.front.get().value().clamp(0.0, 1.0);
            let end = self.end.get().value().clamp(0.0, front);
            // It swells and thins out with its length, so it neither pops in nor out.
            let part = ((front - end) / TAPER).min(1.0);
            let weight = (part * part * (3.0 - 2.0 * part)) as f32;
            if weight < 0.01 {
                return;
            }
            let (width, height) = (tick.width() as f32, tick.height() as f32);
            let size = width.min(height);
            let at = |x: f32, y: f32| {
                graphene::Point::new(
                    (width - size) / 2.0 + x * size,
                    (height - size) / 2.0 + y * size,
                )
            };
            let points = if self.mixed.get() {
                vec![at(0.28, 0.5), at(0.72, 0.5)]
            } else {
                vec![at(0.25, 0.53), at(0.43, 0.70), at(0.76, 0.33)]
            };
            let whole = gsk::PathBuilder::new();
            for (index, point) in points.iter().enumerate() {
                if index == 0 {
                    whole.move_to(point.x(), point.y());
                } else {
                    whole.line_to(point.x(), point.y());
                }
            }
            let whole = whole.to_path();
            let measure = gsk::PathMeasure::new(&whole);
            let long = measure.length();
            // A line this short is a dot, with its round ends.
            let front = (front as f32).max(0.02) * long;
            let end = (end as f32 * long).min(front - 0.02 * long);
            let (Some(end), Some(front)) = (measure.point(end), measure.point(front)) else {
                return;
            };
            let part = gsk::PathBuilder::new();
            part.add_segment(&whole, &end, &front);
            let stroke = gsk::Stroke::new(size * LINE * weight);
            stroke.set_line_cap(gsk::LineCap::Round);
            stroke.set_line_join(gsk::LineJoin::Round);
            snapshot.append_stroke(&part.to_path(), &stroke, &tick.color());
        }

        fn unmap(&self) {
            self.arrive();
            self.parent_unmap();
        }
    }

    impl Tick {
        pub fn show(&self, on: bool) {
            let tick = self.obj();
            let (mut front, mut end) = (self.front.get(), self.end.get());
            // Off means that the end has caught up with the front.
            front.aim(1.0);
            end.aim(if on { 0.0 } else { 1.0 });
            self.front.set(front);
            self.end.set(end);
            if !tick.is_mapped() || !motion::enabled(&*tick) {
                self.arrive();
                return;
            }
            self.ticker.run(&*tick, |tick, passed| {
                let imp = tick.imp();
                let (mut front, mut end) = (imp.front.get(), imp.end.get());
                front.step(passed);
                end.step(passed);
                imp.front.set(front);
                imp.end.set(end);
                tick.queue_draw();
                if front.at_rest() && end.at_rest() {
                    imp.arrive();
                    return glib::ControlFlow::Break;
                }
                glib::ControlFlow::Continue
            });
        }

        /// Ends the way at once. What is off starts anew the next time.
        fn arrive(&self) {
            let (mut front, mut end) = (self.front.get(), self.end.get());
            let on = front.target() > end.target();
            front.jump(if on { 1.0 } else { 0.0 });
            end.jump(0.0);
            self.front.set(front);
            self.end.set(end);
            self.obj().queue_draw();
        }
    }
}

glib::wrapper! {
    /// The box of a [`Check`] with its tick.
    pub struct Tick(ObjectSubclass<tick::Tick>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Tick {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl Tick {
    /// Draws the tick, or has it run out.
    pub fn draw(&self, on: bool) {
        self.imp().show(on);
    }
}

mod imp {
    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use super::Tick;

    #[derive(Default)]
    pub struct Check {
        pub tick: Tick,
        pub label: gtk::Label,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Check {
        const NAME: &'static str = "StCheck";
        type Type = super::Check;
        type ParentType = gtk::CheckButton;
    }

    impl ObjectImpl for Check {
        fn constructed(&self) {
            self.parent_constructed();
            let check = self.obj();
            check.add_css_class("st-check");
            // GTK's own box, in whose place the tick is.
            if let Some(indicator) = check.first_child() {
                indicator.set_visible(false);
            }
            self.tick.set_valign(gtk::Align::Center);
            self.label.set_xalign(0.0);
            let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            content.add_css_class("st-check-content");
            content.append(&self.tick);
            content.append(&self.label);
            check.set_child(Some(&content));
            check.update_relation(&[gtk::accessible::Relation::LabelledBy(&[self
                .label
                .upcast_ref()])]);
            check.connect_active_notify(|check| check.imp().follow());
            check.connect_inconsistent_notify(|check| check.imp().follow());
        }
    }

    impl WidgetImpl for Check {}
    impl CheckButtonImpl for Check {}

    impl Check {
        fn follow(&self) {
            let check = self.obj();
            let mixed = check.is_inconsistent();
            let on = check.is_active() || mixed;
            // Going off, it keeps its shape.
            if on {
                self.tick.imp().mixed.set(mixed);
                check.add_css_class("on");
            } else {
                check.remove_css_class("on");
            }
            self.tick.imp().show(on);
        }
    }
}

glib::wrapper! {
    /// A check box with a label. In CSS it is `checkbutton.st-check`, with `on` while it is on,
    /// and its box is `st-tick`.
    pub struct Check(ObjectSubclass<imp::Check>)
        @extends gtk::CheckButton, gtk::Widget,
        @implements gtk::Accessible, gtk::Actionable, gtk::Buildable, gtk::ConstraintTarget;
}

impl Check {
    /// A check box named `label`.
    pub fn new(label: &str) -> Self {
        let check: Self = glib::Object::new();
        check.imp().label.set_text(label);
        check
    }
}
