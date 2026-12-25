// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A search field whose glass turns into the cross that clears it, and whose outline closes around
//! it from there. GTK's own search entry does the work.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use crate::taken;

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};
    use std::time::Duration;

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{glib, graphene, gsk};

    use crate::Glyph;
    use crate::glyph::Shape;
    use crate::motion::{self, Spring, Ticker};
    use crate::outline::{Line, close_around};
    use crate::taken;

    /// How long what the field is for shows before the first example, and how long each of them.
    const FIRST: Duration = Duration::from_millis(1200);
    const READ: Duration = Duration::from_millis(2200);

    pub struct Search {
        pub entry: gtk::SearchEntry,
        pub glyph: Glyph,
        pub glass: gtk::Button,
        /// Whether it is as wide as what is around it lets it be, and only its glass while that is no
        /// more than its height.
        pub given: Cell<bool>,
        /// Whether only the glass shows because it was told so.
        pub closed: Cell<bool>,
        /// Whether Enter took what was typed.
        pub taken: Cell<bool>,
        pub examples: OnceCell<Vec<String>>,
        /// The example that is shown, and the one that takes its place.
        old: gtk::Label,
        new: gtk::Label,
        at: Cell<usize>,
        line: Line,
        /// 1 while it has the focus, and once the new example is there.
        focus: Cell<Spring>,
        rolls: Cell<Spring>,
        ticker: Ticker,
        timer: RefCell<Option<glib::SourceId>>,
    }

    impl Default for Search {
        fn default() -> Self {
            let glyph = Glyph::new(Shape::Search, 0.0);
            let glass = gtk::Button::builder().child(&glyph).build();
            glass.add_css_class("flat");
            glass.add_css_class("image-button");
            glass.add_css_class("st-glass");
            // The field itself can be reached with Tab, and Escape clears it.
            glass.set_focusable(false);
            let example = || {
                let label = gtk::Label::builder()
                    .xalign(0.0)
                    .ellipsize(gtk::pango::EllipsizeMode::End)
                    .can_target(false)
                    .accessible_role(gtk::AccessibleRole::Presentation)
                    .build();
                label.add_css_class("st-dim");
                label
            };
            Self {
                entry: gtk::SearchEntry::new(),
                glyph,
                glass,
                given: Cell::default(),
                closed: Cell::default(),
                taken: Cell::default(),
                examples: OnceCell::new(),
                old: example(),
                new: example(),
                at: Cell::default(),
                line: Line::default(),
                focus: Cell::new(Spring::new(0.0, motion::MOVE)),
                rolls: Cell::new(Spring::new(1.0, motion::MOVE)),
                ticker: Ticker::default(),
                timer: RefCell::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Search {
        const NAME: &'static str = "StSearch";
        type Type = super::Search;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-search");
        }
    }

    impl ObjectImpl for Search {
        fn constructed(&self) {
            self.parent_constructed();
            let search = self.obj();
            search.set_overflow(gtk::Overflow::Hidden);
            for part in self.parts() {
                part.set_parent(&*search);
            }
            self.line.set_parent(&*search);
            // The glass does what the icons of GTK's own do.
            let mut part = self.entry.first_child();
            while let Some(child) = part {
                if child.is::<gtk::Image>() {
                    child.set_visible(false);
                }
                part = child.next_sibling();
            }
        }

        fn dispose(&self) {
            for part in self.parts() {
                part.unparent();
            }
            self.line.unparent();
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "pixels of a field"
    )]
    impl WidgetImpl for Search {
        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let (minimum, natural, _, _) = self.entry.measure(orientation, for_size);
            if orientation == gtk::Orientation::Vertical || !self.given.get() {
                return (minimum, natural, -1, -1);
            }
            let (_, high, _, _) = self.entry.measure(gtk::Orientation::Vertical, -1);
            (high, natural.max(high), -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            let mirrored = self.obj().direction() == gtk::TextDirection::Rtl;
            let (least, _, _, _) = self.entry.measure(gtk::Orientation::Horizontal, -1);
            // While it is closed, the field keeps its size and is cut off.
            let wide = width.max(least);
            let shift = |x: i32| {
                let place = graphene::Point::new(x as f32, 0.0);
                Some(gsk::Transform::new().translate(&place))
            };
            let from = |x: i32, wide: i32| if mirrored { width - x - wide } else { x };
            self.entry.allocate(wide, height, -1, shift(from(0, wide)));
            self.glass
                .allocate(height, height, -1, shift(from(0, height)));
            self.line.allocate();
            let room = (width - height - 12).max(0);
            for label in [&self.old, &self.new] {
                // Its least size may be more than there is while the field opens.
                let (least, _, _, _) = label.measure(gtk::Orientation::Horizontal, -1);
                let room = room.max(least);
                label.allocate(room, height, -1, shift(from(height, room)));
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let search = self.obj();
            let (wide, high) = (search.width() as f32, search.height() as f32);
            // The surface and the text come as it gets wider than its glass.
            let given = self.given.get();
            if given {
                let seen = (wide / high.max(1.0) - 1.0) / 2.0;
                snapshot.push_opacity(f64::from(seen.clamp(0.0, 1.0)));
            }
            search.snapshot_child(&self.entry, snapshot);
            if self.examples.get().is_some() && self.entry.text().is_empty() {
                let way = self.rolls.get().value().clamp(0.0, 1.0) as f32;
                for (label, from, seen) in
                    [(&self.old, -way, 1.0 - way), (&self.new, 1.0 - way, way)]
                {
                    if seen > 0.01 {
                        snapshot.save();
                        snapshot.translate(&graphene::Point::new(0.0, from * high * 0.55));
                        snapshot.push_opacity(f64::from(seen));
                        search.snapshot_child(label, snapshot);
                        snapshot.pop();
                        snapshot.restore();
                    }
                }
            }
            if given {
                snapshot.pop();
            }
            search.snapshot_child(&self.glass, snapshot);
            let part = self.focus.get().value().clamp(0.0, 1.0) as f32;
            let area = graphene::Rect::new(0.0, 0.0, wide, high);
            let radii = [self.line.radii().0; 4];
            close_around(snapshot, &area, radii, part, &self.line.color());
        }

        fn map(&self) {
            self.parent_map();
            self.start();
        }

        fn unmap(&self) {
            if let Some(timer) = self.timer.take() {
                timer.remove();
            }
            for way in [&self.focus, &self.rolls] {
                let mut spring = way.get();
                spring.jump(spring.target());
                way.set(spring);
            }
            self.parent_unmap();
        }

        fn grab_focus(&self) -> bool {
            self.entry.grab_focus()
        }
    }

    impl Search {
        fn parts(&self) -> [&gtk::Widget; 4] {
            [
                self.entry.upcast_ref(),
                self.old.upcast_ref(),
                self.new.upcast_ref(),
                self.glass.upcast_ref(),
            ]
        }

        /// Follows the focus and the text.
        pub fn follow(&self) {
            let has_text = !self.entry.text().is_empty();
            let has_focus = self
                .entry
                .state_flags()
                .contains(gtk::StateFlags::FOCUS_WITHIN);
            self.glyph.set_level(if has_text { 1.0 } else { 0.0 });
            self.entry.set_can_target(!self.closed.get());
            // Without a text there is nothing to take.
            let taken = self.taken.get() && has_text;
            taken::mark(&*self.obj(), taken);
            self.aim(&self.focus, has_focus && !taken);
            // Who searches doesn't need examples.
            if has_focus {
                self.stop();
            }
        }

        /// Ends a round through the examples.
        pub fn stop(&self) {
            if let Some(timer) = self.timer.take() {
                timer.remove();
                self.show_example(0);
            }
        }

        fn aim(&self, way: &Cell<Spring>, on: bool) {
            let search = self.obj();
            let target = if on { 1.0 } else { 0.0 };
            let mut spring = way.get();
            if !search.is_mapped() || !motion::enabled(&*search) {
                spring.jump(target);
                way.set(spring);
                search.queue_draw();
                return;
            }
            spring.aim(target);
            way.set(spring);
            search.queue_draw();
            self.ticker.run(&*search, |search, passed| {
                let imp = search.imp();
                let mut rests = true;
                for way in [&imp.focus, &imp.rolls] {
                    let mut spring = way.get();
                    spring.step(passed);
                    rests &= spring.at_rest();
                    way.set(spring);
                }
                search.queue_draw();
                if rests {
                    glib::ControlFlow::Break
                } else {
                    glib::ControlFlow::Continue
                }
            });
        }

        /// Begins a round through the examples, unless one is on its way.
        pub fn start(&self) {
            let search = self.obj();
            if self
                .examples
                .get()
                .is_none_or(|examples| examples.len() < 2)
                || self.timer.borrow().is_some()
                || self.focus.get().target() > 0.5
                || self.closed.get()
                || !motion::enabled(&*search)
            {
                return;
            }
            self.wait(FIRST);
        }

        fn wait(&self, time: Duration) {
            let timer = glib::timeout_add_local_once(
                time.mul_f64(motion::slowdown()),
                glib::clone!(
                    #[weak(rename_to = search)]
                    self.obj(),
                    move || {
                        let imp = search.imp();
                        imp.timer.take();
                        let next = imp.at.get() + 1;
                        // After the last one it rests at the first one.
                        if imp.examples.get().is_some_and(|all| next < all.len()) {
                            imp.show_example(next);
                            imp.wait(READ);
                        } else {
                            imp.show_example(0);
                        }
                    }
                ),
            );
            self.timer.replace(Some(timer));
        }

        /// Lets the example at `index` take the place of the one that shows.
        pub fn show_example(&self, index: usize) {
            let text = self.examples.get().and_then(|examples| examples.get(index));
            let Some(text) = text.filter(|text| **text != self.new.label()) else {
                return;
            };
            self.at.set(index);
            self.old.set_label(&self.new.label());
            self.new.set_label(text);
            let mut rolls = self.rolls.get();
            rolls.jump(0.0);
            self.rolls.set(rolls);
            self.aim(&self.rolls, true);
        }
    }
}

glib::wrapper! {
    /// The field. In CSS it is `st-search`.
    pub struct Search(ObjectSubclass<imp::Search>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Search {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl Search {
    /// A field that says the first of `texts`, which is what it is for. The others are examples of
    /// what can be found: it goes through them once when it comes into view, and again when the
    /// pointer comes to it. `clear` names the glass once it is a cross.
    pub fn new(texts: &[&str], clear: &str) -> Self {
        let search: Self = glib::Object::new();
        let imp = search.imp();
        let first = texts.first().copied().unwrap_or_default();
        if texts.len() > 1 {
            let texts = texts.iter().map(|text| (*text).to_owned()).collect();
            imp.examples.get_or_init(|| texts);
            imp.show_example(0);
            let pointer = gtk::EventControllerMotion::new();
            pointer.connect_enter(glib::clone!(
                #[weak]
                search,
                move |_, _, _| search.imp().start()
            ));
            search.add_controller(pointer);
        } else {
            imp.entry.set_placeholder_text(Some(first));
        }
        imp.entry
            .update_property(&[gtk::accessible::Property::Label(first)]);
        let names = [first.to_owned(), clear.to_owned()];
        imp.entry.connect_changed(glib::clone!(
            #[weak]
            search,
            move |entry| {
                let imp = search.imp();
                imp.follow();
                let name = &names[usize::from(!entry.text().is_empty())];
                imp.glass.set_tooltip_text(Some(name));
                imp.glass
                    .update_property(&[gtk::accessible::Property::Label(name)]);
            }
        ));
        imp.entry.connect_state_flags_changed(glib::clone!(
            #[weak]
            search,
            move |entry, before| {
                let changed = entry.state_flags() ^ before;
                if changed.contains(gtk::StateFlags::FOCUS_WITHIN) {
                    search.imp().taken.set(false);
                    search.imp().follow();
                }
            }
        ));
        taken::follow(
            &search,
            glib::clone!(
                #[weak]
                search,
                move |taken| {
                    if search.imp().taken.replace(taken) != taken {
                        search.imp().follow();
                    }
                }
            ),
        );
        // Escape clears it, as everywhere.
        imp.entry.connect_stop_search(|entry| entry.set_text(""));
        imp.glass.connect_clicked(glib::clone!(
            #[weak]
            search,
            move |_| {
                let imp = search.imp();
                imp.entry.set_text("");
                if imp.closed.get() {
                    // Who closed it opens it.
                    return;
                }
                imp.entry.set_can_target(true);
                imp.entry.grab_focus();
            }
        ));
        imp.follow();
        search
    }

    /// Makes it as wide as what is around it lets it be, and only its glass while that is no more
    /// than its height. What is around it says when it is [closed](Search::set_closed).
    pub(crate) fn set_given(&self) {
        self.imp().given.set(true);
        self.queue_resize();
    }

    /// Leaves only the glass, which can be reached with Tab then, or the whole field.
    pub(crate) fn set_closed(&self, closed: bool) {
        let imp = self.imp();
        imp.closed.set(closed);
        imp.entry.set_can_focus(!closed);
        imp.glass.set_focusable(closed);
        if closed {
            imp.stop();
        }
        if closed && imp.glass.tooltip_text().is_none() {
            let texts = imp.examples.get();
            let first = texts.and_then(|texts| texts.first()).cloned();
            let first = first.or_else(|| imp.entry.placeholder_text().map(Into::into));
            imp.glass.set_tooltip_text(first.as_deref());
        }
        imp.follow();
    }

    /// The glass, which is a button.
    pub(crate) fn glass(&self) -> &gtk::Button {
        &self.imp().glass
    }

    /// GTK's entry in it, with the text and its signals.
    pub fn entry(&self) -> &gtk::SearchEntry {
        &self.imp().entry
    }
}
