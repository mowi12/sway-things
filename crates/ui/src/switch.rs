// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A switch whose knob waits with the system: it gathers into a ring in the center while the
//! change runs, and lands on the side the system confirms.
//!
//! It works like `gtk::Switch`: `active` is what the user wants, `state` what is confirmed, and
//! `state-set` asks for the change. A handler that returns `true` answers later, with
//! [`Switch::set_state`], also after a failure. Until then a click asks for the opposite, so the
//! running work can be canceled. Unlike GTK's, `set_state` never asks, and an answer that changes
//! nothing ends the wait too.
//!
//! In CSS it is `st-switch`, with `:checked` for the confirmed state and `.waiting`. `color` is
//! the knob's color.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

mod imp {
    use std::cell::{Cell, RefCell};
    use std::sync::LazyLock;
    use std::time::Duration;

    use gtk::accessible::State;
    use gtk::glib::subclass::Signal;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{gdk, glib};

    use crate::motion::{self, Spring, Ticker};
    use crate::ring::{self, Ring};
    use crate::wait::Wait;

    /// The space between the knob and the edge, in pixels.
    const INSET: f64 = 3.0;
    /// How much of its size the pressed knob gains.
    const PRESSED: f64 = 0.08;

    #[derive(glib::Properties)]
    #[properties(wrapper_type = super::Switch)]
    pub struct Switch {
        /// Whether the user wants it on.
        #[property(name = "active", get = Self::active, set = Self::set_active, type = bool, explicit_notify)]
        /// Whether the system confirmed that it is on.
        #[property(name = "state", get = Self::state, set = Self::settle, type = bool, explicit_notify)]
        /// Whether it waits for the system.
        #[property(name = "waiting", get = Self::waiting, type = bool)]
        pub wait: Cell<Wait>,
        pub ticker: Ticker,
        position: Cell<Spring>,
        open: Cell<Spring>,
        press: Cell<Spring>,
        /// How long it has waited, and how far the ring has turned.
        waited: Cell<Duration>,
        turned: Cell<f64>,
        /// The place of the knob when a drag began, while it is dragged.
        dragged: Cell<Option<f64>>,
        /// Shows the still sign of a wait after a moment, where nothing may move.
        still: RefCell<Option<glib::SourceId>>,
    }

    impl Default for Switch {
        fn default() -> Self {
            Self {
                wait: Cell::default(),
                ticker: Ticker::default(),
                position: Cell::new(Spring::new(0.0, motion::MOVE)),
                open: Cell::new(Spring::new(0.0, motion::MOVE)),
                press: Cell::new(Spring::new(0.0, motion::PRESS)),
                waited: Cell::default(),
                turned: Cell::default(),
                dragged: Cell::default(),
                still: RefCell::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Switch {
        const NAME: &'static str = "StSwitch";
        type Type = super::Switch;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-switch");
            klass.set_accessible_role(gtk::AccessibleRole::Switch);
            klass.set_activate_signal_from_name("activate");
            for key in [
                gdk::Key::space,
                gdk::Key::KP_Space,
                gdk::Key::Return,
                gdk::Key::ISO_Enter,
                gdk::Key::KP_Enter,
            ] {
                klass.add_binding_signal(key, gdk::ModifierType::empty(), "activate");
            }
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for Switch {
        fn signals() -> &'static [Signal] {
            static SIGNALS: LazyLock<Vec<Signal>> = LazyLock::new(|| {
                vec![
                    Signal::builder("activate")
                        .run_first()
                        .action()
                        .class_handler(|args| {
                            if let Some(Ok(switch)) =
                                args.first().map(glib::Value::get::<super::Switch>)
                            {
                                switch.imp().toggle();
                            }
                            None
                        })
                        .build(),
                    Signal::builder("state-set")
                        .param_types([bool::static_type()])
                        .return_type::<bool>()
                        .run_last()
                        .accumulator(|_, _, value| {
                            // The first handler that takes the change over ends the emission.
                            if value.get::<bool>().unwrap_or_default() {
                                std::ops::ControlFlow::Break(value.clone())
                            } else {
                                std::ops::ControlFlow::Continue(value.clone())
                            }
                        })
                        .build(),
                ]
            });
            &SIGNALS
        }

        fn constructed(&self) {
            self.parent_constructed();
            let switch = self.obj();
            switch.set_focusable(true);
            switch.set_halign(gtk::Align::Center);
            switch.set_valign(gtk::Align::Center);
            self.tell();
            self.listen();
        }

        fn dispose(&self) {
            self.forget_still();
        }
    }

    impl WidgetImpl for Switch {
        fn map(&self) {
            self.parent_map();
            // The wait began before it was on screen.
            if self.waiting() {
                self.go();
            }
        }

        fn unmap(&self) {
            // Nobody sees it move: it is where it goes when it shows again.
            self.jump();
            self.parent_unmap();
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let switch = self.obj();
            let (width, height) = (f64::from(switch.width()), f64::from(switch.height()));
            let dot = (height / 2.0 - INSET).max(1.0);
            let (first, last) = (INSET + dot, width - INSET - dot);
            let mut position = self.position.get().value().clamp(0.0, 1.0);
            if switch.direction() == gtk::TextDirection::Rtl {
                position = 1.0 - position;
            }
            let center = (first + (last - first) * position, height / 2.0);
            let open = self.open.get().value();
            if open > 0.5 && !motion::enabled(&*switch) {
                let wide = width - INSET * 2.0 - 8.0;
                ring::draw_still_knob(snapshot, center, wide, dot, &switch.color());
                return;
            }
            Ring {
                center,
                dot: dot * (1.0 + PRESSED * self.press.get().value()),
                opened: dot * 0.95,
                open,
                turned: self.turned.get(),
            }
            .draw(snapshot, &switch.color());
        }
    }

    impl Switch {
        fn active(&self) -> bool {
            self.wait.get().wanted()
        }

        fn state(&self) -> bool {
            self.wait.get().confirmed()
        }

        fn waiting(&self) -> bool {
            self.wait.get().is_waiting()
        }

        fn set_active(&self, active: bool) {
            if active != self.active() {
                self.toggle();
            }
        }

        /// Asks for the other side.
        pub fn toggle(&self) {
            let switch = self.obj();
            let before = self.wait.get();
            let mut wait = before;
            wait.ask();
            if !before.is_waiting() {
                self.waited.set(Duration::ZERO);
            }
            self.change(wait);
            let wanted = wait.wanted();
            let taken = switch.emit_by_name::<bool>("state-set", &[&wanted]);
            // Nobody answers later: it is done.
            if !taken && self.wait.get() == wait {
                self.settle(wanted);
            }
        }

        pub fn expect(&self, on: bool) {
            let mut wait = self.wait.get();
            if !wait.is_waiting() {
                self.waited.set(Duration::ZERO);
            }
            wait.expect(on);
            self.change(wait);
        }

        /// The answer of the system: ends a wait.
        pub fn settle(&self, on: bool) {
            let mut wait = self.wait.get();
            wait.settle(on);
            self.change(wait);
        }

        /// Takes over `wait`, tells about it and goes there.
        fn change(&self, wait: Wait) {
            let before = self.wait.replace(wait);
            if before == wait {
                return;
            }
            self.tell();
            let switch = self.obj();
            if before.wanted() != wait.wanted() {
                switch.notify_active();
            }
            if before.confirmed() != wait.confirmed() {
                switch.notify_state();
            }
            if before.is_waiting() != wait.is_waiting() {
                switch.notify_waiting();
            }
            self.go();
        }

        /// The state for CSS and for screen readers.
        fn tell(&self) {
            let switch = self.obj();
            let wait = self.wait.get();
            if wait.confirmed() {
                switch.set_state_flags(gtk::StateFlags::CHECKED, false);
            } else {
                switch.unset_state_flags(gtk::StateFlags::CHECKED);
            }
            if wait.is_waiting() {
                switch.add_css_class("waiting");
            } else {
                switch.remove_css_class("waiting");
            }
            // The knob stays one where it can't turn into the ring.
            if wait.is_waiting() && !motion::enabled(&*switch) {
                switch.add_css_class("still");
            } else {
                switch.remove_css_class("still");
            }
            let checked = if wait.confirmed() {
                gtk::AccessibleTristate::True
            } else {
                gtk::AccessibleTristate::False
            };
            switch.update_state(&[State::Checked(checked), State::Busy(wait.is_waiting())]);
        }

        /// Moves to where it belongs now, or jumps there.
        fn go(&self) {
            let switch = self.obj();
            self.forget_still();
            if switch.is_mapped() && motion::enabled(&*switch) {
                self.ticker
                    .run(&*switch, |switch, passed| switch.imp().frame(passed));
                return;
            }
            self.jump();
            if self.waiting() && switch.is_mapped() {
                let source = glib::timeout_add_local_once(
                    motion::GRACE,
                    glib::clone!(
                        #[weak]
                        switch,
                        move || {
                            let imp = switch.imp();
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

        /// Puts everything where it goes.
        fn jump(&self) {
            let goal = self.wait.get().goal(self.waited.get());
            for (spring, value) in [
                (&self.position, goal.position),
                (&self.open, goal.open),
                (&self.press, 0.0),
            ] {
                let mut moved = spring.get();
                moved.jump(value);
                spring.set(moved);
            }
            self.obj().queue_draw();
        }

        /// One frame. Breaks once everything rests.
        fn frame(&self, passed: Duration) -> glib::ControlFlow {
            let switch = self.obj();
            if !motion::enabled(&*switch) {
                self.jump();
                return glib::ControlFlow::Break;
            }
            let wait = self.wait.get();
            if wait.is_waiting() {
                self.waited.set(self.waited.get() + passed);
            }
            let goal = wait.goal(self.waited.get());
            let turn = passed.as_secs_f64() / motion::TURN.as_secs_f64();
            let turned = self.turned.get() + if goal.back { -turn } else { turn };
            self.turned.set(turned.rem_euclid(1.0));
            let step = |spring: &Cell<Spring>, target: Option<f64>| {
                let mut moved = spring.get();
                if let Some(target) = target {
                    moved.aim(target);
                }
                moved.step(passed);
                spring.set(moved);
                moved.at_rest()
            };
            let dragged = self.dragged.get().is_some();
            let rests = [
                dragged || step(&self.position, Some(goal.position)),
                step(&self.open, Some(goal.open)),
                step(&self.press, None),
            ];
            switch.queue_draw();
            if wait.is_waiting() || !rests.iter().all(|rest| *rest) {
                glib::ControlFlow::Continue
            } else {
                glib::ControlFlow::Break
            }
        }

        /// Makes the knob a little larger while it is pressed.
        fn set_pressed(&self, pressed: bool) {
            let mut press = self.press.get();
            press.aim(if pressed { 1.0 } else { 0.0 });
            self.press.set(press);
            let switch = self.obj();
            if pressed {
                switch.set_state_flags(gtk::StateFlags::ACTIVE, false);
            } else {
                switch.unset_state_flags(gtk::StateFlags::ACTIVE);
            }
            if switch.is_mapped() && motion::enabled(&*switch) {
                self.ticker
                    .run(&*switch, |switch, passed| switch.imp().frame(passed));
            }
        }

        /// The clicks and drags. A drag moves the knob and decides on release. While the switch
        /// waits, only a click counts.
        fn listen(&self) {
            let drag = gtk::GestureDrag::new();
            drag.set_button(gdk::BUTTON_PRIMARY);
            drag.connect_drag_begin(glib::clone!(
                #[weak(rename_to = switch)]
                self.obj(),
                move |_, _, _| switch.imp().set_pressed(true)
            ));
            drag.connect_drag_update(glib::clone!(
                #[weak(rename_to = switch)]
                self.obj(),
                move |gesture, x, _| switch.imp().drag(gesture, x)
            ));
            drag.connect_drag_end(glib::clone!(
                #[weak(rename_to = switch)]
                self.obj(),
                move |gesture, x, y| switch.imp().release(gesture, x, y)
            ));
            drag.connect_cancel(glib::clone!(
                #[weak(rename_to = switch)]
                self.obj(),
                move |_, _| {
                    let imp = switch.imp();
                    imp.dragged.set(None);
                    imp.set_pressed(false);
                    imp.go();
                }
            ));
            self.obj().add_controller(drag);
        }

        fn drag(&self, gesture: &gtk::GestureDrag, x: f64) {
            let switch = self.obj();
            if self.waiting() {
                return;
            }
            let from = if let Some(from) = self.dragged.get() {
                from
            } else {
                if x.abs() <= f64::from(switch.settings().gtk_dnd_drag_threshold()) {
                    return;
                }
                gesture.set_state(gtk::EventSequenceState::Claimed);
                let from = self.position.get().value();
                self.dragged.set(Some(from));
                from
            };
            let way = f64::from(switch.width() - switch.height()).max(1.0);
            let x = if switch.direction() == gtk::TextDirection::Rtl {
                -x
            } else {
                x
            };
            let mut position = self.position.get();
            position.jump((from + x / way).clamp(0.0, 1.0));
            self.position.set(position);
            switch.queue_draw();
        }

        fn release(&self, gesture: &gtk::GestureDrag, x: f64, y: f64) {
            let switch = self.obj();
            self.set_pressed(false);
            let toggles = if self.dragged.take().is_some() {
                (self.position.get().value() > 0.5) != self.active()
            } else {
                gesture
                    .start_point()
                    .is_some_and(|(left, top)| switch.contains(left + x, top + y))
            };
            if toggles {
                switch.emit_by_name::<()>("activate", &[]);
            } else {
                self.go();
            }
        }
    }
}

glib::wrapper! {
    /// A switch that shows when it waits for the system.
    pub struct Switch(ObjectSubclass<imp::Switch>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Switch {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl Switch {
    /// A switch that is off.
    pub fn new() -> Self {
        Self::default()
    }

    /// Calls `asked` when the user wants the other side, with whether that is on. Return
    /// [`glib::Propagation::Stop`] to answer later with [`Switch::set_state`]: until then it waits.
    pub fn connect_state_set(
        &self,
        asked: impl Fn(&Self, bool) -> glib::Propagation + 'static,
    ) -> glib::SignalHandlerId {
        self.connect_closure(
            "state-set",
            false,
            glib::closure_local!(move |switch: &Self, on: bool| asked(switch, on).is_stop()),
        )
    }

    /// Shows that something else is turning it `on` or off right now, without asking for it.
    /// [`Switch::set_state`] ends that wait too.
    pub fn expect(&self, on: bool) {
        self.imp().expect(on);
    }

    /// Whether it asks for frames now: only while something moves or it waits.
    pub fn is_moving(&self) -> bool {
        self.imp().ticker.is_running()
    }
}
