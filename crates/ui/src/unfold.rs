// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A part that unfolds below what it belongs to and folds away again, with the rest of the page
//! moving along. If it would end below the visible area, the area around scrolls along.
//!
//! What is folded away can't be reached with the keyboard or by a screen reader.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

mod imp {
    use std::cell::{Cell, RefCell};
    use std::time::Duration;

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{glib, gsk};

    use crate::follow::Follow;
    use crate::motion::{self, Spring, Ticker};

    pub struct Unfold {
        pub child: RefCell<Option<gtk::Widget>>,
        pub open: Cell<bool>,
        pub ticker: Ticker,
        way: Cell<Spring>,
        follow: RefCell<Option<Follow>>,
        /// What is added to a height before it is cut to whole pixels.
        late: Cell<f64>,
        /// Whether the final height wasn't laid out yet at the next tick.
        last: Cell<bool>,
    }

    impl Default for Unfold {
        fn default() -> Self {
            Self {
                child: RefCell::default(),
                open: Cell::default(),
                ticker: Ticker::default(),
                way: Cell::new(Spring::new(0.0, motion::MOVE)),
                follow: RefCell::default(),
                late: Cell::new(next_late()),
                last: Cell::default(),
            }
        }
    }

    /// How much of `size` shows while `open` of it does. It isn't rounded up: the last pixel would
    /// stay until the end, and with several of them that jumps. Each has its own `late`, so that
    /// several don't get a pixel smaller at the same time.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a part of the height of a widget in pixels"
    )]
    fn pixels(size: i32, open: f64, late: f64) -> i32 {
        (f64::from(size) * open + late).floor() as i32
    }

    /// Between 0.2 and 0.8, and far from those before it.
    fn next_late() -> f64 {
        /// The golden ratio spreads any number of them evenly.
        const STEP: f64 = 0.618_033_988_75;
        thread_local!(static LAST: Cell<f64> = const { Cell::new(0.0) });
        let next = (LAST.get() + STEP).fract();
        LAST.set(next);
        0.2 + 0.6 * next
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Unfold {
        const NAME: &'static str = "StUnfold";
        type Type = super::Unfold;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-unfold");
        }
    }

    impl ObjectImpl for Unfold {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().set_overflow(gtk::Overflow::Hidden);
        }

        fn dispose(&self) {
            if let Some(child) = self.child.take() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Unfold {
        fn unmap(&self) {
            self.arrive();
            self.follow.take();
            self.parent_unmap();
        }

        fn request_mode(&self) -> gtk::SizeRequestMode {
            self.child
                .borrow()
                .as_ref()
                .map_or(gtk::SizeRequestMode::ConstantSize, |child| {
                    child.request_mode()
                })
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let child = self.child.borrow();
            let Some(child) = child.as_ref() else {
                return (0, 0, -1, -1);
            };
            if orientation == gtk::Orientation::Horizontal {
                // Its own height says nothing about the child's: that one is higher until it is open.
                let (minimum, natural, _, _) = child.measure(orientation, -1);
                return (minimum, natural, -1, -1);
            }
            let (minimum, natural, _, _) = child.measure(orientation, for_size);
            let open = self.shown();
            let late = self.late.get();
            let part = |size: i32| pixels(size, open, late);
            (part(minimum), part(natural), -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            let child = self.child.borrow();
            let Some(child) = child.as_ref().filter(|child| child.is_child_visible()) else {
                return;
            };
            // It has its full height from the start: only as much as is open shows of it.
            let (_, natural, _, _) = child.measure(gtk::Orientation::Vertical, width);
            child.allocate(width, natural.max(height), -1, None::<gsk::Transform>);
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let child = self.child.borrow();
            let (Some(child), open) = (child.as_ref(), self.shown()) else {
                return;
            };
            if open <= 0.0 {
                return;
            }
            snapshot.push_opacity(open);
            self.obj().snapshot_child(child, snapshot);
            snapshot.pop();
        }
    }

    impl Unfold {
        fn shown(&self) -> f64 {
            self.way.get().value().clamp(0.0, 1.0)
        }

        pub fn set_open(&self, open: bool) {
            if self.open.replace(open) == open {
                return;
            }
            let unfold = self.obj();
            if let Some(child) = self.child.borrow().as_ref().filter(|_| open) {
                child.set_child_visible(true);
            }
            let follow = if open { self.way_there() } else { None };
            self.follow.replace(follow);
            if !unfold.is_mapped() || !motion::enabled(&*unfold) {
                self.arrive();
                if self.follow.borrow().is_some() {
                    self.last.set(true);
                    self.run();
                }
                return;
            }
            let mut way = self.way.get();
            way.aim(if open { 1.0 } else { 0.0 });
            self.way.set(way);
            self.run();
        }

        fn run(&self) {
            self.ticker
                .run(&*self.obj(), |unfold, passed| unfold.imp().frame(passed));
        }

        /// The way of the area around, to where all of the child is seen, with what it belongs to:
        /// what is right before it, or before what it is in.
        fn way_there(&self) -> Option<Follow> {
            let unfold = self.obj();
            if !unfold.is_mapped() {
                return None;
            }
            let child = self.child.borrow();
            let child = child.as_ref()?;
            // Its width is still that of what the child held before.
            let (least, _, _, _) = child.measure(gtk::Orientation::Horizontal, -1);
            let wide = unfold.width().max(least);
            let (_, height, _, _) = child.measure(gtk::Orientation::Vertical, wide);
            let mut part: gtk::Widget = unfold.clone().upcast();
            let head = loop {
                if let Some(before) = part.prev_sibling().filter(WidgetExt::is_mapped) {
                    break before;
                }
                part = part.parent()?;
            };
            Follow::new(&head, unfold.upcast_ref(), height)
        }

        /// Scrolls as far as the last layout has room for.
        fn scroll(&self) {
            let mut follow = self.follow.borrow_mut();
            let part = self.shown();
            if follow.as_mut().is_some_and(|follow| !follow.go(part)) {
                *follow = None;
            }
        }

        /// Ends the way at once, also that of the area around.
        pub fn stop(&self) {
            self.follow.take();
            self.arrive();
        }

        /// Ends the way at once.
        pub fn arrive(&self) {
            let open = self.open.get();
            let mut way = self.way.get();
            way.jump(if open { 1.0 } else { 0.0 });
            self.way.set(way);
            if let Some(child) = self.child.borrow().as_ref() {
                child.set_child_visible(open);
            }
            self.obj().queue_resize();
        }

        fn frame(&self, passed: Duration) -> glib::ControlFlow {
            let mut way = self.way.get();
            if way.at_rest() {
                // Its last height counts only from the next layout on.
                if self.last.replace(false) {
                    return glib::ControlFlow::Continue;
                }
                self.scroll();
                self.follow.take();
                return glib::ControlFlow::Break;
            }
            self.scroll();
            way.step(passed);
            self.way.set(way);
            if way.at_rest() || !motion::enabled(&*self.obj()) {
                self.arrive();
                if self.follow.borrow().is_none() {
                    return glib::ControlFlow::Break;
                }
                // The tick after this one comes after the layout.
                self.last.set(false);
                return glib::ControlFlow::Continue;
            }
            self.obj().queue_resize();
            glib::ControlFlow::Continue
        }
    }

    #[cfg(test)]
    mod tests {
        use super::{next_late, pixels};

        #[test]
        fn it_is_whole_at_the_end_and_gone_at_the_other() {
            for _ in 0..50 {
                let late = next_late();
                assert_eq!((pixels(41, 1.0, late), pixels(41, 0.0, late)), (41, 0));
            }
        }

        #[test]
        fn several_lose_their_last_pixel_one_after_the_other() {
            let all: Vec<f64> = (0..8).map(|_| next_late()).collect();
            let high = |open: f64| all.iter().map(|late| pixels(40, open, *late)).sum::<i32>();
            let mut before = high(0.05);
            for thousandth in (0..50).rev() {
                let now = high(f64::from(thousandth) / 1000.0);
                assert!(before - now <= 2, "{before} px, then {now} px");
                before = now;
            }
        }
    }
}

glib::wrapper! {
    /// Shows its child unfolded or not at all. In CSS it is `st-unfold`.
    pub struct Unfold(ObjectSubclass<imp::Unfold>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Unfold {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl Unfold {
    /// `child`, folded away.
    pub fn new(child: &impl IsA<gtk::Widget>) -> Self {
        let unfold = Self::default();
        let child = child.as_ref();
        child.set_parent(&unfold);
        child.set_child_visible(false);
        unfold.imp().child.replace(Some(child.clone()));
        unfold
    }

    /// Unfolds it or folds it away, from wherever it is on its way.
    pub fn set_open(&self, open: bool) {
        self.imp().set_open(open);
    }

    /// Ends the movement: it is unfolded or folded away at once, and nothing scrolls along.
    pub fn arrive(&self) {
        self.imp().stop();
    }

    /// Whether it is unfolded or on its way there.
    pub fn is_open(&self) -> bool {
        self.imp().open.get()
    }

    /// Whether it asks for frames now.
    pub fn is_moving(&self) -> bool {
        self.imp().ticker.is_running()
    }
}
