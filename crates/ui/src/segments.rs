// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! One of two or three short options, side by side. A single highlight glides to the one that is
//! picked: its front edge runs ahead, so it stretches on the way and gathers again.

use gtk::glib;
use gtk::subclass::prelude::*;

mod imp {
    use std::cell::{Cell, RefCell};
    use std::sync::OnceLock;
    use std::time::Duration;

    use gtk::glib;
    use gtk::glib::subclass::Signal;
    use gtk::gsk;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use crate::motion::{self, Spring, Ticker};

    pub struct Segments {
        pub buttons: RefCell<Vec<gtk::ToggleButton>>,
        pub picked: Cell<Option<usize>>,
        /// Whether what is picked is only shown, so nobody hears of it.
        pub showing: Cell<bool>,
        /// Whether the options stay at the start instead of sharing the whole width.
        pub packed: Cell<bool>,
        pub ticker: Ticker,
        highlight: gtk::Box,
        /// The left and the right edge of the highlight.
        edges: Cell<Option<(Spring, Spring)>>,
        /// The size the edges were laid out for.
        laid_out: Cell<(i32, i32)>,
    }

    impl Default for Segments {
        fn default() -> Self {
            Self {
                buttons: RefCell::default(),
                picked: Cell::default(),
                showing: Cell::default(),
                packed: Cell::default(),
                ticker: Ticker::default(),
                highlight: gtk::Box::new(gtk::Orientation::Horizontal, 0),
                edges: Cell::default(),
                laid_out: Cell::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Segments {
        const NAME: &'static str = "StSegments";
        type Type = super::Segments;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-segments");
            klass.set_accessible_role(gtk::AccessibleRole::Group);
        }
    }

    impl ObjectImpl for Segments {
        fn signals() -> &'static [Signal] {
            static SIGNALS: OnceLock<Vec<Signal>> = OnceLock::new();
            SIGNALS.get_or_init(|| {
                vec![
                    Signal::builder("picked")
                        .param_types([u32::static_type()])
                        .build(),
                ]
            })
        }

        fn constructed(&self) {
            self.parent_constructed();
            self.highlight.add_css_class("st-highlight");
            self.highlight.set_can_target(false);
            self.highlight.set_parent(&*self.obj());
        }

        fn dispose(&self) {
            for button in self.buttons.take() {
                button.unparent();
            }
            self.highlight.unparent();
        }
    }

    impl WidgetImpl for Segments {
        fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let sizes = self.sizes(orientation);
            if orientation == gtk::Orientation::Horizontal {
                let minimum = sizes.iter().map(|size| size.0).sum();
                let natural = sizes.iter().map(|size| size.1).sum();
                return (minimum, natural, -1, -1);
            }
            let minimum = sizes.iter().map(|size| size.0).max().unwrap_or(0);
            let natural = sizes.iter().map(|size| size.1).max().unwrap_or(0);
            (minimum, natural, -1, -1)
        }

        #[expect(
            clippy::cast_possible_truncation,
            reason = "places of the parts of a control in pixels"
        )]
        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            let places = self.places(width);
            for (button, (start, long)) in self.buttons.borrow().iter().zip(&places) {
                if button.should_layout() {
                    button.allocate(*long, height, -1, Some(shift(*start)));
                }
            }
            let place = self.picked.get().and_then(|picked| places.get(picked));
            let (start, long) = place.copied().unwrap_or_default();
            let (left, right) = (f64::from(start), f64::from(start + long));
            let resized = self.laid_out.replace((width, height)) != (width, height);
            let edges = match self.edges.get() {
                // On its way, or out of sight as nothing is picked.
                Some(edges) if !resized && (self.ticker.is_running() || place.is_none()) => edges,
                _ => (
                    Spring::new(left, motion::MOVE),
                    Spring::new(right, motion::MOVE),
                ),
            };
            self.edges.set(Some(edges));
            let (left, right) = (edges.0.value().round(), edges.1.value().round());
            let (minimum, _, _, _) = self.highlight.measure(gtk::Orientation::Horizontal, -1);
            self.highlight.allocate(
                ((right - left) as i32).max(minimum),
                height,
                -1,
                Some(shift(left as i32)),
            );
        }

        fn unmap(&self) {
            if let Some(mut edges) = self.edges.get() {
                edges.0.jump(edges.0.target());
                edges.1.jump(edges.1.target());
                self.edges.set(Some(edges));
            }
            self.parent_unmap();
        }
    }

    #[expect(clippy::cast_precision_loss, reason = "a place within a control")]
    fn shift(x: i32) -> gsk::Transform {
        gsk::Transform::new().translate(&gtk::graphene::Point::new(x as f32, 0.0))
    }

    impl Segments {
        fn sizes(&self, orientation: gtk::Orientation) -> Vec<(i32, i32)> {
            self.buttons
                .borrow()
                .iter()
                .map(|button| {
                    let (minimum, natural, _, _) = button.measure(orientation, -1);
                    (minimum, natural)
                })
                .collect()
        }

        /// Where each button starts and how long it is.
        fn places(&self, width: i32) -> Vec<(i32, i32)> {
            let sizes = self.sizes(gtk::Orientation::Horizontal);
            let seen: Vec<bool> = self
                .buttons
                .borrow()
                .iter()
                .map(gtk::prelude::WidgetExt::is_visible)
                .collect();
            let count = seen.iter().filter(|seen| **seen).count();
            let count = i32::try_from(count).unwrap_or(1).max(1);
            let natural: i32 = sizes.iter().map(|size| size.1).sum();
            let fits = natural <= width;
            let used: i32 = if fits {
                natural
            } else {
                sizes.iter().map(|size| size.0).sum()
            };
            let more = if self.packed.get() {
                0
            } else {
                (width - used).max(0)
            };
            let mirrored = self.obj().direction() == gtk::TextDirection::Rtl;
            let mut start = 0;
            let mut index = 0;
            seen.iter()
                .zip(&sizes)
                .map(|(seen, size)| {
                    // What is left over goes to all that are there, pixel by pixel.
                    let share = if *seen {
                        index += 1;
                        more / count + i32::from(index <= more % count)
                    } else {
                        0
                    };
                    let long = share + if fits { size.1 } else { size.0 };
                    let place = if mirrored {
                        width - start - long
                    } else {
                        start
                    };
                    start += long;
                    (place, long)
                })
                .collect()
        }

        /// Sends the highlight to the picked button.
        pub fn glide(&self) {
            let segments = self.obj();
            let places = self.places(self.laid_out.get().0);
            let place = self.picked.get().and_then(|picked| places.get(picked));
            let Some((start, long)) = place.copied() else {
                segments.add_css_class("none");
                return;
            };
            // From nowhere it fades in at its place instead of coming from the one before.
            let was_none = segments.has_css_class("none");
            segments.remove_css_class("none");
            let (left, right) = (f64::from(start), f64::from(start + long));
            let Some(mut edges) = self.edges.get() else {
                return;
            };
            if was_none || !segments.is_mapped() || !motion::enabled(&*segments) {
                edges.0.jump(left);
                edges.1.jump(right);
                self.edges.set(Some(edges));
                segments.queue_allocate();
                return;
            }
            let forward = left > edges.0.value();
            edges
                .0
                .set_duration(if forward { motion::MOVE } else { motion::LEAD });
            edges
                .1
                .set_duration(if forward { motion::LEAD } else { motion::MOVE });
            edges.0.aim(left);
            edges.1.aim(right);
            self.edges.set(Some(edges));
            self.ticker
                .run(&*segments, |segments, passed| segments.imp().frame(passed));
        }

        fn frame(&self, passed: Duration) -> glib::ControlFlow {
            let Some(mut edges) = self.edges.get() else {
                return glib::ControlFlow::Break;
            };
            edges.0.step(passed);
            edges.1.step(passed);
            self.edges.set(Some(edges));
            self.obj().queue_allocate();
            if edges.0.at_rest() && edges.1.at_rest() {
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        }
    }
}

glib::wrapper! {
    /// The options. In CSS they are the `button`s of `st-segments`, and `.st-highlight` below
    /// them is what glides.
    pub struct Segments(ObjectSubclass<imp::Segments>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Segments {
    /// The options `names`, with the first one picked.
    pub fn new(names: &[&str]) -> Self {
        Self::of(
            names,
            gtk::AccessibleRole::Group,
            gtk::AccessibleRole::ToggleButton,
        )
    }

    /// The same as tabs, with a line below the picked one: see [`tabs`](crate::tabs()).
    pub(crate) fn tabs(names: &[&str]) -> Self {
        use gtk::prelude::*;
        let tabs = Self::of(
            names,
            gtk::AccessibleRole::TabList,
            gtk::AccessibleRole::Tab,
        );
        tabs.add_css_class("st-tabs");
        tabs.set_halign(gtk::Align::Fill);
        tabs.imp().packed.set(true);
        tabs
    }

    fn of(names: &[&str], role: gtk::AccessibleRole, each: gtk::AccessibleRole) -> Self {
        use gtk::prelude::*;
        let segments: Self = glib::Object::builder()
            .property("accessible-role", role)
            .build();
        segments.imp().picked.set((!names.is_empty()).then_some(0));
        let mut buttons: Vec<gtk::ToggleButton> = Vec::new();
        for (index, name) in names.iter().enumerate() {
            let button = gtk::ToggleButton::builder()
                .label(*name)
                .accessible_role(each)
                .build();
            let is_tab = each == gtk::AccessibleRole::Tab;
            if is_tab {
                button.update_state(&[gtk::accessible::State::Selected(Some(index == 0))]);
            }
            button.set_group(buttons.first());
            button.set_active(index == 0);
            button.set_parent(&segments);
            button.connect_toggled(glib::clone!(
                #[weak]
                segments,
                move |button| {
                    if is_tab {
                        let picked = Some(button.is_active());
                        button.update_state(&[gtk::accessible::State::Selected(picked)]);
                    }
                    let picked = Some(index);
                    if button.is_active() && segments.imp().picked.replace(picked) != picked {
                        segments.imp().glide();
                        if segments.imp().showing.get() {
                            return;
                        }
                        let index = u32::try_from(index).unwrap_or_default();
                        segments.emit_by_name::<()>("picked", &[&index]);
                    }
                }
            ));
            buttons.push(button);
        }
        segments.imp().buttons.replace(buttons);
        segments
    }

    /// The index of the picked option, or `None` while what is set is none of them.
    pub fn picked(&self) -> Option<usize> {
        self.imp().picked.get()
    }

    /// The option at `index`, to hide it, to lock it or to give it a tooltip.
    pub fn option(&self, index: usize) -> Option<gtk::Widget> {
        let buttons = self.imp().buttons.borrow();
        buttons.get(index).cloned().map(glib::object::Cast::upcast)
    }

    /// Shows the option at `index` as the picked one, or none of them, without telling anybody:
    /// that is what is set.
    pub fn show(&self, index: Option<usize>) {
        use gtk::prelude::*;
        let segments = self.imp();
        if segments.picked.get() == index {
            return;
        }
        segments.showing.set(true);
        if let Some(index) = index {
            self.pick(index);
        } else {
            let before = segments.picked.take();
            let button = before.and_then(|before| segments.buttons.borrow().get(before).cloned());
            if let Some(button) = button {
                button.set_active(false);
            }
            segments.glide();
        }
        segments.showing.set(false);
    }

    /// Picks the option at `index`, if there is one, as a click does.
    pub fn pick(&self, index: usize) {
        use gtk::prelude::*;
        let button = self.imp().buttons.borrow().get(index).cloned();
        if let Some(button) = button {
            button.set_active(true);
        }
    }

    /// Calls `picked` with the index of an option once it is picked.
    pub fn connect_picked(&self, picked: impl Fn(&Self, u32) + 'static) -> glib::SignalHandlerId {
        use gtk::prelude::*;
        self.connect_closure(
            "picked",
            false,
            glib::closure_local!(move |segments: &Self, index: u32| picked(segments, index)),
        )
    }

    /// Whether the highlight is on its way.
    pub fn is_moving(&self) -> bool {
        self.imp().ticker.is_running()
    }
}
