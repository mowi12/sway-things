// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Icons that change their shape with the state they show, instead of being swapped for another.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

/// What an icon shows, and what its level means.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Shape {
    /// An eye: closed at 0, open at 1.
    #[default]
    Eye,
    /// An arrow: to the end at 0 for what is folded, down at 1 for what is open.
    Chevron,
    /// A loudspeaker: struck out at -1, without a wave at 0 and with both at 1.
    Speaker,
    /// A microphone: struck out at -1, empty at 0 and full at 1.
    Microphone,
    /// The strength of a Wi-Fi, from 0 to 1.
    Signal,
    /// Recording: a dot to start it at 0, a square to stop it at 1.
    Record,
    /// A battery, from empty at 0 to full at 1.
    Battery,
    /// The arrow of a reset. Each whole number is a turn: see [`Glyph::turn`].
    Reset,
    /// A plus to add at 0, a cross to close at 1.
    Plus,
    /// A magnifying glass at 0, the cross that clears the search at 1.
    Search,
    /// A pen to change something at 0, a tick once that is done at 1. On the other way it is the
    /// arrow of the Enter key at -1, and the same tick at -2.
    Pen,
}

mod imp {
    use std::cell::Cell;
    use std::f32::consts::{FRAC_PI_4, PI, TAU};

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{gdk, glib, graphene, gsk};

    use super::Shape;
    use crate::motion::{self, Spring, Ticker};

    /// The icons are drawn on a square of this size and scaled.
    const GRID: f32 = 16.0;
    /// The width of their lines on it.
    const LINE: f32 = 1.6;
    /// How strong the parts of a signal are that are missing.
    const FAINT: f32 = 0.28;

    pub struct Glyph {
        pub shape: Cell<Shape>,
        pub level: Cell<Spring>,
        pub ticker: Ticker,
    }

    impl Default for Glyph {
        fn default() -> Self {
            Self {
                shape: Cell::default(),
                level: Cell::new(Spring::new(0.0, motion::MOVE)),
                ticker: Ticker::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Glyph {
        const NAME: &'static str = "StGlyph";
        type Type = super::Glyph;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-glyph");
            // The control it is on says what it means.
            klass.set_accessible_role(gtk::AccessibleRole::Presentation);
        }
    }

    impl ObjectImpl for Glyph {}

    impl WidgetImpl for Glyph {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_precision_loss,
            reason = "the size of an icon in pixels"
        )]
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let glyph = self.obj();
            let (width, height) = (glyph.width() as f32, glyph.height() as f32);
            let scale = width.min(height) / GRID;
            snapshot.save();
            snapshot.translate(&graphene::Point::new(
                (width - GRID * scale) / 2.0,
                (height - GRID * scale) / 2.0,
            ));
            snapshot.scale(scale, scale);
            let pen = Pen {
                snapshot,
                color: glyph.color(),
            };
            let level = self.level.get().value() as f32;
            let mirrored = glyph.direction() == gtk::TextDirection::Rtl;
            match self.shape.get() {
                Shape::Eye => pen.eye(level.clamp(0.0, 1.0)),
                Shape::Chevron => pen.chevron(level, mirrored),
                Shape::Speaker => pen.speaker(level.clamp(-1.0, 1.0)),
                Shape::Microphone => pen.microphone(level.clamp(-1.0, 1.0)),
                Shape::Signal => pen.signal(level.clamp(0.0, 1.0)),
                Shape::Record => pen.record(level.clamp(0.0, 1.0)),
                Shape::Battery => pen.battery(level.clamp(0.0, 1.0)),
                Shape::Reset => pen.reset(level),
                Shape::Plus => pen.plus(level),
                Shape::Search => pen.search(level.clamp(0.0, 1.0)),
                Shape::Pen => pen.pen(level.clamp(-2.0, 1.0)),
            }
            snapshot.restore();
        }

        fn unmap(&self) {
            self.jump();
            self.parent_unmap();
        }
    }

    impl Glyph {
        fn jump(&self) {
            let mut level = self.level.get();
            level.jump(level.target());
            self.level.set(level);
        }

        pub fn set(&self, target: f64) {
            let glyph = self.obj();
            let mut level = self.level.get();
            level.aim(target);
            self.level.set(level);
            glyph.queue_draw();
            if !glyph.is_mapped() || !motion::enabled(&*glyph) {
                self.jump();
                return;
            }
            self.ticker.run(&*glyph, |glyph, passed| {
                let imp = glyph.imp();
                let mut level = imp.level.get();
                level.step(passed);
                imp.level.set(level);
                glyph.queue_draw();
                if level.at_rest() {
                    glib::ControlFlow::Break
                } else {
                    glib::ControlFlow::Continue
                }
            });
        }
    }

    fn at(x: f32, y: f32) -> graphene::Point {
        graphene::Point::new(x, y)
    }

    /// Draws the shapes on the grid.
    struct Pen<'a> {
        snapshot: &'a gtk::Snapshot,
        color: gdk::RGBA,
    }

    impl Pen<'_> {
        fn faded(&self, strength: f32) -> gdk::RGBA {
            self.color.with_alpha(self.color.alpha() * strength)
        }

        fn stroke(&self, path: &gsk::PathBuilder, color: &gdk::RGBA) {
            let stroke = gsk::Stroke::new(LINE);
            stroke.set_line_cap(gsk::LineCap::Round);
            stroke.set_line_join(gsk::LineJoin::Round);
            self.snapshot.append_stroke(&path.to_path(), &stroke, color);
        }

        fn fill(&self, path: &gsk::PathBuilder) {
            self.snapshot
                .append_fill(&path.to_path(), gsk::FillRule::Winding, &self.color);
        }

        fn line(&self, points: &[(f32, f32)]) {
            let path = gsk::PathBuilder::new();
            for (index, (x, y)) in points.iter().enumerate() {
                if index == 0 {
                    path.move_to(*x, *y);
                } else {
                    path.line_to(*x, *y);
                }
            }
            self.stroke(&path, &self.color);
        }

        fn arc(&self, center: (f32, f32), radius: f32, from: f32, to: f32, color: &gdk::RGBA) {
            let on = |angle: f32| {
                (
                    center.0 + radius * angle.cos(),
                    center.1 + radius * angle.sin(),
                )
            };
            let path = gsk::PathBuilder::new();
            let (start, end) = (on(from), on(to));
            path.move_to(start.0, start.1);
            path.svg_arc_to(radius, radius, 0.0, to - from > PI, true, end.0, end.1);
            self.stroke(&path, color);
        }

        fn turned(&self, degrees: f32, draw: impl FnOnce()) {
            let middle = at(GRID / 2.0, GRID / 2.0);
            self.snapshot.save();
            self.snapshot.translate(&middle);
            self.snapshot.rotate(degrees);
            self.snapshot.translate(&at(-middle.x(), -middle.y()));
            draw();
            self.snapshot.restore();
        }

        /// The upper lid comes down on the lower one, and the lashes come out.
        fn eye(&self, open: f32) {
            let mix = |closed: f32, opened: f32| closed + (opened - closed) * open;
            let (upper, lower) = (mix(13.0, -0.5), mix(13.0, 16.5));
            let path = gsk::PathBuilder::new();
            path.move_to(1.5, 8.0);
            path.quad_to(8.0, upper, 14.5, 8.0);
            path.move_to(1.5, 8.0);
            path.quad_to(8.0, lower, 14.5, 8.0);
            self.stroke(&path, &self.color);
            // The pupil goes before the lids touch it.
            let pupil = ((open - 0.3) / 0.7).max(0.0) * 2.4;
            if pupil > 0.05 {
                let path = gsk::PathBuilder::new();
                path.add_circle(&at(8.0, 8.0), pupil);
                self.fill(&path);
            }
            let lashes = 1.0 - open;
            if lashes > 0.05 {
                for (x, y, side) in [(4.4, 9.8, -0.9), (8.0, 10.5, 0.0), (11.6, 9.8, 0.9)] {
                    self.line(&[(x, y), (x + side * lashes, y + 2.4 * lashes)]);
                }
            }
        }

        fn chevron(&self, open: f32, mirrored: bool) {
            // To the end is to the left from right to left.
            let folded = if mirrored { 180.0 } else { 0.0 };
            self.turned(folded + (90.0 - folded) * open, || {
                self.line(&[(6.2, 3.8), (10.4, 8.0), (6.2, 12.2)]);
            });
        }

        fn speaker(&self, level: f32) {
            let path = gsk::PathBuilder::new();
            path.move_to(1.5, 6.0);
            for (x, y) in [
                (4.0, 6.0),
                (7.6, 2.8),
                (7.6, 13.2),
                (4.0, 10.0),
                (1.5, 10.0),
            ] {
                path.line_to(x, y);
            }
            path.close();
            self.fill(&path);
            // One wave after the other opens from its middle.
            for (wave, radius) in [(0.0, 3.0), (1.0, 6.0)] {
                let shown = (level * 2.0 - wave).clamp(0.0, 1.0);
                if shown > 0.02 {
                    let half = FRAC_PI_4 * shown;
                    self.arc((7.6, 8.0), radius, -half, half, &self.faded(shown));
                }
            }
            let struck = (-level).max(0.0);
            if struck > 0.02 {
                let end = 9.8 + 4.6 * struck;
                self.line(&[(9.8, 5.7), (end, 5.7 + 4.6 * struck)]);
                self.line(&[(9.8 + 4.6, 5.7), (14.4 - 4.6 * struck, 5.7 + 4.6 * struck)]);
            }
        }

        /// It fills up from below, and a line strikes it out from the upper left.
        fn microphone(&self, level: f32) {
            let whole = graphene::Rect::new(5.8, 1.4, 4.4, 8.2);
            let capsule = || {
                let path = gsk::PathBuilder::new();
                path.add_rounded_rect(&gsk::RoundedRect::from_rect(whole, 2.2));
                path
            };
            self.stroke(&capsule(), &self.color);
            let high = whole.height() * level.max(0.0);
            if high > 0.05 {
                let top = whole.y() + whole.height() - high;
                self.snapshot
                    .push_clip(&graphene::Rect::new(whole.x(), top, whole.width(), high));
                self.fill(&capsule());
                self.snapshot.pop();
            }
            self.arc((8.0, 7.2), 5.2, 0.0, PI, &self.color);
            self.line(&[(8.0, 12.4), (8.0, 14.6)]);
            let struck = (-level).max(0.0);
            if struck > 0.02 {
                let end = 1.8 + 12.4 * struck;
                self.line(&[(1.8, 1.8), (end, end)]);
            }
        }

        fn signal(&self, level: f32) {
            let parts = level * 4.0;
            let strength = |index: f32| FAINT + (1.0 - FAINT) * (parts - index).clamp(0.0, 1.0);
            let path = gsk::PathBuilder::new();
            path.add_circle(&at(8.0, 12.8), 1.3);
            self.snapshot.append_fill(
                &path.to_path(),
                gsk::FillRule::Winding,
                &self.faded(strength(0.0)),
            );
            for (index, radius) in [(1.0, 3.8), (2.0, 6.8), (3.0, 9.8)] {
                let color = self.faded(strength(index));
                self.arc((8.0, 12.8), radius, -PI * 0.75, -FRAC_PI_4, &color);
            }
        }

        fn record(&self, runs: f32) {
            let half = 5.2 - 1.0 * runs;
            let corner = half * (1.0 - runs) + 1.2 * runs;
            let path = gsk::PathBuilder::new();
            let square = graphene::Rect::new(8.0 - half, 8.0 - half, 2.0 * half, 2.0 * half);
            path.add_rounded_rect(&gsk::RoundedRect::from_rect(square, corner));
            self.fill(&path);
        }

        fn battery(&self, level: f32) {
            let path = gsk::PathBuilder::new();
            let whole = graphene::Rect::new(1.2, 4.4, 11.6, 7.2);
            path.add_rounded_rect(&gsk::RoundedRect::from_rect(whole, 2.0));
            self.stroke(&path, &self.color);
            self.line(&[(14.8, 7.0), (14.8, 9.0)]);
            let long = 8.2 * level;
            if long > 0.05 {
                let path = gsk::PathBuilder::new();
                let fill = graphene::Rect::new(2.9, 6.1, long, 3.8);
                path.add_rounded_rect(&gsk::RoundedRect::from_rect(fill, 0.8_f32.min(long / 2.0)));
                self.fill(&path);
            }
        }

        /// The handle becomes one line of the cross while the glass opens, and then the other line
        /// grows.
        fn search(&self, clears: f32) {
            let mix = |glass: f32, cross: f32| glass + (cross - glass) * clears;
            self.line(&[
                (mix(10.2, 4.2), mix(10.2, 4.2)),
                (mix(14.0, 11.8), mix(14.0, 11.8)),
            ]);
            let round = 1.0 - clears;
            if round > 0.02 {
                let end = FRAC_PI_4 + TAU * round.min(0.999);
                self.arc((6.8, 6.8), 4.7, FRAC_PI_4, end, &self.faded(round));
            }
            let grown = ((clears - 0.4) / 0.6).max(0.0) * 3.8;
            if grown > 0.05 {
                self.line(&[(8.0 + grown, 8.0 - grown), (8.0 - grown, 8.0 + grown)]);
            }
        }

        /// The outline of the pen folds into the tick, or into the arrow and then into the tick.
        /// Where one of them is a line, the outline runs along it and back.
        fn pen(&self, level: f32) {
            const PEN: [(f32, f32); 8] = [
                (13.0, 5.4),
                (9.4, 9.0),
                (5.8, 12.6),
                (4.2, 13.0),
                (2.6, 13.4),
                (3.4, 10.2),
                (7.0, 6.6),
                (10.6, 3.0),
            ];
            const TICK: [(f32, f32); 8] = [
                (13.0, 4.6),
                (9.7, 8.1),
                (6.4, 11.6),
                (4.7, 9.9),
                (3.0, 8.2),
                (4.7, 9.9),
                (6.4, 11.6),
                (9.7, 8.1),
            ];
            const ENTER: [(f32, f32); 8] = [
                (13.2, 3.8),
                (13.2, 9.0),
                (3.2, 9.0),
                (6.2, 12.0),
                (3.2, 9.0),
                (6.2, 6.0),
                (3.2, 9.0),
                (13.2, 9.0),
            ];
            let (from, to, way) = if level >= 0.0 {
                (PEN, TICK, level)
            } else if level >= -1.0 {
                (PEN, ENTER, -level)
            } else {
                (ENTER, TICK, -level - 1.0)
            };
            let path = gsk::PathBuilder::new();
            for (index, ((x, y), (to_x, to_y))) in from.into_iter().zip(to).enumerate() {
                let (x, y) = (x + (to_x - x) * way, y + (to_y - y) * way);
                if index == 0 {
                    path.move_to(x, y);
                } else {
                    path.line_to(x, y);
                }
            }
            path.close();
            self.stroke(&path, &self.color);
        }

        fn reset(&self, turns: f32) {
            self.turned(-360.0 * turns.fract(), || {
                // Open at the upper left, where the arrow is.
                self.arc(
                    (8.0, 8.0),
                    5.4,
                    -PI * 0.75,
                    -PI * 0.75 + TAU * 0.8,
                    &self.color,
                );
                self.line(&[(4.2, 0.9), (4.0, 4.4), (7.5, 4.7)]);
            });
        }

        fn plus(&self, closes: f32) {
            self.turned(135.0 * closes, || {
                self.line(&[(8.0, 3.0), (8.0, 13.0)]);
                self.line(&[(3.0, 8.0), (13.0, 8.0)]);
            });
        }
    }
}

glib::wrapper! {
    /// The icon. In CSS it is `st-glyph`, and `color` is its color.
    pub struct Glyph(ObjectSubclass<imp::Glyph>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Glyph {
    /// An icon with `shape` at `level`.
    pub fn new(shape: Shape, level: f64) -> Self {
        let glyph: Self = glib::Object::new();
        glyph.set_halign(gtk::Align::Center);
        glyph.set_valign(gtk::Align::Center);
        glyph.imp().shape.set(shape);
        glyph.imp().set(level);
        glyph
    }

    /// Changes it to `level`, whose meaning its [`Shape`] says.
    pub fn set_level(&self, level: f64) {
        self.imp().set(level);
    }

    /// Has `level` at once.
    pub(crate) fn place(&self, level: f64) {
        let mut spring = self.imp().level.get();
        spring.jump(level);
        self.imp().level.set(spring);
        self.queue_draw();
    }

    /// The level it has or is on its way to.
    pub fn level(&self) -> f64 {
        self.imp().level.get().target()
    }

    /// Turns it around once.
    pub fn turn(&self) {
        self.set_level(self.level() + 1.0);
    }

    /// Whether it changes now.
    pub fn is_moving(&self) -> bool {
        self.imp().ticker.is_running()
    }
}
