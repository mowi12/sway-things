// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A field for a password whose dots can be counted. Each dot pops in as it is typed, the dots get
//! smaller toward an edge behind which there are more, and they fade into the letters when the
//! password is shown.
//!
//! The text stays in GTK's own password entry with its protected memory. This only reads how long
//! it is.

use gtk::glib;
use gtk::subclass::prelude::*;

/// Over how many dots they get smaller toward an edge.
const TAPER: f32 = 3.0;

/// The size of a dot, from 0 to 1, that is `distance` dots away from an edge behind which there
/// are `hidden` more. Both change by fractions while the dots move, and so does the size: the more
/// are hidden, the smaller the last ones get, and a dot that leaves is gone when it is at the edge.
fn tapered(distance: f32, hidden: f32) -> f32 {
    let near = (distance / TAPER).clamp(0.0, 1.0);
    let depth = (hidden / TAPER).clamp(0.0, 1.0);
    let leaves = (distance * 2.0).clamp(0.0, 1.0);
    (1.0 - depth * (1.0 - near)) * leaves
}

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};
    use std::time::Duration;

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{glib, graphene, gsk, pango};

    use super::tapered;
    use crate::field::Field;
    use crate::glyph::{Glyph, Shape};
    use crate::motion::{self, Spring, Ticker};

    /// The largest radius of a dot in pixels, and how much of its place it fills.
    const RADIUS: f32 = 4.0;
    const FILLS: f32 = 0.36;
    /// The width of the ring of an empty place.
    const EMPTY: f32 = 1.3;
    /// Dots and letters change on one way from 1, all dots, to 0, all letters. The dots fade out in
    /// their places until here, and only then the letters fade in: they aren't as wide as the dots,
    /// so the two never match.
    const MEET: f64 = 0.5;

    /// Slow at both ends.
    fn smooth(part: f64) -> f64 {
        let part = part.clamp(0.0, 1.0);
        part * part * (3.0 - 2.0 * part)
    }

    pub struct Password {
        pub entry: gtk::PasswordEntry,
        /// Around the entry, for its outline.
        field: Field,
        pub text: OnceCell<gtk::Text>,
        pub count: gtk::Label,
        /// Shows and hides the letters. It is open while they show.
        pub eye: gtk::ToggleButton,
        /// How many characters it needs at least; 0 for any number.
        pub needed: Cell<u16>,
        /// Its color is that of the empty places.
        missing: gtk::Box,
        /// Its color is that of what is on the selection.
        marked: gtk::Box,
        /// The size of each dot, from 0 to 1.
        sizes: RefCell<Vec<Spring>>,
        /// How far the dots have moved with the text, in pixels. GTK's text jumps there.
        scrolled: Cell<Spring>,
        /// 1 while the dots are shown, 0 while the letters are.
        hidden: Cell<Spring>,
        /// How much further than the dots the letters reach, in pixels, and whether it is about them.
        /// The empty places come after either.
        reach: Cell<Spring>,
        reached: Cell<bool>,
        /// How strong the letters of GTK's text are, as it is set now.
        styled: Cell<u16>,
        ticker: Ticker,
    }

    impl Default for Password {
        fn default() -> Self {
            let color = |class: &str| {
                let part = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                part.add_css_class(class);
                part
            };
            let entry = gtk::PasswordEntry::new();
            Self {
                field: Field::new(&entry),
                entry,
                text: OnceCell::new(),
                count: gtk::Label::new(None),
                eye: gtk::ToggleButton::new(),
                needed: Cell::default(),
                missing: color("st-missing"),
                marked: color("st-marked"),
                sizes: RefCell::default(),
                scrolled: Cell::new(Spring::new(0.0, motion::LEAD)),
                hidden: Cell::new(Spring::new(1.0, motion::MOVE)),
                reach: Cell::new(Spring::new(0.0, motion::LEAD)),
                reached: Cell::default(),
                styled: Cell::new(u16::MAX),
                ticker: Ticker::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Password {
        const NAME: &'static str = "StPassword";
        type Type = super::Password;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-password");
        }
    }

    impl ObjectImpl for Password {
        fn constructed(&self) {
            self.parent_constructed();
            let password = self.obj();
            let glyph = Glyph::new(Shape::Eye, 0.0);
            self.eye.set_child(Some(&glyph));
            self.eye.add_css_class("flat");
            self.eye.add_css_class("st-eye");
            self.eye.connect_toggled(glib::clone!(
                #[weak]
                password,
                move |eye| {
                    glyph.set_level(if eye.is_active() { 1.0 } else { 0.0 });
                    password.imp().show_letters(eye.is_active());
                }
            ));
            self.count.add_css_class("st-count");
            self.count.set_can_target(false);
            for part in self.parts() {
                part.set_parent(&*password);
            }
            password.add_css_class("hidden");
            let Some(text) = self.entry.first_child().and_downcast::<gtk::Text>() else {
                return;
            };
            // Only its width counts, as the dots are drawn here: the same with every font.
            text.set_invisible_char('●');
            // The buffer says how long it is. Its text is never read here.
            text.buffer().connect_length_notify(glib::clone!(
                #[weak]
                password,
                move |_| password.imp().follow_length()
            ));
            text.connect_scroll_offset_notify(glib::clone!(
                #[weak]
                password,
                move |text| password.imp().follow_scroll(text.scroll_offset())
            ));
            text.connect_visibility_notify(glib::clone!(
                #[weak]
                password,
                move |_| password.imp().follow_visibility()
            ));
            self.text.get_or_init(|| text);
            self.follow_length();
        }

        fn dispose(&self) {
            for part in self.parts() {
                part.unparent();
            }
        }
    }

    impl WidgetImpl for Password {
        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            self.field.measure(orientation, for_size)
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.field.allocate(width, height, baseline, None);
            for color in [&self.missing, &self.marked] {
                color.allocate(0, 0, -1, None);
            }
            let rtl = self.obj().direction() == gtk::TextDirection::Rtl;
            let (_, eye, _, _) = self.eye.measure(gtk::Orientation::Horizontal, -1);
            let (_, high, _, _) = self.eye.measure(gtk::Orientation::Vertical, -1);
            // As far from the end as from the upper and the lower edge.
            let edge = ((height - high) / 2).max(0);
            let start = if rtl { edge } else { width - edge - eye };
            self.eye
                .size_allocate(&gtk::Allocation::new(start, edge, eye, high), -1);
            // Between the text, which leaves the room for it, and the eye.
            let (_, long, _, _) = self.count.measure(gtk::Orientation::Horizontal, -1);
            let start = if rtl {
                edge + eye + 4
            } else {
                start - 4 - long
            };
            self.count
                .size_allocate(&gtk::Allocation::new(start.max(0), 0, long, height), -1);
            self.style_text();
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let password = self.obj();
            password.snapshot_child(&self.field, snapshot);
            password.snapshot_child(&self.eye, snapshot);
            password.snapshot_child(&self.count, snapshot);
            self.draw_dots(snapshot);
            self.draw_places(snapshot);
        }

        fn unmap(&self) {
            self.arrive();
            self.parent_unmap();
        }

        fn grab_focus(&self) -> bool {
            self.entry.grab_focus()
        }
    }

    impl Password {
        fn parts(&self) -> [gtk::Widget; 5] {
            [
                self.field.clone().upcast(),
                self.count.clone().upcast(),
                self.eye.clone().upcast(),
                self.missing.clone().upcast(),
                self.marked.clone().upcast(),
            ]
        }

        fn text_bounds(&self) -> Option<graphene::Rect> {
            self.text.get()?.compute_bounds(&*self.obj())
        }

        pub fn length(&self) -> usize {
            self.text
                .get()
                .map_or(0, |text| usize::from(text.text_length()))
        }

        fn follow_length(&self) {
            let length = self.length();
            let mut sizes = self.sizes.take();
            sizes.resize(length, Spring::new(0.0, motion::LEAD));
            for size in &mut sizes {
                size.aim(1.0);
            }
            self.sizes.replace(sizes);
            self.count.set_text(&length.to_string());
            self.count.set_visible(length > 0);
            self.style_text();
            self.go();
        }

        fn follow_scroll(&self, offset: i32) {
            let mut scrolled = self.scrolled.get();
            let hidden = self.hidden.get();
            scrolled.aim(f64::from(offset));
            // Between dots and letters, which are not as wide, there is no way to go.
            if hidden.target() < 1.0 || !hidden.at_rest() {
                scrolled.jump(f64::from(offset));
            }
            self.scrolled.set(scrolled);
            self.go();
        }

        /// Whether GTK's text has its letters now, not its bullets.
        fn has_letters(&self) -> bool {
            self.text.get().is_some_and(VisibleText::is_visible_text)
        }

        fn show_letters(&self, shown: bool) {
            let mut hidden = self.hidden.get();
            hidden.aim(if shown { 0.0 } else { 1.0 });
            self.hidden.set(hidden);
            self.go();
        }

        /// GTK's text has changed: on the way of the dots, or at once through its own menu.
        fn follow_visibility(&self) {
            let password = self.obj();
            let letters = self.has_letters();
            if self.eye.is_active() != letters {
                let mut hidden = self.hidden.get();
                hidden.jump(if letters { 0.0 } else { 1.0 });
                self.hidden.set(hidden);
                self.eye.set_active(letters);
            }
            // First, so the letters are never seen at full strength for a frame.
            self.style_text();
            if letters {
                password.remove_css_class("hidden");
            } else {
                password.add_css_class("hidden");
            }
            self.go();
        }

        /// Sets how strong the letters of GTK's text are.
        fn style_text(&self) {
            let Some(text) = self.text.get() else {
                return;
            };
            let strength = if self.has_letters() {
                smooth(1.0 - self.hidden.get().value() / MEET)
            } else {
                1.0
            };
            // For Pango, 0 would mean that it isn't set.
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "from 0 to 65535"
            )]
            let strength = ((strength * f64::from(u16::MAX)) as u16).max(1);
            if self.styled.replace(strength) == strength {
                return;
            }
            let list = pango::AttrList::new();
            if strength < u16::MAX {
                list.insert(pango::AttrInt::new_foreground_alpha(strength));
            }
            text.set_attributes(Some(&list));
        }

        /// Where each of `count` bullets starts in GTK's text, and where the last one ends.
        #[expect(clippy::cast_precision_loss, reason = "pixels of a small control")]
        fn places(&self, count: usize) -> Vec<f32> {
            let Some(text) = self.text.get() else {
                return Vec::new();
            };
            let bullet = text.invisible_char();
            let layout = text.create_pango_layout(Some(&bullet.to_string().repeat(count)));
            (0..=count)
                .map(|index| {
                    let index = i32::try_from(index * bullet.len_utf8()).unwrap_or(i32::MAX);
                    layout.cursor_pos(index).0.x() as f32 / pango::SCALE as f32
                })
                // GTK's text has its cursor, and with it each dot, at whole pixels too.
                .map(|x| x.abs().floor())
                .collect()
        }

        /// How much further the letters reach than as many dots, which is less than nothing if they
        /// are narrower. Dots reach as far as they do.
        fn reach_of_letters(&self) -> f64 {
            let Some(text) = self.text.get().filter(|_| self.has_letters()) else {
                return 0.0;
            };
            let length = self.length();
            let end = |position: usize| text.compute_cursor_extents(position).0.x();
            let dots = self.places(length).last().copied().unwrap_or_default();
            f64::from((end(length) - end(0)).abs() - dots)
        }

        /// Lets the empty places go to the end of the letters, as each one has its own width.
        fn follow_reach(&self, passed: Duration) -> bool {
            if self.needed.get() == 0 {
                return true;
            }
            let mut reach = self.reach.get();
            let letters = self.has_letters();
            if self.reached.replace(letters) == letters {
                reach.aim(self.reach_of_letters());
                reach.step(passed);
            } else {
                // Now neither is seen.
                reach.jump(self.reach_of_letters());
            }
            self.reach.set(reach);
            reach.at_rest()
        }

        #[expect(
            clippy::cast_possible_truncation,
            reason = "pixels of a small control, far below where f32 loses a pixel"
        )]
        fn draw_dots(&self, snapshot: &gtk::Snapshot) {
            let strength = smooth((self.hidden.get().value() - MEET) / (1.0 - MEET));
            let (Some(text), Some(bounds)) = (self.text.get(), self.text_bounds()) else {
                return;
            };
            let sizes = self.sizes.borrow();
            if strength <= 0.0 || sizes.is_empty() || self.has_letters() {
                return;
            }
            // Where GTK's text already is, and how far the dots are still behind it.
            let scrolled = self.scrolled.get();
            let behind = (scrolled.target() - scrolled.value()) as f32;
            let at = |position: usize| text.compute_cursor_extents(position).0.x() + behind;
            let ends = (at(0), at(sizes.len()));
            let (first, last) = (ends.0.min(ends.1), ends.0.max(ends.1));
            let right = bounds.width();
            let middle = bounds.y() + bounds.height() / 2.0;
            let (path, marked) = (gsk::PathBuilder::new(), gsk::PathBuilder::new());
            let selection = self.selection();
            for (index, size) in sizes.iter().enumerate() {
                let (from, to) = (at(index), at(index + 1));
                let (center, place) = (f32::midpoint(from, to), (to - from).abs());
                if center < 0.0 || center > right || place <= 0.0 {
                    continue;
                }
                let taper = tapered(center / place, -first / place)
                    .min(tapered((right - center) / place, (last - right) / place));
                let size = size.value().clamp(0.0, 1.0) as f32;
                let radius = (place * FILLS).min(RADIUS) * taper * size;
                if radius > 0.1 {
                    let path = if selection.contains(&index) {
                        &marked
                    } else {
                        &path
                    };
                    path.add_circle(&graphene::Point::new(bounds.x() + center, middle), radius);
                }
            }
            for (path, color) in [(path, self.obj().color()), (marked, self.marked.color())] {
                let color = color.with_alpha(color.alpha() * strength as f32);
                snapshot.append_fill(&path.to_path(), gsk::FillRule::Winding, &color);
            }
        }

        /// The characters that are selected.
        fn selection(&self) -> std::ops::Range<usize> {
            let bounds = self.text.get().and_then(EditableExt::selection_bounds);
            let (start, end) = bounds.unwrap_or_default();
            usize::try_from(start).unwrap_or(0)..usize::try_from(end).unwrap_or(0)
        }

        /// An empty dot for each needed character that is still missing.
        #[expect(clippy::cast_possible_truncation, reason = "pixels of a small control")]
        fn draw_places(&self, snapshot: &gtk::Snapshot) {
            let (Some(text), Some(bounds)) = (self.text.get(), self.text_bounds()) else {
                return;
            };
            if self.needed.get() == 0 {
                return;
            }
            // Dots and letters aren't as wide: the places change while neither is seen.
            let seen = smooth((self.hidden.get().value() - MEET).abs() / MEET);
            let sizes = self.sizes.borrow();
            let middle = bounds.y() + bounds.height() / 2.0;
            let mirrored = self.obj().direction() == gtk::TextDirection::Rtl;
            let given = |position: usize| text.compute_cursor_extents(position).0.x();
            // The empty places stand where the dots will be, exactly: measured in the same text,
            // not from the width of one dot, whose fraction would move the rest with each new one.
            let places = self.places(usize::from(self.needed.get()));
            let place = |position: usize| places.get(position).copied().unwrap_or_default();
            // At rest it is exact, also with another font.
            let reach = if self.ticker.is_running() {
                self.reach.get().value()
            } else {
                self.reach_of_letters()
            } as f32;
            let at = |position: usize| {
                if position < sizes.len() {
                    return given(position);
                }
                let x = place(position) + reach;
                given(0) + if mirrored { -x } else { x }
            };
            for index in 0..usize::from(self.needed.get()) {
                let (from, to) = if index < sizes.len() {
                    (at(index), given(index + 1))
                } else {
                    (at(index), at(index + 1))
                };
                let center = f32::midpoint(from, to);
                if center < 0.0 || center > bounds.width() {
                    continue;
                }
                let given = sizes
                    .get(index)
                    .map_or(0.0, |size| size.value().clamp(0.0, 1.0));
                let center = bounds.x() + center;
                let path = gsk::PathBuilder::new();
                // As large as the dot that comes there.
                let radius = ((to - from).abs() * FILLS).min(RADIUS) - EMPTY / 2.0;
                path.add_circle(&graphene::Point::new(center, middle), radius.max(1.0));
                let color = self.missing.color();
                let color = color.with_alpha(color.alpha() * ((1.0 - given) * seen) as f32);
                snapshot.append_stroke(&path.to_path(), &gsk::Stroke::new(EMPTY), &color);
            }
        }

        pub fn go(&self) {
            let password = self.obj();
            password.queue_allocate();
            password.queue_draw();
            if !password.is_mapped() || !motion::enabled(&*password) {
                self.arrive();
                return;
            }
            self.ticker
                .run(&*password, |password, passed| password.imp().frame(passed));
        }

        fn arrive(&self) {
            for size in self.sizes.borrow_mut().iter_mut() {
                size.jump(1.0);
            }
            for way in [&self.scrolled, &self.hidden] {
                let mut spring = way.get();
                spring.jump(spring.target());
                way.set(spring);
            }
            self.settle_text();
            self.obj().queue_draw();
        }

        /// Changes GTK's text between bullets and letters while neither is seen, and styles it.
        fn settle_text(&self) {
            let letters = self.hidden.get().value() < MEET;
            if let Some(text) = self.text.get().filter(|_| letters != self.has_letters()) {
                text.set_visibility(letters);
            }
            self.style_text();
        }

        fn frame(&self, passed: Duration) -> glib::ControlFlow {
            let mut rests = true;
            for size in self.sizes.borrow_mut().iter_mut() {
                size.step(passed);
                rests &= size.at_rest();
            }
            for way in [&self.scrolled, &self.hidden] {
                let mut spring = way.get();
                spring.step(passed);
                rests &= spring.at_rest();
                way.set(spring);
            }
            self.settle_text();
            rests &= self.follow_reach(passed);
            self.obj().queue_draw();
            if rests {
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        }
    }

    /// Whether a [`gtk::Text`] shows its letters.
    trait VisibleText {
        fn is_visible_text(&self) -> bool;
    }

    impl VisibleText for gtk::Text {
        fn is_visible_text(&self) -> bool {
            self.property("visibility")
        }
    }
}

glib::wrapper! {
    /// The field. In CSS it is `st-password`, with `hidden` while it shows dots.
    pub struct Password(ObjectSubclass<imp::Password>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Password {
    fn default() -> Self {
        Self::new()
    }
}

impl Password {
    /// An empty field.
    pub fn new() -> Self {
        glib::Object::new()
    }

    /// GTK's field with the password.
    pub fn entry(&self) -> &gtk::PasswordEntry {
        &self.imp().entry
    }

    /// How many characters the password has. This doesn't read them.
    pub fn length(&self) -> usize {
        self.imp().length()
    }

    /// Names the button that shows and hides the letters, for its tooltip and screen readers.
    pub fn set_eye_name(&self, name: &str) {
        use gtk::prelude::*;
        let eye = &self.imp().eye;
        eye.set_tooltip_text(Some(name));
        eye.update_property(&[gtk::accessible::Property::Label(name)]);
    }

    /// Shows an empty place for each of the `needed` characters that is missing. The page says it in
    /// words too: screen readers don't hear this.
    pub fn set_needed(&self, needed: u16) {
        self.imp().needed.set(needed);
        self.imp().go();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dots_never_change_their_size_at_once() {
        // The text moves by six dots, a hundredth of a dot at a time.
        let size = |dot: u8, moved: f32| {
            let distance = f32::from(dot) + 0.5 - moved;
            if distance < 0.0 {
                0.0
            } else {
                tapered(distance, moved)
            }
        };
        for dot in 0..12 {
            assert!((size(dot, 0.0) - 1.0).abs() < 1e-6, "dot {dot} at rest");
            for step in 0..600_u16 {
                let moved = f32::from(step) / 100.0;
                let change = (size(dot, moved) - size(dot, moved + 0.01)).abs();
                assert!(change < 0.03, "dot {dot} changes by {change} at {moved}");
            }
        }
    }

    #[test]
    fn dots_get_smaller_the_more_are_hidden() {
        let first = [0.0, 1.0, 2.0, 3.0].map(|hidden| tapered(0.5, hidden));
        assert!(first.windows(2).all(|pair| pair[1] < pair[0]), "{first:?}");
    }
}
