// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! One of two or three short options, side by side. A single highlight glides to the one that is
//! picked: its front edge runs ahead, so it stretches on the way and gathers again.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};
    use std::sync::OnceLock;
    use std::time::Duration;

    use gtk::glib;
    use gtk::glib::subclass::Signal;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{gdk, graphene, gsk};

    use crate::motion::{self, Spring, Ticker};

    /// How high the line below the picked tab is.
    const LINE: i32 = 3;

    pub struct Segments {
        pub buttons: RefCell<Vec<gtk::ToggleButton>>,
        pub picked: Cell<Option<usize>>,
        /// Whether what is picked is only shown, so nobody hears of it.
        pub showing: Cell<bool>,
        /// Whether the options stay at the start instead of sharing the whole width.
        pub packed: Cell<bool>,
        pub is_tabs: Cell<bool>,
        /// How much of its room each option has, for one that comes or goes.
        rooms: RefCell<Vec<Spring>>,
        /// Where each option starts and how long it is.
        places: RefCell<Vec<(i32, i32)>>,
        /// What the menu with the options says that have no room, if there is one.
        pub more: OnceCell<gtk::MenuButton>,
        pub ticker: Ticker,
        highlight: gtk::Box,
        /// The left and the right edge of the highlight.
        edges: Cell<Option<(Spring, Spring)>>,
        /// The size the edges were laid out for.
        laid_out: Cell<(i32, i32)>,
        /// Changes with each frame.
        odd: Cell<bool>,
    }

    impl Default for Segments {
        fn default() -> Self {
            Self {
                buttons: RefCell::default(),
                picked: Cell::default(),
                showing: Cell::default(),
                packed: Cell::default(),
                is_tabs: Cell::default(),
                rooms: RefCell::default(),
                places: RefCell::default(),
                more: OnceCell::new(),
                ticker: Ticker::default(),
                highlight: gtk::Box::new(gtk::Orientation::Horizontal, 0),
                edges: Cell::default(),
                laid_out: Cell::default(),
                odd: Cell::default(),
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
            if let Some(more) = self.more.get() {
                more.unparent();
            }
            self.highlight.unparent();
        }
    }

    impl WidgetImpl for Segments {
        fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let sizes = self.sizes(orientation);
            if orientation == gtk::Orientation::Horizontal {
                let natural = sizes.iter().map(|size| size.1).sum();
                let minimum = if self.more.get().is_some() {
                    // One of them, with the menu for the others.
                    let widest = sizes.iter().map(|size| size.0).max();
                    (widest.unwrap_or(0) + self.menu_width()).min(natural)
                } else {
                    sizes.iter().map(|size| size.0).sum()
                };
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
                button.set_child_visible(*long > 0);
                if button.should_layout() && *long > 0 {
                    // One that comes or goes is seen through its room.
                    let whole = button
                        .measure(gtk::Orientation::Horizontal, -1)
                        .0
                        .max(*long);
                    let start = *start + (*long - whole) / 2;
                    button.allocate(whole, height, -1, Some(shift(start)));
                }
            }
            self.places.replace(places.clone());
            self.place_menu(&places, width, height);
            let place = self.picked.get().and_then(|picked| places.get(picked));
            let (start, long) = place.copied().unwrap_or_default();
            let (left, right) = (f64::from(start), f64::from(start + long));
            let resized = self.laid_out.replace((width, height)) != (width, height);
            let edges = match self.edges.get() {
                // On its way, or out of sight as nothing is picked.
                Some(edges) if !resized && (self.ticker.is_running() || place.is_none()) => edges,
                Some(mut edges) if self.changes() => {
                    edges.0.aim(left);
                    edges.1.aim(right);
                    edges
                }
                _ => (
                    Spring::new(left, motion::MOVE),
                    Spring::new(right, motion::MOVE),
                ),
            };
            self.edges.set(Some(edges));
            let (left, right) = (edges.0.value().round(), edges.1.value().round());
            let (minimum, _, _, _) = self.highlight.measure(gtk::Orientation::Horizontal, -1);
            let long = ((right - left) as i32).max(minimum);
            let high = if self.is_tabs.get() { LINE } else { height };
            let place = f64::from(height - high) as f32;
            let place = shift(left as i32).translate(&graphene::Point::new(0.0, place));
            self.highlight.allocate(long, high, -1, Some(place));
        }

        #[expect(clippy::cast_precision_loss, reason = "places within a control")]
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            self.draw_all_again(snapshot);
            if !self.changes() {
                self.parent_snapshot(snapshot);
                return;
            }
            let segments = self.obj();
            segments.snapshot_child(&self.highlight, snapshot);
            let (buttons, places) = (self.buttons.borrow(), self.places.borrow());
            for (index, (button, (start, long))) in buttons.iter().zip(&*places).enumerate() {
                let room = self.room(index).clamp(0.0, 1.0);
                if room > 0.0 {
                    let (start, long) = (*start as f32, *long as f32);
                    let high = segments.height() as f32;
                    snapshot.push_clip(&graphene::Rect::new(start, 0.0, long, high));
                    snapshot.push_opacity(room);
                    segments.snapshot_child(button, snapshot);
                    snapshot.pop();
                    snapshot.pop();
                }
            }
        }

        fn unmap(&self) {
            for (index, room) in self.rooms.borrow_mut().iter_mut().enumerate() {
                room.jump(room.target());
                self.leave(index, *room);
            }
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
        /// Has GTK draw all of it again instead of what it takes for changed: at a fractional scale,
        /// that left a trace of the highlight behind. A color nobody can see is another one in each
        /// frame.
        #[expect(clippy::cast_precision_loss, reason = "the size of a control")]
        fn draw_all_again(&self, snapshot: &gtk::Snapshot) {
            let odd = !self.odd.get();
            self.odd.set(odd);
            let unseen = gdk::RGBA::new(0.0, 0.0, 0.0, if odd { 0.001 } else { 0.002 });
            let (wide, high) = (self.obj().width() as f32, self.obj().height() as f32);
            snapshot.append_color(&unseen, &graphene::Rect::new(0.0, 0.0, wide, high));
        }

        fn sizes(&self, orientation: gtk::Orientation) -> Vec<(i32, i32)> {
            let is_long = orientation == gtk::Orientation::Horizontal;
            let buttons = self.buttons.borrow();
            let sizes = buttons.iter().enumerate().map(|(index, button)| {
                let (minimum, natural, _, _) = button.measure(orientation, -1);
                if is_long {
                    (self.part(index, minimum), self.part(index, natural))
                } else {
                    (minimum, natural)
                }
            });
            sizes.collect()
        }

        /// How much of its room the option at `index` has, from 0 to 1.
        fn room(&self, index: usize) -> f64 {
            self.rooms.borrow().get(index).map_or(1.0, Spring::value)
        }

        /// As much of `long` as the option at `index` has room for.
        #[expect(clippy::cast_possible_truncation, reason = "a length in pixels")]
        fn part(&self, index: usize, long: i32) -> i32 {
            (f64::from(long) * self.room(index).clamp(0.0, 1.0)).round() as i32
        }

        /// Whether an option comes or goes.
        fn changes(&self) -> bool {
            self.rooms.borrow().iter().any(|room| !room.at_rest())
        }

        /// Takes the option at `index` away once it has no `room` left.
        fn leave(&self, index: usize, room: Spring) {
            if room.at_rest()
                && room.target() <= 0.0
                && let Some(button) = self.buttons.borrow().get(index)
            {
                button.set_visible(false);
            }
        }

        pub fn is_offered(&self, index: usize) -> bool {
            let goes = self
                .rooms
                .borrow()
                .get(index)
                .is_some_and(|room| room.target() <= 0.0);
            let buttons = self.buttons.borrow();
            !goes && buttons.get(index).is_some_and(WidgetExt::is_visible)
        }

        /// Lets the option at `index` come, or go.
        pub fn offer(&self, index: usize, offered: bool) {
            let segments = self.obj();
            let Some(button) = self.buttons.borrow().get(index).cloned() else {
                return;
            };
            let to = if offered { 1.0 } else { 0.0 };
            // Before the options have their places there is nothing to move from.
            let placed = self.edges.get().is_some();
            let moves = placed && segments.is_mapped() && motion::enabled(&*segments);
            let room = {
                let mut rooms = self.rooms.borrow_mut();
                let count = self.buttons.borrow().len();
                rooms.resize(count, Spring::new(1.0, motion::MOVE));
                let Some(room) = rooms.get_mut(index) else {
                    return;
                };
                if offered && !button.is_visible() {
                    room.jump(0.0);
                }
                if moves {
                    room.aim(to);
                } else {
                    room.jump(to);
                }
                *room
            };
            if offered {
                button.set_visible(true);
            }
            self.leave(index, room);
            segments.queue_resize();
            if moves {
                self.run();
            }
        }

        /// Every option has all its room.
        pub fn forget_rooms(&self) {
            self.rooms.take();
        }

        fn run(&self) {
            self.ticker.run(&*self.obj(), |segments, passed| {
                segments.imp().frame(passed)
            });
        }

        fn menu_width(&self) -> i32 {
            let more = self.more.get();
            more.map_or(0, |more| more.measure(gtk::Orientation::Horizontal, -1).1)
        }

        /// Puts the menu after the last option if it has any.
        fn place_menu(&self, places: &[(i32, i32)], width: i32, height: i32) {
            let Some(more) = self.more.get() else {
                return;
            };
            let needed = places.iter().any(|(_, long)| *long == 0);
            more.set_child_visible(needed);
            if needed {
                let used: i32 = places.iter().map(|(_, long)| long).sum();
                // The options left it its part of the room.
                let long = if self.packed.get() {
                    self.menu_width()
                } else {
                    (width - used).max(self.menu_width())
                };
                let mirrored = self.obj().direction() == gtk::TextDirection::Rtl;
                let start = if mirrored { width - used - long } else { used };
                more.allocate(long, height, -1, Some(shift(start)));
            }
        }

        /// The options that have no room, with their names.
        pub fn left_out(&self) -> Vec<(usize, glib::GString)> {
            let buttons = self.buttons.borrow();
            let left = buttons.iter().enumerate();
            // One that was removed only stays until it has faded.
            left.filter(|(_, button)| button.is_visible() && !button.is_child_visible())
                .map(|(index, button)| (index, super::name_of(button)))
                .collect()
        }

        /// The same as [`places`](Self::places) with a menu for what has no room.
        fn places_with_menu(&self, width: i32) -> Vec<(i32, i32)> {
            let sizes = self.sizes(gtk::Orientation::Horizontal);
            let natural: Vec<i32> = sizes.iter().map(|size| size.1).collect();
            let room = if natural.iter().sum::<i32>() <= width {
                width
            } else {
                (width - self.menu_width()).max(0)
            };
            let mirrored = self.obj().direction() == gtk::TextDirection::Rtl;
            let mut start = 0;
            let mut fits = super::fits(&natural, self.picked.get(), room);
            if room < width && !self.packed.get() {
                super::fill(&mut fits, room);
            }
            fits.into_iter()
                .map(|long| {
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

        /// Where each button starts and how long it is.
        fn places(&self, width: i32) -> Vec<(i32, i32)> {
            if self.more.get().is_some() {
                return self.places_with_menu(width);
            }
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
                .enumerate()
                .map(|(at, (seen, size))| {
                    // What is left over goes to all that are there, pixel by pixel.
                    let share = if *seen {
                        index += 1;
                        self.part(at, more / count + i32::from(index <= more % count))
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
            self.run();
        }

        fn frame(&self, passed: Duration) -> glib::ControlFlow {
            let Some(mut edges) = self.edges.get() else {
                return glib::ControlFlow::Break;
            };
            edges.0.step(passed);
            edges.1.step(passed);
            self.edges.set(Some(edges));
            let changes = self.changes();
            if changes {
                let mut rooms = self.rooms.borrow_mut();
                for room in rooms.iter_mut() {
                    room.step(passed);
                }
                let rooms_now = rooms.clone();
                drop(rooms);
                for (index, room) in rooms_now.into_iter().enumerate() {
                    self.leave(index, room);
                }
                self.obj().queue_resize();
            } else {
                self.obj().queue_allocate();
            }
            if !changes && edges.0.at_rest() && edges.1.at_rest() {
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        }
    }
}

fn name_of(button: &gtk::ToggleButton) -> glib::GString {
    button.label().unwrap_or_default()
}

/// How long each option of the lengths `long` is within `room`, 0 for those that have none. They
/// keep their order, and the one that is `picked` is always there.
fn fits(long: &[i32], picked: Option<usize>, room: i32) -> Vec<i32> {
    let of_picked = picked.and_then(|picked| long.get(picked));
    let mut left = room - of_picked.copied().unwrap_or_default();
    let mut is_full = false;
    long.iter()
        .enumerate()
        .map(|(index, &long)| {
            if Some(index) == picked {
                return long.min(room);
            }
            is_full |= long > left;
            if is_full {
                return 0;
            }
            left -= long;
            long
        })
        .collect()
}

/// Shares what is left of `room` among the options of the lengths `long` that are there, and the menu
/// beside them, pixel by pixel. The menu gets its part by what stays free after them.
fn fill(long: &mut [i32], room: i32) {
    let left = (room - long.iter().sum::<i32>()).max(0);
    let there = long.iter().filter(|long| **long > 0).count();
    let count = i32::try_from(there).unwrap_or(0) + 1;
    for (index, long) in (1..).zip(long.iter_mut().filter(|long| **long > 0)) {
        *long += left / count + i32::from(index <= left % count);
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

    /// The same as tabs, with a line below the picked one. [`tabs`](crate::tabs()) has pages for
    /// them too.
    pub fn tabs(names: &[&str]) -> Self {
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
        let segments: Self = glib::Object::builder()
            .property("accessible-role", role)
            .build();
        segments.imp().is_tabs.set(each == gtk::AccessibleRole::Tab);
        segments.fill(names, 0);
        segments
    }

    /// Has other options from now on, with the one at `picked` picked, without telling anybody.
    pub fn set_names(&self, names: &[&str], picked: usize) {
        for button in self.imp().buttons.take() {
            button.unparent();
        }
        self.imp().forget_rooms();
        self.fill(names, picked);
        if let Some(more) = self.imp().more.get() {
            // The last one for the Tab key.
            more.insert_before(self, None::<&gtk::Widget>);
        }
        self.queue_resize();
    }

    /// Puts what has no room into a menu at the end, whose button says `text`, instead of asking for
    /// the width of all of them. For options that come and go, such as devices.
    pub fn set_more(&self, text: &str) {
        let popover = gtk::Popover::builder().has_arrow(false).build();
        crate::appear(&popover);
        let more = self.imp().more.get_or_init(|| {
            let more = gtk::MenuButton::builder().label(text).build();
            more.set_parent(self);
            more
        });
        more.set_popover(Some(&popover));
        crate::open_inward(more);
        popover.connect_show(glib::clone!(
            #[weak(rename_to = segments)]
            self,
            move |popover| popover.set_child(Some(&segments.menu(popover)))
        ));
        self.queue_resize();
    }

    fn menu(&self, popover: &gtk::Popover) -> gtk::Box {
        let items = gtk::Box::new(gtk::Orientation::Vertical, 0);
        for (index, name) in self.imp().left_out() {
            let text = gtk::Label::builder().label(name).xalign(0.0).build();
            let item = gtk::Button::builder().child(&text).build();
            item.add_css_class("st-item-button");
            item.connect_clicked(glib::clone!(
                #[weak(rename_to = segments)]
                self,
                #[weak]
                popover,
                move |_| {
                    popover.popdown();
                    segments.pick(index);
                }
            ));
            items.append(&item);
        }
        items
    }

    fn fill(&self, names: &[&str], picked: usize) {
        let segments = self;
        let picked = (!names.is_empty()).then(|| picked.min(names.len() - 1));
        segments.imp().picked.set(picked);
        let is_tab = segments.imp().is_tabs.get();
        let each = if is_tab {
            gtk::AccessibleRole::Tab
        } else {
            gtk::AccessibleRole::ToggleButton
        };
        let mut buttons: Vec<gtk::ToggleButton> = Vec::new();
        for (index, name) in names.iter().enumerate() {
            let button = gtk::ToggleButton::builder()
                .label(*name)
                .accessible_role(each)
                .build();
            if is_tab {
                button.update_state(&[gtk::accessible::State::Selected(Some(
                    Some(index) == picked,
                ))]);
            }
            button.set_group(buttons.first());
            button.set_active(Some(index) == picked);
            button.set_parent(segments);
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
    }

    /// The index of the picked option, or `None` while what is set is none of them.
    pub fn picked(&self) -> Option<usize> {
        self.imp().picked.get()
    }

    /// The option at `index`, to lock it or to give it a tooltip.
    pub fn option(&self, index: usize) -> Option<gtk::Widget> {
        let buttons = self.imp().buttons.borrow();
        buttons.get(index).cloned().map(glib::object::Cast::upcast)
    }

    /// Lets the option at `index` come, or go if it isn't `offered`, such as a mode that only the
    /// device itself can choose. The others make room for it.
    pub fn offer(&self, index: usize, offered: bool) {
        if self.is_offered(index) != offered {
            self.imp().offer(index, offered);
        }
    }

    /// Whether the option at `index` is there, or on its way.
    pub fn is_offered(&self, index: usize) -> bool {
        self.imp().is_offered(index)
    }

    /// Shows the option at `index` as the picked one, or none of them, without telling anybody:
    /// that is what is set.
    pub fn show(&self, index: Option<usize>) {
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
        let button = self.imp().buttons.borrow().get(index).cloned();
        if let Some(button) = button {
            button.set_active(true);
        }
    }

    /// Calls `picked` with the index of an option once it is picked.
    pub fn connect_picked(&self, picked: impl Fn(&Self, u32) + 'static) -> glib::SignalHandlerId {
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

#[cfg(test)]
mod tests {
    use super::{fill, fits};

    #[test]
    fn what_has_no_room_goes_from_the_end() {
        let long = [40, 50, 60, 20];
        assert_eq!(fits(&long, Some(0), 170), [40, 50, 60, 20]);
        assert_eq!(fits(&long, Some(0), 160), [40, 50, 60, 0]);
        // The small one doesn't jump the queue.
        assert_eq!(fits(&long, Some(0), 120), [40, 50, 0, 0]);
    }

    #[test]
    fn the_room_beside_the_menu_is_shared() {
        let mut long = [40, 50, 0, 20];
        // 11 are left: 3 for each option, 2 for the menu
        fill(&mut long, 121);
        assert_eq!(long, [43, 53, 0, 23]);
        fill(&mut long, 100);
        assert_eq!(long, [43, 53, 0, 23]);
        fill(&mut [], 50);
    }

    #[test]
    fn the_picked_one_is_always_there() {
        let long = [40, 50, 60, 20];
        assert_eq!(fits(&long, Some(3), 120), [40, 50, 0, 20]);
        assert_eq!(fits(&long, Some(2), 50), [0, 0, 50, 0]);
        assert_eq!(fits(&[], None, 50), [0; 0]);
    }
}
