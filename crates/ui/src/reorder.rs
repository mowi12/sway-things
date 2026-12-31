// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Rows whose order can be changed. A row that is taken at its handle lifts and goes with the
//! pointer, the others make room for it, and it settles where it is let go. Alt with the arrow keys
//! does the same.
//!
//! [`drag_picture`] is for what is dragged from one place to another one.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene};

use crate::style;

mod imp {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{glib, graphene, gsk};

    use crate::motion::{self, Spring, Ticker};

    pub struct Item {
        pub row: gtk::Widget,
        pub handle: gtk::Widget,
        /// Where its top is, and how high it is.
        place: Spring,
        high: i32,
    }

    impl Item {
        pub fn new(row: gtk::Widget, handle: gtk::Widget) -> Self {
            Self {
                row,
                handle,
                place: Spring::new(0.0, motion::LEAD),
                high: 0,
            }
        }
    }

    /// The row that changes its place.
    #[derive(Debug, Clone, Copy)]
    pub struct Carried {
        /// Where it was and where it is among the rows.
        pub from: usize,
        pub at: usize,
        /// Where its top was when it was taken, while it goes with the pointer.
        taken: Option<f64>,
    }

    type Moved = Rc<dyn Fn(usize, usize)>;

    #[derive(Default)]
    pub struct Reorder {
        pub items: RefCell<Vec<Item>>,
        pub carried: Cell<Option<Carried>>,
        pub moved: RefCell<Option<Moved>>,
        pub settled: RefCell<Option<Rc<dyn Fn()>>>,
        /// How many of the first rows can change their places, if not all of them.
        pub movable: Cell<Option<usize>>,
        ticker: Ticker,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Reorder {
        const NAME: &'static str = "StReorder";
        type Type = super::Reorder;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-reorder");
            klass.set_accessible_role(gtk::AccessibleRole::List);
        }
    }

    impl ObjectImpl for Reorder {
        fn dispose(&self) {
            for item in self.items.take() {
                item.row.unparent();
            }
        }
    }

    impl WidgetImpl for Reorder {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let items = self.items.borrow();
            let sizes = items
                .iter()
                .map(|item| item.row.measure(orientation, for_size));
            let (least, natural) = if orientation == gtk::Orientation::Horizontal {
                sizes.fold((0, 0), |all, (least, natural, _, _)| {
                    (all.0.max(least), all.1.max(natural))
                })
            } else {
                // Each row gets the height it wants.
                let high = sizes.map(|(_, natural, _, _)| natural).sum();
                (high, high)
            };
            (least, natural, -1, -1)
        }

        #[expect(clippy::cast_possible_truncation, reason = "places in pixels")]
        fn size_allocate(&self, width: i32, _: i32, _: i32) {
            for item in self.items.borrow_mut().iter_mut() {
                item.high = item.row.measure(gtk::Orientation::Vertical, width).1;
            }
            self.aim();
            for item in self.items.borrow().iter() {
                let place = graphene::Point::new(0.0, item.place.value() as f32);
                let place = gsk::Transform::new().translate(&place);
                item.row.allocate(width, item.high, -1, Some(place));
            }
        }

        /// The row that is carried is above the others.
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let list = self.obj();
            let carried = self.carried.get().map(|carried| carried.at);
            let items = self.items.borrow();
            for (index, item) in items.iter().enumerate() {
                if Some(index) != carried {
                    list.snapshot_child(&item.row, snapshot);
                }
            }
            if let Some(item) = carried.and_then(|at| items.get(at)) {
                list.snapshot_child(&item.row, snapshot);
            }
        }

        fn unmap(&self) {
            self.parent_unmap();
            self.finish();
        }
    }

    impl Reorder {
        /// Sends each row to its place, or puts it there if nothing moves.
        fn aim(&self) {
            let held = self.carried.get().filter(|carried| carried.taken.is_some());
            let mut top = 0.0;
            for (index, item) in self.items.borrow_mut().iter_mut().enumerate() {
                if held.is_none_or(|held| held.at != index) {
                    if self.ticker.is_running() {
                        item.place.aim(top);
                    } else {
                        item.place.jump(top);
                    }
                }
                top += f64::from(item.high);
            }
        }

        fn go(&self) {
            let list = self.obj();
            if !list.is_mapped() || !motion::enabled(&*list) {
                list.queue_allocate();
                self.land();
                return;
            }
            self.ticker.run(&*list, |list, passed| {
                let imp = list.imp();
                let mut rests = true;
                for item in imp.items.borrow_mut().iter_mut() {
                    item.place.step(passed);
                    rests &= item.place.at_rest();
                }
                list.queue_allocate();
                if !rests {
                    return glib::ControlFlow::Continue;
                }
                imp.land();
                glib::ControlFlow::Break
            });
            self.aim();
        }

        /// The carried row has arrived: tells where it went.
        fn land(&self) {
            let Some(carried) = self.carried.get().filter(|now| now.taken.is_none()) else {
                return;
            };
            self.carried.set(None);
            let moved = self.moved.borrow().clone();
            if let Some(moved) = moved.filter(|_| carried.at != carried.from) {
                moved(carried.from, carried.at);
            }
            self.tell_settled();
        }

        fn tell_settled(&self) {
            let settled = self.settled.borrow().clone();
            if let Some(settled) = settled.filter(|_| self.carried.get().is_none()) {
                settled();
            }
        }

        /// Ends what is on its way before something else begins: a row that was let go has its
        /// place already, so that is told now and not only once it has glided there. One that is
        /// still held goes back.
        pub fn finish(&self) {
            if self.carried.get().is_some_and(|now| now.taken.is_none()) {
                self.land();
            } else {
                self.give_up();
            }
        }

        /// [`finish`](Self::finish)es the move of any row but the one at `at`, and says where that
        /// one is afterwards: who hears of the move may show other rows.
        fn finish_others(&self, at: usize) -> Option<usize> {
            if self.carried.get().is_none_or(|carried| carried.at == at) {
                return Some(at);
            }
            let row = self.items.borrow().get(at).map(|item| item.row.clone())?;
            self.finish();
            let items = self.items.borrow();
            items.iter().position(|item| item.row == row)
        }

        /// How many of the first rows can change their places.
        pub fn movable(&self) -> usize {
            let count = self.items.borrow().len();
            self.movable.get().map_or(count, |most| most.min(count))
        }

        /// Sends the rows to the order of `rows`.
        pub fn arrange(&self, rows: &[gtk::Widget]) {
            self.give_up();
            let place = |item: &Item| rows.iter().position(|row| *row == item.row);
            let is_there = self.items.borrow().iter().map(place).is_sorted();
            if !is_there {
                self.items
                    .borrow_mut()
                    .sort_by_key(|item| place(item).unwrap_or(usize::MAX));
                self.go();
            }
        }

        /// Puts the row that is on its way back to where it was.
        fn give_up(&self) {
            if let Some(carried) = self.carried.take() {
                self.lift(carried.at, false);
                self.shift(carried.at, carried.from);
                self.tell_settled();
            }
        }

        fn lift(&self, at: usize, lifts: bool) {
            if let Some(item) = self.items.borrow().get(at) {
                if lifts {
                    item.row.add_css_class("st-carried");
                } else {
                    item.row.remove_css_class("st-carried");
                }
            }
        }

        fn shift(&self, from: usize, to: usize) {
            let mut items = self.items.borrow_mut();
            if from < items.len() && to < items.len() {
                let item = items.remove(from);
                items.insert(to, item);
            }
        }

        /// Takes the row at `at`, which may still be on its way from somewhere else.
        pub fn take(&self, at: usize) {
            let Some(at) = self.finish_others(at) else {
                return;
            };
            let from = self
                .carried
                .get()
                .map(|carried| if carried.at == at { carried.from } else { at });
            let taken = self.items.borrow().get(at).map(|item| item.place.value());
            self.carried.set(Some(Carried {
                from: from.unwrap_or(at),
                at,
                taken,
            }));
            self.lift(at, true);
        }

        /// The row that is carried is `far` from where it was taken.
        pub fn carry(&self, far: f64) {
            let Some(mut carried) = self.carried.get() else {
                return;
            };
            let Some(taken) = carried.taken else {
                return;
            };
            let at = {
                let mut items = self.items.borrow_mut();
                let movable = items.iter().take(self.movable.get().unwrap_or(usize::MAX));
                let highs: Vec<f64> = movable.map(|item| f64::from(item.high)).collect();
                let high = highs.get(carried.at).copied().unwrap_or_default();
                let most = (highs.iter().sum::<f64>() - high).max(0.0);
                let top = (taken + far).clamp(0.0, most);
                if let Some(item) = items.get_mut(carried.at) {
                    item.place.jump(top);
                }
                super::place_for(&highs, carried.at, top)
            };
            if at != carried.at {
                self.shift(carried.at, at);
                carried.at = at;
                self.carried.set(Some(carried));
                self.go();
            }
            self.obj().queue_allocate();
        }

        /// Lets the row go, to where there is room for it, or `back` to where it was.
        pub fn drop(&self, back: bool) {
            let Some(mut carried) = self.carried.get() else {
                return;
            };
            self.lift(carried.at, false);
            if back {
                self.shift(carried.at, carried.from);
                carried.at = carried.from;
            }
            carried.taken = None;
            self.carried.set(Some(carried));
            self.go();
        }

        /// Moves the row at `at` by one place, as the keys do. Further steps can follow at once.
        pub fn step(&self, at: usize, down: bool) {
            let Some(at) = self.finish_others(at) else {
                return;
            };
            let count = self.movable();
            let to = if down {
                Some(at + 1)
            } else {
                at.checked_sub(1)
            };
            let Some(to) = to.filter(|to| at.max(*to) < count) else {
                return;
            };
            let from = self.carried.get().filter(|carried| carried.at == at);
            self.shift(at, to);
            self.carried.set(Some(Carried {
                from: from.map_or(at, |carried| carried.from),
                at: to,
                taken: None,
            }));
            self.go();
        }

        pub fn is_moving(&self) -> bool {
            self.ticker.is_running()
        }
    }
}

/// Where the row at `at` belongs with its top at `top`, among rows as high as `highs`: it changes
/// places with the next one once it covers half of it.
fn place_for(highs: &[f64], at: usize, top: f64) -> usize {
    // Without it, the others are one below the other, and it goes after those it is beyond.
    let others = highs.iter().enumerate().filter(|(index, _)| *index != at);
    let mut start = 0.0;
    let mut place = 0;
    for (_, high) in others {
        if top < start + high / 2.0 {
            break;
        }
        start += high;
        place += 1;
    }
    place
}

glib::wrapper! {
    /// The rows. In CSS it is `st-reorder`, and the row that is carried has `.st-carried`.
    pub struct Reorder(ObjectSubclass<imp::Reorder>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Reorder {
    fn default() -> Self {
        let list: Self = glib::Object::new();
        list.follow_pointer();
        list.follow_keys();
        list
    }
}

impl Reorder {
    /// Adds `row` at the end. It is taken at its `handle`, which is a part of it.
    pub fn append(&self, row: &impl IsA<gtk::Widget>, handle: &impl IsA<gtk::Widget>) {
        let (row, handle) = (row.as_ref(), handle.as_ref());
        handle.set_cursor_from_name(Some("grab"));
        row.set_parent(self);
        let item = imp::Item::new(row.clone(), handle.clone());
        self.imp().items.borrow_mut().push(item);
    }

    /// Takes `row` out.
    pub fn remove(&self, row: &impl IsA<gtk::Widget>) {
        self.imp().finish();
        let mut items = self.imp().items.borrow_mut();
        let at = items.iter().position(|item| item.row == *row.as_ref());
        let item = at.map(|at| items.remove(at));
        drop(items);
        if let Some(item) = item {
            item.row.unparent();
        }
    }

    /// Lets only the first `count` rows change their places, among each other.
    pub fn set_movable(&self, count: usize) {
        self.imp().movable.set(Some(count));
        for (index, item) in self.imp().items.borrow().iter().enumerate() {
            let cursor = if index < count { Some("grab") } else { None };
            item.handle.set_cursor_from_name(cursor);
        }
    }

    /// Lets the rows glide to the order of `rows`, without telling anybody.
    pub fn arrange(&self, rows: &[gtk::Widget]) {
        self.imp().arrange(rows);
    }

    /// Whether a row is carried by the pointer, or on its way to where that let it go.
    pub fn is_carrying(&self) -> bool {
        self.imp().carried.get().is_some()
    }

    /// Takes all rows out.
    pub fn clear(&self) {
        self.imp().carried.set(None);
        for item in self.imp().items.take() {
            item.row.unparent();
        }
    }

    /// The rows, in the order they are shown.
    pub fn rows(&self) -> Vec<gtk::Widget> {
        let items = self.imp().items.borrow();
        items.iter().map(|item| item.row.clone()).collect()
    }

    /// Calls `moved` once a row has another place, at the latest when the next one is taken or the
    /// list goes off screen, with the one it had and the one it has now.
    pub fn connect_moved(&self, moved: impl Fn(usize, usize) + 'static) {
        let moved: Rc<dyn Fn(usize, usize)> = Rc::new(moved);
        self.imp().moved.replace(Some(moved));
    }

    /// Calls `settled` once no row is on its way anymore, after [`Reorder::connect_moved`] was told:
    /// from then on other rows can be shown without taking one away from under the pointer.
    pub fn connect_settled(&self, settled: impl Fn() + 'static) {
        self.imp().settled.replace(Some(Rc::new(settled)));
    }

    /// Tells the move of a row that was let go and is still gliding to its place. One that is held
    /// goes back.
    pub fn finish(&self) {
        self.imp().finish();
    }

    /// Moves the row at `at` one place up or `down`, as Alt with an arrow key does.
    pub fn step(&self, at: usize, down: bool) {
        self.imp().step(at, down);
    }

    /// Whether a row is on its way.
    pub fn is_moving(&self) -> bool {
        self.imp().is_moving()
    }

    /// The row whose handle is at a place.
    fn handle_at(&self, x: f64, y: f64) -> Option<usize> {
        #[expect(clippy::cast_possible_truncation, reason = "a place in pixels")]
        let point = graphene::Point::new(x as f32, y as f32);
        let items = self.imp().items.borrow();
        items.iter().take(self.imp().movable()).position(|item| {
            let area = item.handle.compute_bounds(self);
            // The handle is small, so a bit around it counts too.
            area.is_some_and(|area| area.inset_r(-8.0, -8.0).contains_point(&point))
        })
    }

    fn follow_pointer(&self) {
        // The pointer is followed on the list, as the handle moves with it.
        let drag = gtk::GestureDrag::new();
        drag.connect_drag_begin(glib::clone!(
            #[weak(rename_to = list)]
            self,
            move |drag, x, y| {
                let taken = list.handle_at(x, y).filter(|_| list.is_sensitive());
                if let Some(at) = taken {
                    drag.set_state(gtk::EventSequenceState::Claimed);
                    list.set_cursor_from_name(Some("grabbing"));
                    list.imp().take(at);
                } else {
                    drag.set_state(gtk::EventSequenceState::Denied);
                }
            }
        ));
        drag.connect_drag_update(glib::clone!(
            #[weak(rename_to = list)]
            self,
            move |_, _, far| list.imp().carry(far)
        ));
        drag.connect_drag_end(glib::clone!(
            #[weak(rename_to = list)]
            self,
            move |_, _, _| {
                list.set_cursor(None);
                list.imp().drop(false);
            }
        ));
        drag.connect_cancel(glib::clone!(
            #[weak(rename_to = list)]
            self,
            move |_, _| {
                list.set_cursor(None);
                list.imp().drop(true);
            }
        ));
        self.add_controller(drag);
    }

    fn follow_keys(&self) {
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = list)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, state| {
                let down = match key {
                    gdk::Key::Up | gdk::Key::KP_Up => false,
                    gdk::Key::Down | gdk::Key::KP_Down => true,
                    _ => return glib::Propagation::Proceed,
                };
                let focused = list.focus_child();
                let at = focused.and_then(|row| list.rows().iter().position(|one| *one == row));
                match at {
                    Some(at) if state.contains(gdk::ModifierType::ALT_MASK) => {
                        list.step(at, down);
                        glib::Propagation::Stop
                    }
                    _ => glib::Propagation::Proceed,
                }
            }
        ));
        self.add_controller(keys);
    }
}

/// Has what `source` drags look like `widget`, lifted and held where it was taken, while `widget`
/// itself is faint until it is let go. For a drag from one list to another one: within one list
/// there is [`Reorder`].
pub fn drag_picture(source: &gtk::DragSource, widget: &impl IsA<gtk::Widget>) {
    let widget = widget.as_ref();
    // Once the drag begins, the gesture doesn't know its place anymore.
    let pressed: Rc<Cell<Option<(f64, f64)>>> = Rc::default();
    source.connect_begin(glib::clone!(
        #[strong]
        pressed,
        move |source, _| pressed.set(source.point(None))
    ));
    source.connect_drag_begin(glib::clone!(
        #[weak]
        widget,
        move |source, drag| {
            let picture = gtk::WidgetPaintable::new(Some(&widget)).current_image();
            let picture = gtk::Picture::for_paintable(&picture);
            picture.set_can_shrink(false);
            let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
            card.add_css_class("st-dragged-card");
            if widget.has_css_class("st-card") {
                card.add_css_class("st-of-card");
            }
            card.append(&picture);
            // Room for the shadow.
            let whole = gtk::Box::new(gtk::Orientation::Vertical, 0);
            whole.add_css_class(style::ROOT);
            whole.add_css_class("st-dragged");
            whole.append(&card);
            gtk::DragIcon::for_drag(drag).set_child(Some(&whole));
            let at = pressed.get().and_then(|(x, y)| {
                #[expect(clippy::cast_possible_truncation, reason = "a place in pixels")]
                let point = graphene::Point::new(x as f32, y as f32);
                source.widget()?.compute_point(&widget, &point)
            });
            if let Some(at) = at {
                #[expect(clippy::cast_possible_truncation, reason = "a place in pixels")]
                drag.set_hotspot(at.x() as i32 + SHADOW, at.y() as i32 + SHADOW);
            }
            widget.add_css_class("st-drag-source");
        }
    ));
    source.connect_drag_end(glib::clone!(
        #[weak]
        widget,
        move |_, _, _| widget.remove_css_class("st-drag-source")
    ));
}

/// The room around what is dragged, as in the stylesheet.
const SHADOW: i32 = 16;

#[cfg(test)]
mod tests {
    use super::place_for;

    #[test]
    fn a_row_changes_places_once_it_covers_half_of_the_next() {
        let highs = [40.0, 40.0, 60.0];
        assert_eq!(place_for(&highs, 0, 0.0), 0);
        assert_eq!(place_for(&highs, 0, 19.0), 0);
        assert_eq!(place_for(&highs, 0, 20.0), 1);
        assert_eq!(place_for(&highs, 0, 100.0), 2);
        assert_eq!(place_for(&highs, 2, 80.0), 2);
        assert_eq!(place_for(&highs, 2, 59.0), 1);
        assert_eq!(place_for(&highs, 2, 0.0), 0);
        assert_eq!(place_for(&[40.0], 0, 0.0), 0);
        assert_eq!(place_for(&[], 0, 0.0), 0);
    }
}
