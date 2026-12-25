// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A line of text that gives way to another one, while its width goes along.

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{glib, pango};

/// How a new text takes the place of the old one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Way {
    /// One fades into the other, in the same place.
    #[default]
    Fade,
    /// At once, for a text that changes all the time, as while a color is dragged.
    Cut,
}

mod imp {
    use std::cell::Cell;

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{gdk, glib, graphene, gsk, pango};

    use super::Way;
    use crate::motion::{self, Spring, Ticker};

    pub struct Swap {
        old: gtk::Label,
        pub new: gtk::Label,
        /// Whether it takes the width it gets, instead of asking for that of its text.
        pub fills: Cell<bool>,
        /// Whether it only gets wider for now, and how wide it was.
        pub holds: Cell<bool>,
        pub held: Cell<i32>,
        /// What opens from the button around it.
        pub popover: glib::WeakRef<gtk::Popover>,
        /// 1 once the new text is there.
        there: Cell<Spring>,
        /// The width it had when the new text came.
        before: Cell<i32>,
        ticker: Ticker,
    }

    impl Default for Swap {
        fn default() -> Self {
            let text = || {
                gtk::Label::builder()
                    .xalign(0.0)
                    .ellipsize(pango::EllipsizeMode::End)
                    .build()
            };
            let old = text();
            old.set_accessible_role(gtk::AccessibleRole::Presentation);
            Self {
                old,
                new: text(),
                fills: Cell::default(),
                holds: Cell::default(),
                held: Cell::default(),
                popover: glib::WeakRef::new(),
                there: Cell::new(Spring::new(1.0, motion::MOVE)),
                before: Cell::default(),
                ticker: Ticker::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Swap {
        const NAME: &'static str = "StSwap";
        type Type = super::Swap;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-swap");
        }
    }

    impl ObjectImpl for Swap {
        fn constructed(&self) {
            self.parent_constructed();
            let swap = self.obj();
            self.old.set_parent(&*swap);
            self.new.set_parent(&*swap);
            self.old.set_child_visible(false);
        }

        fn dispose(&self) {
            self.old.unparent();
            self.new.unparent();
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "pixels of a line of text"
    )]
    impl WidgetImpl for Swap {
        fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let (minimum, natural, _, _) = self.new.measure(orientation, -1);
            if orientation == gtk::Orientation::Vertical {
                // As high as a line of the control, whatever the font of the text.
                let line = self.obj().create_pango_layout(Some("X"));
                let high = line.pixel_size().1;
                return (high, high, -1, -1);
            }
            if self.fills.get() {
                return (minimum, minimum, -1, -1);
            }
            let natural = if self.holds.get() {
                self.held.set(natural.max(self.held.get()));
                self.held.get()
            } else {
                natural
            };
            let from = f64::from(self.before.get());
            let wide = from + (f64::from(natural) - from) * self.part();
            (minimum, (wide.round() as i32).max(minimum), -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            self.steady();
            let is_there = self.there.get().at_rest();
            let mirrored = self.obj().direction() == gtk::TextDirection::Rtl;
            for text in [&self.old, &self.new] {
                if !text.is_child_visible() {
                    continue;
                }
                let (least, natural, _, _) = text.measure(gtk::Orientation::Horizontal, -1);
                let (_, high, _, _) = text.measure(gtk::Orientation::Vertical, -1);
                let wide = if is_there || self.fills.get() {
                    width.max(least)
                } else {
                    width.max(natural)
                };
                let x = if mirrored { width - wide } else { 0 };
                let y = (height - high) / 2;
                let place = graphene::Point::new(x as f32, y as f32);
                let place = gsk::Transform::new().translate(&place);
                text.allocate(wide, high, -1, Some(place));
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let swap = self.obj();
            // While the width goes along, the text isn't shortened but cut off. Above and below there
            // is room for letters that are higher than the line.
            let (wide, high) = (swap.width() as f32, swap.height() as f32);
            snapshot.push_clip(&graphene::Rect::new(0.0, -high / 2.0, wide, high * 2.0));
            self.draw(snapshot);
            snapshot.pop();
        }

        fn unmap(&self) {
            self.arrive();
            self.parent_unmap();
        }
    }

    impl Swap {
        /// Lets the popover point at the end of its button, which stays in its place while the
        /// width goes along. The button lays it out right after this.
        fn steady(&self) {
            let popover = self.popover.upgrade();
            let Some((popover, button)) = popover.and_then(|popover| {
                let button = popover.parent()?;
                Some((popover, button))
            }) else {
                return;
            };
            let (x, side) = if button.direction() == gtk::TextDirection::Rtl {
                (0, gtk::Align::Start)
            } else {
                (button.width() - 1, gtk::Align::End)
            };
            if popover.halign() != side {
                popover.set_halign(side);
            }
            let end = gdk::Rectangle::new(x.max(0), 0, 1, button.height().max(1));
            if popover.pointing_to() != (true, end) {
                popover.set_pointing_to(Some(&end));
            }
        }

        fn draw(&self, snapshot: &gtk::Snapshot) {
            let swap = self.obj();
            // Only its width changes if it is the same text.
            if self.there.get().at_rest() || self.old.label() == self.new.label() {
                swap.snapshot_child(&self.new, snapshot);
                return;
            }
            let part = self.part();
            for (text, seen) in [(&self.old, 1.0 - part), (&self.new, part)] {
                snapshot.push_opacity(seen);
                swap.snapshot_child(text, snapshot);
                snapshot.pop();
            }
        }

        fn part(&self) -> f64 {
            self.there.get().value().clamp(0.0, 1.0)
        }

        /// Ends the way at once.
        fn arrive(&self) {
            let mut there = self.there.get();
            there.jump(1.0);
            self.there.set(there);
            self.old.set_child_visible(false);
            self.obj().queue_resize();
        }

        /// Lets `text` take the place of what shows.
        pub fn show(&self, text: &str, attributes: Option<&pango::AttrList>, way: Way) {
            if way == Way::Cut {
                self.new.set_label(text);
                self.new.set_attributes(attributes);
                return;
            }
            let swap = self.obj();
            let moves = swap.is_mapped() && motion::enabled(&*swap);
            let (_, wide, _, _) = self.measure(gtk::Orientation::Horizontal, -1);
            self.before.set(wide);
            self.old.set_label(&self.new.label());
            self.old.set_attributes(self.new.attributes().as_ref());
            self.new.set_label(text);
            self.new.set_attributes(attributes);
            if !moves {
                self.arrive();
                return;
            }
            self.old.set_child_visible(true);
            let mut there = self.there.get();
            there.jump(0.0);
            there.aim(1.0);
            self.there.set(there);
            swap.queue_resize();
            self.ticker.run(&*swap, |swap, passed| {
                let imp = swap.imp();
                let mut there = imp.there.get();
                there.step(passed);
                imp.there.set(there);
                if there.at_rest() {
                    imp.arrive();
                    return glib::ControlFlow::Break;
                }
                swap.queue_resize();
                glib::ControlFlow::Continue
            });
        }
    }
}

glib::wrapper! {
    /// The line. In CSS it is `st-swap`.
    pub struct Swap(ObjectSubclass<imp::Swap>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Swap {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl Swap {
    /// Takes the width it gets, whatever the text.
    pub fn set_fills(&self, fills: bool) {
        self.imp().fills.set(fills);
        self.queue_resize();
    }

    /// The most characters it asks room for.
    pub fn set_max_width_chars(&self, chars: i32) {
        self.imp().new.set_max_width_chars(chars);
    }

    /// Keeps `popover`, which opens from the button around the text, in its place while the width
    /// goes along. The end of that button has to stay where it is.
    pub fn keep_still(&self, popover: &gtk::Popover) {
        self.imp().popover.set(Some(popover));
    }

    /// Only gets wider from now on, so that a text that changes all the time doesn't pull at what is
    /// around it. Once that ends, it is as wide as its text again.
    pub fn hold(&self, holds: bool) {
        let imp = self.imp();
        if holds {
            imp.held.set(0);
            imp.holds.set(true);
        } else if imp.holds.get() {
            let attributes = imp.new.attributes();
            imp.show(&self.text(), attributes.as_ref(), Way::Fade);
            imp.holds.set(false);
        }
    }

    /// The text that shows, or is on its way.
    pub fn text(&self) -> glib::GString {
        self.imp().new.label()
    }

    /// Shows another text, drawn with `attributes`. The same one again doesn't move.
    pub fn show_text(&self, text: &str, attributes: Option<&pango::AttrList>, way: Way) {
        if self.text() == text {
            self.imp().new.set_attributes(attributes);
        } else {
            self.imp().show(text, attributes, way);
        }
    }
}
