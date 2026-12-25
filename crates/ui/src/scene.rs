// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! One page after the other in the same place. The old one is gone at once, so two texts are never
//! on top of each other, and the new one fades in while it rises a little.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

mod imp {
    use std::cell::{Cell, RefCell};

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{glib, graphene};

    use crate::motion::{self, Spring, Ticker};

    /// How far a page rises, in pixels.
    const RISE: f64 = 8.0;

    pub struct Scene {
        pub page: RefCell<Option<gtk::Widget>>,
        /// 1 once the page is there.
        way: Cell<Spring>,
        ticker: Ticker,
    }

    impl Default for Scene {
        fn default() -> Self {
            Self {
                page: RefCell::default(),
                way: Cell::new(Spring::new(1.0, motion::LEAD)),
                ticker: Ticker::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Scene {
        const NAME: &'static str = "StScene";
        type Type = super::Scene;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-scene");
            klass.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for Scene {
        fn constructed(&self) {
            self.parent_constructed();
            // A page on its way is a little below its place.
            self.obj().set_overflow(gtk::Overflow::Hidden);
        }

        fn dispose(&self) {
            if let Some(page) = self.page.take() {
                page.unparent();
            }
        }
    }

    impl WidgetImpl for Scene {
        /// The page has its place from the start, so a click or the focus finds it there. Only the
        /// picture of it is on its way.
        #[expect(clippy::cast_possible_truncation, reason = "a few pixels")]
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let way = self.way.get();
            if way.at_rest() {
                self.parent_snapshot(snapshot);
                return;
            }
            let part = way.value().clamp(0.0, 1.0);
            let below = (RISE * (1.0 - part)) as f32;
            snapshot.translate(&graphene::Point::new(0.0, below));
            snapshot.push_opacity(part);
            self.parent_snapshot(snapshot);
            snapshot.pop();
        }

        fn unmap(&self) {
            self.arrive();
            self.parent_unmap();
        }
    }

    impl Scene {
        /// Lets the page that was just put here come in.
        pub fn enter(&self) {
            let scene = self.obj();
            if !scene.is_mapped() || !motion::enabled(&*scene) {
                self.arrive();
                return;
            }
            let mut way = self.way.get();
            way.jump(0.0);
            way.aim(1.0);
            self.way.set(way);
            scene.queue_draw();
            self.ticker.run(&*scene, |scene, passed| {
                let imp = scene.imp();
                let mut way = imp.way.get();
                way.step(passed);
                imp.way.set(way);
                scene.queue_draw();
                if way.at_rest() {
                    glib::ControlFlow::Break
                } else {
                    glib::ControlFlow::Continue
                }
            });
        }

        fn arrive(&self) {
            let mut way = self.way.get();
            way.jump(1.0);
            self.way.set(way);
        }

        pub fn is_moving(&self) -> bool {
            self.ticker.is_running()
        }
    }
}

glib::wrapper! {
    /// The place of the pages. In CSS it is `st-scene`.
    pub struct Scene(ObjectSubclass<imp::Scene>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Scene {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl Scene {
    /// Shows `page` in place of the one before, which is taken out and stays as it was left. It can
    /// come back at any time, also while this one is still on its way.
    pub fn change_to(&self, page: &impl IsA<gtk::Widget>) {
        let page = page.upcast_ref::<gtk::Widget>();
        let before = self.page();
        if before.as_ref() == Some(page) {
            return;
        }
        if let Some(before) = before {
            before.unparent();
        }
        page.set_parent(self);
        self.imp().page.replace(Some(page.clone()));
        self.imp().enter();
    }

    /// The page that is shown.
    pub fn page(&self) -> Option<gtk::Widget> {
        self.imp().page.borrow().clone()
    }

    /// Whether the page is still on its way.
    pub fn is_moving(&self) -> bool {
        self.imp().is_moving()
    }
}
