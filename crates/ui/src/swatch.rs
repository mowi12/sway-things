// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A small sample of a color. When it is picked it draws in, and a ring closes around it.

use gtk::glib;
use gtk::subclass::prelude::*;
use sway_things_core::command::Color;

mod imp {
    use std::cell::Cell;

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{gdk, glib, graphene, gsk};
    use sway_things_core::command::Color;

    use crate::hsv::rgba;
    use crate::motion::{self, Spring, Ticker};

    /// Which ends of a sample are round. The others touch another sample.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub enum Round {
        /// All corners.
        #[default]
        Both,
        /// Those at the start.
        Start,
        /// Those at the end.
        End,
    }

    /// The side of a square of the pattern behind a color one can see through.
    const SQUARE: f32 = 4.0;

    pub struct Swatch {
        pub color: Cell<Color>,
        pub round: Cell<Round>,
        way: Cell<Spring>,
        ticker: Ticker,
    }

    impl Default for Swatch {
        fn default() -> Self {
            Self {
                color: Cell::new(Color::rgb(0, 0, 0)),
                round: Cell::default(),
                way: Cell::new(Spring::new(0.0, motion::LEAD)),
                ticker: Ticker::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Swatch {
        const NAME: &'static str = "StSwatch";
        type Type = super::Swatch;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-swatch");
            klass.set_accessible_role(gtk::AccessibleRole::Presentation);
        }
    }

    impl ObjectImpl for Swatch {}

    impl WidgetImpl for Swatch {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_precision_loss,
            reason = "pixels of a small control"
        )]
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let swatch = self.obj();
            let (wide, high) = (swatch.width() as f32, swatch.height() as f32);
            let picked = self.way.get().value().clamp(0.0, 1.0) as f32;
            let round = 6.0_f32.min(high / 2.0);
            // `color` is that of the ring.
            let ring = swatch.color();
            if picked > 0.01 {
                let edge = graphene::Rect::new(1.0, 1.0, wide - 2.0, high - 2.0);
                let path = gsk::PathBuilder::new();
                path.add_rounded_rect(&gsk::RoundedRect::from_rect(edge, round - 1.0));
                let path = path.to_path();
                let stroke = gsk::Stroke::new(2.0);
                stroke.set_line_cap(gsk::LineCap::Round);
                let measure = gsk::PathMeasure::new(&path);
                let part = gsk::PathBuilder::new();
                if let (Some(from), Some(to)) =
                    (measure.point(0.0), measure.point(measure.length() * picked))
                {
                    if picked < 0.999 {
                        part.add_segment(&path, &from, &to);
                    } else {
                        part.add_path(&path);
                    }
                }
                snapshot.append_stroke(&part.to_path(), &stroke, &ring);
            }
            let inset = 4.0 * picked;
            let inside = graphene::Rect::new(
                inset,
                inset,
                (wide - 2.0 * inset).max(1.0),
                (high - 2.0 * inset).max(1.0),
            );
            let color = rgba(self.color.get());
            let shape = self.shape(inside, (round - inset * 0.75).max(2.0));
            snapshot.push_rounded_clip(&shape);
            if color.alpha() < 1.0 {
                checkered(snapshot, &inside);
            }
            snapshot.append_color(&color, &inside);
            snapshot.pop();
            // So a color like that of the card still has an edge.
            let border = gdk::RGBA::new(ring.red(), ring.green(), ring.blue(), 0.16);
            snapshot.append_border(&shape, &[1.0; 4], &[border; 4]);
        }

        fn unmap(&self) {
            let mut way = self.way.get();
            way.jump(way.target());
            self.way.set(way);
            self.parent_unmap();
        }
    }

    impl Swatch {
        /// `area` with its round corners.
        fn shape(&self, area: graphene::Rect, radius: f32) -> gsk::RoundedRect {
            let mirrored = self.obj().direction() == gtk::TextDirection::Rtl;
            let (left, right) = match (self.round.get(), mirrored) {
                (Round::Both, _) => (radius, radius),
                (Round::Start, false) | (Round::End, true) => (radius, 0.0),
                (Round::End, false) | (Round::Start, true) => (0.0, radius),
            };
            let [left, right] = [left, right].map(|size| graphene::Size::new(size, size));
            gsk::RoundedRect::new(area, left, right, right, left)
        }

        pub fn pick(&self, picked: bool) {
            let swatch = self.obj();
            let target = if picked { 1.0 } else { 0.0 };
            let mut way = self.way.get();
            if !swatch.is_mapped() || !motion::enabled(&*swatch) {
                way.jump(target);
                self.way.set(way);
                swatch.queue_draw();
                return;
            }
            way.aim(target);
            self.way.set(way);
            self.ticker.run(&*swatch, |swatch, passed| {
                let way = &swatch.imp().way;
                let mut spring = way.get();
                spring.step(passed);
                way.set(spring);
                swatch.queue_draw();
                if spring.at_rest() {
                    glib::ControlFlow::Break
                } else {
                    glib::ControlFlow::Continue
                }
            });
        }
    }

    /// The pattern that is seen through a color.
    pub fn checkered(snapshot: &gtk::Snapshot, area: &graphene::Rect) {
        let (light, dark) = (
            gdk::RGBA::new(0.95, 0.95, 0.95, 1.0),
            gdk::RGBA::new(0.72, 0.72, 0.72, 1.0),
        );
        snapshot.append_color(&light, area);
        let tile = graphene::Rect::new(area.x(), area.y(), SQUARE * 2.0, SQUARE * 2.0);
        snapshot.push_repeat(area, Some(&tile));
        for (x, y) in [(0.0, 0.0), (SQUARE, SQUARE)] {
            let square = graphene::Rect::new(area.x() + x, area.y() + y, SQUARE, SQUARE);
            snapshot.append_color(&dark, &square);
        }
        snapshot.pop();
    }
}

pub(crate) use imp::{Round, checkered};

glib::wrapper! {
    /// The sample. In CSS it is `st-swatch`, and its `color` is that of the ring.
    pub struct Swatch(ObjectSubclass<imp::Swatch>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Swatch {
    /// A sample of `color`.
    pub fn new(color: Color) -> Self {
        let swatch: Self = glib::Object::new();
        swatch.set_color(color);
        swatch
    }

    /// Shows another color.
    pub fn set_color(&self, color: Color) {
        self.imp().color.set(color);
        gtk::prelude::WidgetExt::queue_draw(self);
    }

    /// The color it shows.
    pub fn shows(&self) -> Color {
        self.imp().color.get()
    }

    /// Makes it one end of a row of samples that touch.
    pub(crate) fn set_round(&self, round: Round) {
        self.imp().round.set(round);
    }

    /// Whether it is the one that is picked.
    pub fn set_picked(&self, picked: bool) {
        self.imp().pick(picked);
    }
}
