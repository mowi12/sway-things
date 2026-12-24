// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What stays in view while the rest of a page scrolls below it, such as a preview of what the
//! page changes.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{glib, graphene};

    /// The room above the head at the edge of the page, and below it, in pixels.
    const ROOM: i32 = 12;
    /// What the rest may draw beside its place, such as the outline of what has the focus.
    const BESIDE: i32 = 8;
    /// The head may take this part of the page. A higher one scrolls away with the rest.
    const MOST: f64 = 0.25;

    /// The rest, of which only the part below the head is there, to see and to click.
    #[derive(Default)]
    pub struct Below {
        pub rest: OnceCell<gtk::Widget>,
        /// How much of the rest is gone behind the head.
        gone: Cell<i32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Below {
        const NAME: &'static str = "StBelow";
        type Type = super::Below;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-below");
        }
    }

    impl ObjectImpl for Below {
        fn dispose(&self) {
            if let Some(rest) = self.rest.get() {
                rest.unparent();
            }
        }
    }

    impl WidgetImpl for Below {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            self.rest.get().map_or((0, 0, -1, -1), |rest| {
                let (minimum, natural, _, _) = rest.measure(orientation, for_size);
                (minimum, natural, -1, -1)
            })
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            if let Some(rest) = self.rest.get() {
                let gone = self.gone.get();
                rest.size_allocate(
                    &gtk::Allocation::new(BESIDE, -gone, width - 2 * BESIDE, height + gone),
                    -1,
                );
            }
        }
    }

    #[derive(Default)]
    pub struct Pinned {
        pub head: OnceCell<gtk::Widget>,
        pub below: super::Below,
        /// The area it scrolls in, and how far that is.
        area: glib::WeakRef<gtk::ScrolledWindow>,
        scrolled: RefCell<Option<(gtk::Adjustment, glib::SignalHandlerId)>>,
        focused: RefCell<Option<(gtk::Window, glib::SignalHandlerId)>>,
        /// The height of the head while it stays in view, with its room.
        pub covered: Cell<i32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Pinned {
        const NAME: &'static str = "StPinned";
        type Type = super::Pinned;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-pinned");
        }
    }

    impl ObjectImpl for Pinned {
        fn dispose(&self) {
            if let Some(head) = self.head.get() {
                head.unparent();
            }
            self.below.unparent();
        }
    }

    impl WidgetImpl for Pinned {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let of = |part: &gtk::Widget| {
                let (minimum, natural, _, _) = part.measure(orientation, for_size);
                (minimum, natural)
            };
            let head = self.head.get().map_or((0, 0), of);
            let rest = of(self.below.upcast_ref());
            if orientation == gtk::Orientation::Horizontal {
                (head.0.max(rest.0), head.1.max(rest.1), -1, -1)
            } else {
                (head.0 + rest.0, head.1 + rest.1, -1, -1)
            }
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            let Some(head) = self.head.get() else {
                return;
            };
            let high = head.measure(gtk::Orientation::Vertical, width).0;
            let top = self.top(high, height);
            head.size_allocate(&gtk::Allocation::new(0, top, width, high), -1);
            // The first pixels only take the room below the head.
            let gone = if top > 0 { top + ROOM } else { 0 };
            self.below.imp().gone.set(gone);
            self.below.size_allocate(
                &gtk::Allocation::new(
                    -BESIDE,
                    high + gone,
                    width + 2 * BESIDE,
                    (height - high - gone).max(0),
                ),
                -1,
            );
            self.covered.set(if top > 0 { high + 2 * ROOM } else { 0 });
            let overflow = if top > 0 {
                gtk::Overflow::Hidden
            } else {
                gtk::Overflow::Visible
            };
            if self.below.overflow() != overflow {
                self.below.set_overflow(overflow);
            }
        }

        fn map(&self) {
            self.parent_map();
            let pinned = self.obj();
            let area = pinned
                .ancestor(gtk::ScrolledWindow::static_type())
                .and_downcast::<gtk::ScrolledWindow>();
            self.area.set(area.as_ref());
            if let Some(area) = area {
                let scrolled = area.vadjustment();
                // The parts keep their sizes, so only their places are worked out again.
                let id = scrolled.connect_value_changed(glib::clone!(
                    #[weak]
                    pinned,
                    move |_| pinned.queue_allocate()
                ));
                self.scrolled.replace(Some((scrolled, id)));
            }
            if let Some(root) = pinned.root().and_downcast::<gtk::Window>() {
                let id = root.connect_focus_widget_notify(glib::clone!(
                    #[weak]
                    pinned,
                    move |_| pinned.imp().bring_out_soon()
                ));
                self.focused.replace(Some((root, id)));
            }
            pinned.queue_allocate();
        }

        fn unmap(&self) {
            if let Some((scrolled, id)) = self.scrolled.take() {
                scrolled.disconnect(id);
            }
            if let Some((root, id)) = self.focused.take() {
                root.disconnect(id);
            }
            self.parent_unmap();
        }
    }

    impl Pinned {
        /// Where the head goes: its own place at the top, or as far down as it takes to stay in
        /// view.
        #[expect(clippy::cast_possible_truncation, reason = "pixels of a page")]
        fn top(&self, high: i32, height: i32) -> i32 {
            let Some(area) = self.area.upgrade() else {
                return 0;
            };
            let scrolled = area.vadjustment();
            if f64::from(high + 2 * ROOM) > scrolled.page_size() * MOST {
                return 0;
            }
            let content = area.child().and_then(|child| child.first_child());
            let place = content.and_then(|content| {
                self.obj()
                    .compute_point(&content, &graphene::Point::new(0.0, 0.0))
            });
            place.map_or(0, |place| {
                let gone = scrolled.value() - f64::from(place.y());
                (gone.round() as i32 + ROOM).min(height - high).max(0)
            })
        }

        /// The page scrolls just as far as it takes to show what got the focus, which can be below
        /// the head. Brings it out from there once the page scrolled.
        fn bring_out_soon(&self) {
            let pinned = self.obj().downgrade();
            glib::idle_add_local_once(move || {
                if let Some(pinned) = pinned.upgrade() {
                    pinned.imp().bring_out();
                }
            });
        }

        fn bring_out(&self) {
            let (Some(area), Some(rest)) = (self.area.upgrade(), self.below.imp().rest.get())
            else {
                return;
            };
            let focus = self.obj().root().and_then(|root| root.focus());
            let Some(focus) = focus.filter(|focus| focus.is_ancestor(rest)) else {
                return;
            };
            let place = focus.compute_bounds(&area);
            let hidden = place.map_or(0.0, |place| {
                f64::from(self.covered.get()) - f64::from(place.y())
            });
            if hidden > 0.0 {
                let scrolled = area.vadjustment();
                scrolled.set_value(scrolled.value() - hidden);
            }
        }
    }
}

glib::wrapper! {
    /// The rest. In CSS it is `st-below`.
    pub struct Below(ObjectSubclass<imp::Below>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Below {
    fn default() -> Self {
        glib::Object::builder()
            .property("accessible-role", gtk::AccessibleRole::Generic)
            .build()
    }
}

glib::wrapper! {
    /// A head and the rest of the page below it. In CSS it is `st-pinned`.
    pub struct Pinned(ObjectSubclass<imp::Pinned>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Pinned {
    /// `head` stays in view while `rest` scrolls, in the next `gtk::ScrolledWindow` around both.
    /// A head that would take too much of the page scrolls along.
    pub fn new(head: &impl IsA<gtk::Widget>, rest: &impl IsA<gtk::Widget>) -> Self {
        let pinned: Self = glib::Object::new();
        let imp = pinned.imp();
        head.as_ref().set_parent(&pinned);
        imp.below.set_parent(&pinned);
        rest.as_ref().set_parent(&imp.below);
        imp.head.get_or_init(|| head.as_ref().clone());
        imp.below.imp().rest.get_or_init(|| rest.as_ref().clone());
        pinned
    }

    /// Whether the head has left its own place to stay in view.
    pub fn is_away(&self) -> bool {
        self.imp().covered.get() > 0
    }
}
