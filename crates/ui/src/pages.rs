// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Pages of which one is shown. The old one fades out, then the new one fades in a small step from
//! the side of its tab. The height goes along from one to the other, so what is below never jumps.
//! If the next page is too high to be seen, the area around it scrolls along. Pages that expand,
//! such as those of a window, keep the height they got.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

mod imp {
    use std::cell::{Cell, RefCell};
    use std::time::Duration;

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{glib, graphene, gsk};

    use crate::follow::Follow;
    use crate::motion::{self, Ticker};

    /// How far a page shifts, in pixels.
    const SHIFT: f64 = 64.0;
    /// How long a change takes in all.
    const WHOLE: Duration = motion::PAGE_OUT.saturating_add(motion::PAGE_IN);

    /// Fast first, then slower. Not too fast: a page is still faint when it starts to move.
    fn eased(part: f64) -> f64 {
        1.0 - (1.0 - part.clamp(0.0, 1.0)).powi(2)
    }

    /// Slow at both ends.
    fn smooth(part: f64) -> f64 {
        let part = part.clamp(0.0, 1.0);
        part * part * (3.0 - 2.0 * part)
    }

    pub struct Pages {
        pub list: RefCell<Vec<gtk::Widget>>,
        pub shown: Cell<usize>,
        /// The page that gives way.
        old: Cell<Option<usize>>,
        /// How long the change has been going on.
        time: Cell<Duration>,
        /// The height and how strong the old page was when it began.
        height: Cell<i32>,
        strength: Cell<f64>,
        /// What stays in view above the pages, such as their tabs.
        pub head: glib::WeakRef<gtk::Widget>,
        follow: RefCell<Option<Follow>>,
        /// Whether the last layout has the final height.
        laid_out: Cell<bool>,
        pub ticker: Ticker,
    }

    impl Default for Pages {
        fn default() -> Self {
            Self {
                list: RefCell::default(),
                shown: Cell::default(),
                old: Cell::default(),
                time: Cell::default(),
                height: Cell::default(),
                strength: Cell::new(1.0),
                head: glib::WeakRef::new(),
                follow: RefCell::default(),
                laid_out: Cell::default(),
                ticker: Ticker::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Pages {
        const NAME: &'static str = "StPages";
        type Type = super::Pages;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-pages");
        }
    }

    impl ObjectImpl for Pages {
        fn dispose(&self) {
            for page in self.list.take() {
                page.unparent();
            }
        }
    }

    impl WidgetImpl for Pages {
        fn unmap(&self) {
            self.arrive();
            self.follow.take();
            self.parent_unmap();
        }

        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        #[expect(clippy::cast_possible_truncation, reason = "a height in pixels")]
        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let pages = self.list.borrow();
            if orientation == gtk::Orientation::Horizontal {
                // The widest counts, so the width stays the same.
                let sizes = pages.iter().map(|page| page.measure(orientation, -1));
                let (minimum, natural) = sizes.fold((0, 0), |most, (minimum, natural, _, _)| {
                    (most.0.max(minimum), most.1.max(natural))
                });
                return (minimum, natural, -1, -1);
            }
            if self.fills() {
                let sizes = pages.iter().map(|page| page.measure(orientation, for_size));
                let (minimum, natural) = sizes.fold((0, 0), |most, (minimum, natural, _, _)| {
                    (most.0.max(minimum), most.1.max(natural))
                });
                return (minimum, natural, -1, -1);
            }
            let Some(page) = pages.get(self.shown.get()) else {
                return (0, 0, -1, -1);
            };
            let (minimum, natural, _, _) = page.measure(orientation, for_size);
            if self.old.get().is_none() {
                return (minimum, natural, -1, -1);
            }
            let start = f64::from(self.height.get());
            let height = start + (f64::from(natural) - start) * smooth(self.part());
            (height.round() as i32, height.round() as i32, -1, -1)
        }

        #[expect(clippy::cast_possible_truncation, reason = "places in pixels")]
        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            let pages = self.list.borrow();
            let old = self.old.get();
            for (index, page) in pages.iter().enumerate() {
                if index != self.shown.get() && old != Some(index) {
                    continue;
                }
                let place = graphene::Point::new(self.place(index) as f32, 0.0);
                // Each has its own height: a page isn't stretched while the height changes.
                let (_, natural, _, _) = page.measure(gtk::Orientation::Vertical, width);
                let high = if old.is_none() || self.fills() {
                    height
                } else {
                    natural
                };
                let place = gsk::Transform::new().translate(&place);
                page.allocate(width, high, -1, Some(place));
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let list = self.list.borrow();
            let draw = |index: usize, strength: f64| {
                if let Some(page) = list.get(index).filter(|_| strength > 0.0) {
                    snapshot.push_opacity(strength.min(1.0));
                    self.obj().snapshot_child(page, snapshot);
                    snapshot.pop();
                }
            };
            let shown = self.shown.get();
            let Some(old) = self.old.get() else {
                draw(shown, 1.0);
                return;
            };
            draw(old, self.strength.get() * (1.0 - self.gone()));
            draw(shown, self.new_strength());
        }
    }

    impl Pages {
        /// Whether the pages take the height they get, whichever is shown.
        fn fills(&self) -> bool {
            self.obj().compute_expand(gtk::Orientation::Vertical)
        }

        /// How much of the change is over.
        fn part(&self) -> f64 {
            (self.time.get().as_secs_f64() / WHOLE.as_secs_f64()).min(1.0)
        }

        /// How much of the old page is gone.
        fn gone(&self) -> f64 {
            (self.time.get().as_secs_f64() / motion::PAGE_OUT.as_secs_f64()).min(1.0)
        }

        /// How far the new page is. It comes only once the old one is gone, so two texts are never
        /// on top of each other.
        fn arrived(&self) -> f64 {
            let time = self.time.get().saturating_sub(motion::PAGE_OUT);
            (time.as_secs_f64() / motion::PAGE_IN.as_secs_f64()).min(1.0)
        }

        /// How strong the new page is: fully there well before it stands still.
        fn new_strength(&self) -> f64 {
            smooth(self.arrived() * 2.2)
        }

        /// Where the page `index` is now.
        fn place(&self, index: usize) -> f64 {
            let Some(old) = self.old.get() else {
                return 0.0;
            };
            let is_new = index == self.shown.get();
            let mirrored = self.obj().direction() == gtk::TextDirection::Rtl;
            let side = if (self.shown.get() > old) == mirrored {
                -1.0
            } else {
                1.0
            };
            if is_new {
                side * SHIFT * (1.0 - eased(self.arrived()))
            } else {
                // The old one starts to leave to the other side.
                -side * SHIFT / 3.0 * self.gone()
            }
        }

        pub fn show(&self, index: usize) {
            let pages = self.obj();
            let old = self.shown.get();
            if index == old || index >= self.list.borrow().len() {
                return;
            }
            // From where it is, also in the middle of another change.
            let height = pages.height();
            let strength = if self.old.get().is_some() {
                self.new_strength()
            } else {
                1.0
            };
            self.arrive();
            self.shown.set(index);
            if let Some(page) = self.list.borrow().get(index) {
                page.set_child_visible(true);
            }
            self.old.set(Some(old));
            self.laid_out.set(false);
            self.follow.replace(self.way_to(index));
            if !pages.is_mapped() || !motion::enabled(&*pages) {
                self.arrive();
                if self.follow.borrow().is_some() {
                    self.run();
                }
                return;
            }
            self.height.set(height);
            self.strength.set(strength);
            self.time.set(Duration::ZERO);
            pages.set_overflow(gtk::Overflow::Hidden);
            pages.queue_resize();
            self.run();
        }

        fn run(&self) {
            self.ticker
                .run(&*self.obj(), |pages, passed| pages.imp().frame(passed));
        }

        /// The way of the area around, for the page `index` in its full height.
        fn way_to(&self, index: usize) -> Option<Follow> {
            let pages = self.obj();
            let list = self.list.borrow();
            let page = list
                .get(index)
                .filter(|_| pages.is_mapped() && !self.fills())?;
            let (_, height, _, _) = page.measure(gtk::Orientation::Vertical, pages.width());
            let head = self.head.upgrade();
            Follow::new(
                head.as_ref().unwrap_or(pages.upcast_ref()),
                pages.upcast_ref(),
                height,
            )
        }

        /// Scrolls as far as the last layout has room for.
        fn scroll(&self, part: f64) {
            let mut follow = self.follow.borrow_mut();
            if follow.as_mut().is_some_and(|follow| !follow.go(part)) {
                *follow = None;
            }
        }

        fn frame(&self, passed: Duration) -> glib::ControlFlow {
            if self.old.get().is_none() {
                // The page is there, but its height counts only from the next layout on.
                if self.laid_out.replace(true) {
                    self.scroll(1.0);
                    self.follow.take();
                    return glib::ControlFlow::Break;
                }
                return glib::ControlFlow::Continue;
            }
            self.scroll(smooth(self.part()));
            self.time.set(self.time.get() + passed);
            if self.time.get() >= WHOLE {
                self.arrive();
                if self.follow.borrow().is_none() {
                    return glib::ControlFlow::Break;
                }
                self.laid_out.set(true);
                return glib::ControlFlow::Continue;
            }
            self.obj().queue_resize();
            self.obj().queue_draw();
            glib::ControlFlow::Continue
        }

        /// Ends the change at once.
        pub fn arrive(&self) {
            if let Some(old) = self.old.take() {
                if let Some(page) = self.list.borrow().get(old) {
                    page.set_child_visible(false);
                }
            }
            self.obj().set_overflow(gtk::Overflow::Visible);
            self.obj().queue_resize();
            self.obj().queue_draw();
        }
    }
}

glib::wrapper! {
    /// The pages. In CSS it is `st-pages`.
    pub struct Pages(ObjectSubclass<imp::Pages>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Pages {
    /// `pages`, the first one shown.
    pub fn new(pages: &[&gtk::Widget]) -> Self {
        let whole: Self = glib::Object::new();
        for (index, page) in pages.iter().enumerate() {
            page.set_parent(&whole);
            page.set_child_visible(index == 0);
        }
        let list = pages.iter().map(|page| (*page).clone()).collect();
        whole.imp().list.replace(list);
        whole
    }

    /// Shows the page `index`.
    pub fn show_page(&self, index: u32) {
        if let Ok(index) = usize::try_from(index) {
            self.imp().show(index);
        }
    }

    /// The index of the page shown.
    pub fn shown(&self) -> usize {
        self.imp().shown.get()
    }

    /// Keeps `head`, such as the tabs, in view when the area around scrolls for a higher page.
    pub fn set_head(&self, head: &impl IsA<gtk::Widget>) {
        self.imp().head.set(Some(head.as_ref()));
    }

    /// Whether a page gives way to another now.
    pub fn is_moving(&self) -> bool {
        self.imp().ticker.is_running()
    }
}
