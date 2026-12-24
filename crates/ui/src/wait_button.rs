// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A button for work that takes a while: its label gathers into a ring, and the ring opens into
//! the label of the result ("Connect" becomes "Disconnect").
//!
//! While it waits it keeps its width, so nothing beside it moves, and it can still be clicked, to
//! cancel. In CSS it is a `button` with the class `waiting` meanwhile.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

mod slot {
    //! What is in the button: the label and the ring in its place.

    use std::cell::{Cell, RefCell};
    use std::time::Duration;

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{glib, graphene, gsk};

    use crate::motion::{self, Spring, Ticker};
    use crate::ring::{self, Ring};

    pub struct Slot {
        pub label: gtk::Label,
        pub waiting: Cell<bool>,
        pub ticker: Ticker,
        waited: Cell<Duration>,
        turned: Cell<f64>,
        open: Cell<Spring>,
        /// The width while it waits or changes to that of a new label.
        width: Cell<Option<Spring>>,
        still: RefCell<Option<glib::SourceId>>,
    }

    impl Default for Slot {
        fn default() -> Self {
            Self {
                label: gtk::Label::new(None),
                waiting: Cell::default(),
                ticker: Ticker::default(),
                waited: Cell::default(),
                turned: Cell::default(),
                open: Cell::new(Spring::new(0.0, motion::MOVE)),
                width: Cell::default(),
                still: RefCell::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Slot {
        const NAME: &'static str = "StWaitSlot";
        type Type = super::Slot;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-slot");
        }
    }

    impl ObjectImpl for Slot {
        fn constructed(&self) {
            self.parent_constructed();
            self.label.set_parent(&*self.obj());
        }

        fn dispose(&self) {
            self.forget_still();
            self.label.unparent();
        }
    }

    impl WidgetImpl for Slot {
        fn map(&self) {
            self.parent_map();
            // The wait began before it was on screen.
            if self.waiting.get() {
                self.go();
            }
        }

        fn unmap(&self) {
            self.jump();
            self.parent_unmap();
        }

        #[expect(
            clippy::cast_possible_truncation,
            reason = "the width of a label in pixels"
        )]
        fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let (minimum, natural, above, below) = self.label.measure(orientation, -1);
            match self.width.get() {
                Some(width) if orientation == gtk::Orientation::Horizontal => {
                    let width = width.value().round().max(0.0) as i32;
                    (width, width, -1, -1)
                }
                _ => (minimum, natural, above, below),
            }
        }

        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_precision_loss,
            reason = "the size of a label in pixels"
        )]
        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            let (_, natural, _, _) = self.label.measure(gtk::Orientation::Horizontal, -1);
            // It shrinks toward the center as the ring opens, and grows out of it again.
            let scale = 1.0 - 0.6 * self.open.get().value().clamp(0.0, 1.0) as f32;
            let transform = gsk::Transform::new()
                .translate(&graphene::Point::new(
                    width as f32 / 2.0,
                    height as f32 / 2.0,
                ))
                .scale(scale, scale)
                .translate(&graphene::Point::new(
                    natural as f32 / -2.0,
                    height as f32 / -2.0,
                ));
            self.label.allocate(natural, height, -1, Some(transform));
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let slot = self.obj();
            let open = self.open.get().value().clamp(0.0, 1.0);
            let shown = (1.0 - open * 2.0).max(0.0);
            if shown > 0.0 {
                snapshot.push_opacity(shown);
                slot.snapshot_child(&self.label, snapshot);
                snapshot.pop();
            }
            if open < 0.05 {
                return;
            }
            let (width, height) = (f64::from(slot.width()), f64::from(slot.height()));
            let center = (width / 2.0, height / 2.0);
            let ring = (height / 2.0).min(9.0);
            if !motion::enabled(&*slot) {
                ring::draw_still(snapshot, center, ring, &slot.color());
                return;
            }
            Ring {
                center,
                // The label condenses into it: it starts from nothing.
                dot: ring * (open * 2.0).min(1.0) * 0.8,
                opened: ring,
                open,
                turned: self.turned.get(),
            }
            .draw(snapshot, &slot.color());
        }
    }

    impl Slot {
        fn natural(&self) -> f64 {
            let (_, natural, _, _) = self.label.measure(gtk::Orientation::Horizontal, -1);
            f64::from(natural)
        }

        pub fn begin(&self) {
            if self.waiting.replace(true) {
                return;
            }
            self.waited.set(Duration::ZERO);
            if self.width.get().is_none() {
                self.width
                    .set(Some(Spring::new(self.natural(), motion::MOVE)));
            }
            self.go();
        }

        pub fn finish(&self, text: &str) {
            let was_waiting = self.waiting.replace(false);
            let before = self.natural();
            self.label.set_label(text);
            let mut width = self
                .width
                .get()
                .unwrap_or_else(|| Spring::new(before, motion::MOVE));
            width.aim(self.natural());
            self.width.set(Some(width));
            if was_waiting || !width.at_rest() {
                self.go();
            } else {
                self.width.set(None);
            }
        }

        fn go(&self) {
            let slot = self.obj();
            self.forget_still();
            if slot.is_mapped() && motion::enabled(&*slot) {
                self.ticker
                    .run(&*slot, |slot, passed| slot.imp().frame(passed));
                return;
            }
            self.jump();
            if self.waiting.get() && slot.is_mapped() {
                let source = glib::timeout_add_local_once(
                    motion::GRACE,
                    glib::clone!(
                        #[weak]
                        slot,
                        move || {
                            let imp = slot.imp();
                            imp.still.take();
                            imp.waited.set(motion::GRACE);
                            imp.jump();
                        }
                    ),
                );
                self.still.replace(Some(source));
            }
        }

        fn forget_still(&self) {
            if let Some(source) = self.still.take() {
                source.remove();
            }
        }

        fn opens(&self) -> f64 {
            if self.waiting.get() && self.waited.get() >= motion::GRACE {
                1.0
            } else {
                0.0
            }
        }

        fn jump(&self) {
            let mut open = self.open.get();
            open.jump(self.opens());
            self.open.set(open);
            if !self.waiting.get() {
                self.width.set(None);
            }
            self.obj().queue_resize();
        }

        fn frame(&self, passed: Duration) -> glib::ControlFlow {
            let slot = self.obj();
            if !motion::enabled(&*slot) {
                self.jump();
                return glib::ControlFlow::Break;
            }
            let waiting = self.waiting.get();
            if waiting {
                self.waited.set(self.waited.get() + passed);
            }
            let turn = passed.as_secs_f64() / motion::TURN.as_secs_f64();
            self.turned.set((self.turned.get() + turn).rem_euclid(1.0));
            let mut open = self.open.get();
            let settled = open.at_rest();
            open.aim(self.opens());
            open.step(passed);
            self.open.set(open);
            let mut width = self.width.get();
            let mut resizes = false;
            if let Some(width) = &mut width {
                resizes = !width.at_rest();
                width.step(passed);
            }
            self.width.set(width);
            if resizes {
                slot.queue_resize();
            } else if !(settled && open.at_rest()) {
                slot.queue_allocate();
            }
            slot.queue_draw();
            if waiting || !open.at_rest() || width.is_some_and(|width| !width.at_rest()) {
                return glib::ControlFlow::Continue;
            }
            self.width.set(None);
            slot.queue_resize();
            glib::ControlFlow::Break
        }
    }
}

glib::wrapper! {
    /// The label of a [`WaitButton`] and the ring in its place.
    pub struct Slot(ObjectSubclass<slot::Slot>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Slot {
    fn default() -> Self {
        glib::Object::new()
    }
}

mod imp {
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{glib, subclass::button::ButtonImpl};

    use super::Slot;

    #[derive(Default)]
    pub struct WaitButton {
        pub slot: Slot,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for WaitButton {
        const NAME: &'static str = "StWaitButton";
        type Type = super::WaitButton;
        type ParentType = gtk::Button;
    }

    impl ObjectImpl for WaitButton {
        fn constructed(&self) {
            self.parent_constructed();
            let button = self.obj();
            button.set_child(Some(&self.slot));
            button.set_valign(gtk::Align::Center);
        }
    }

    impl WidgetImpl for WaitButton {}
    impl ButtonImpl for WaitButton {}
}

glib::wrapper! {
    /// A button that shows when the work it started still runs.
    pub struct WaitButton(ObjectSubclass<imp::WaitButton>)
        @extends gtk::Button, gtk::Widget,
        @implements gtk::Accessible, gtk::Actionable, gtk::Buildable, gtk::ConstraintTarget;
}

impl WaitButton {
    /// A button with `label`, as plain text.
    pub fn new(label: &str) -> Self {
        let button: Self = glib::Object::new();
        button.finish(label);
        button
    }

    /// The work runs now: the ring takes the label's place after a moment.
    pub fn begin(&self) {
        self.imp().slot.imp().begin();
        self.add_css_class("waiting");
        self.update_state(&[gtk::accessible::State::Busy(true)]);
    }

    /// The work is over, and the button says `label` now. After a failure that is what it said
    /// before.
    pub fn finish(&self, label: &str) {
        self.imp().slot.imp().finish(label);
        self.remove_css_class("waiting");
        self.update_state(&[gtk::accessible::State::Busy(false)]);
        self.update_property(&[gtk::accessible::Property::Label(label)]);
    }

    /// What it says, or said before the work began.
    pub fn text(&self) -> String {
        self.imp().slot.imp().label.label().into()
    }

    /// Whether the work still runs.
    pub fn is_waiting(&self) -> bool {
        self.imp().slot.imp().waiting.get()
    }

    /// Whether it asks for frames now: only while something moves or it waits.
    pub fn is_moving(&self) -> bool {
        self.imp().slot.imp().ticker.is_running()
    }
}
