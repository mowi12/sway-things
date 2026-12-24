// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A list whose highlight glides to the row that is picked, such as the pages in the sidebar. Its
//! front edge runs ahead, like that of the [segments](crate::Segments).

use gtk::subclass::prelude::*;
use gtk::{gdk, glib};

mod imp {
    use std::cell::{Cell, OnceCell};
    use std::time::Duration;

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{glib, graphene, gsk};

    use crate::motion::{self, Spring, Ticker};

    pub struct Glide {
        pub list: OnceCell<gtk::ListBox>,
        highlight: gtk::Box,
        /// The upper and the lower edge of the highlight.
        edges: Cell<Option<(Spring, Spring)>>,
        /// Whether another row was picked since the last layout.
        pub picked: Cell<bool>,
        pub ticker: Ticker,
    }

    impl Default for Glide {
        fn default() -> Self {
            let highlight = gtk::Box::new(gtk::Orientation::Vertical, 0);
            highlight.add_css_class("st-highlight");
            highlight.set_can_target(false);
            Self {
                list: OnceCell::new(),
                highlight,
                edges: Cell::default(),
                picked: Cell::default(),
                ticker: Ticker::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Glide {
        const NAME: &'static str = "StGlide";
        type Type = super::Glide;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-glide");
        }
    }

    impl ObjectImpl for Glide {
        fn constructed(&self) {
            self.parent_constructed();
            self.highlight.set_parent(&*self.obj());
        }

        fn dispose(&self) {
            self.highlight.unparent();
            if let Some(list) = self.list.get() {
                list.unparent();
            }
        }
    }

    impl WidgetImpl for Glide {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            self.list
                .get()
                .map_or(gtk::SizeRequestMode::ConstantSize, |list| {
                    list.request_mode()
                })
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let Some(list) = self.list.get() else {
                return (0, 0, -1, -1);
            };
            let (minimum, natural, _, _) = list.measure(orientation, for_size);
            (minimum, natural, -1, -1)
        }

        #[expect(clippy::cast_possible_truncation, reason = "places of rows in pixels")]
        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            let glide = self.obj();
            let Some(list) = self.list.get() else {
                return;
            };
            list.allocate(width, height, -1, None);
            let row = list
                .selected_row()
                .filter(gtk::prelude::WidgetExt::is_visible)
                .and_then(|row| row.compute_bounds(&*glide));
            self.highlight.set_child_visible(row.is_some());
            let Some(row) = row else {
                self.edges.set(None);
                return;
            };
            let (top, bottom) = (f64::from(row.y()), f64::from(row.y() + row.height()));
            let edges = self.edges(top, bottom);
            self.edges.set(Some(edges));
            let (top, bottom) = (edges.0.value().round(), edges.1.value().round());
            let place = graphene::Point::new(row.x(), top as f32);
            let (least, _, _, _) = self.highlight.measure(gtk::Orientation::Vertical, -1);
            self.highlight.allocate(
                row.width() as i32,
                ((bottom - top) as i32).max(least),
                -1,
                Some(gsk::Transform::new().translate(&place)),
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

    impl Glide {
        /// The edges on their way to a row from `top` to `bottom`.
        fn edges(&self, top: f64, bottom: f64) -> (Spring, Spring) {
            let glide = self.obj();
            let picked = self.picked.take();
            let there = || {
                (
                    Spring::new(top, motion::MOVE),
                    Spring::new(bottom, motion::MOVE),
                )
            };
            let Some(mut edges) = self.edges.get() else {
                return there();
            };
            let same =
                (edges.0.target() - top).abs() < 0.5 && (edges.1.target() - bottom).abs() < 0.5;
            if same {
                return edges;
            }
            // The list was laid out anew: the highlight belongs to its row and doesn't travel.
            if !picked || !glide.is_mapped() || !motion::enabled(&*glide) {
                return there();
            }
            let down = top > edges.0.value();
            let (front, back) = (motion::LEAD, motion::MOVE);
            edges.0.set_duration(if down { back } else { front });
            edges.1.set_duration(if down { front } else { back });
            edges.0.aim(top);
            edges.1.aim(bottom);
            self.ticker
                .run(&*glide, |glide, passed| glide.imp().frame(passed));
            edges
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
    /// The list with its highlight. In CSS it is `st-glide`, and `.st-highlight` is what glides.
    pub struct Glide(ObjectSubclass<imp::Glide>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Glide {
    /// `list` with a highlight behind its rows.
    pub fn new(list: &gtk::ListBox) -> Self {
        use gtk::prelude::*;
        let glide: Self = glib::Object::new();
        list.set_parent(&glide);
        glide.imp().list.get_or_init(|| list.clone());
        list.connect_row_selected(glib::clone!(
            #[weak]
            glide,
            move |_, _| {
                glide.imp().picked.set(true);
                glide.queue_allocate();
            }
        ));
        go_through(list);
        glide
    }

    /// Whether the highlight is on its way.
    pub fn is_moving(&self) -> bool {
        self.imp().ticker.is_running()
    }
}

/// Has the arrow keys go through the rows of `list` without picking them, which GTK would do. Enter
/// or a click picks one.
fn go_through(list: &gtk::ListBox) {
    use gtk::prelude::*;
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(glib::clone!(
        #[weak]
        list,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, _| {
            let rows: Vec<gtk::ListBoxRow> = (0..)
                .map_while(|index| list.row_at_index(index))
                .filter(|row| row.is_visible() && row.is_sensitive())
                .collect();
            let now = rows.iter().position(WidgetExt::is_focus);
            let next = match key {
                gdk::Key::Down | gdk::Key::KP_Down => now.map_or(0, |now| now + 1),
                gdk::Key::Up | gdk::Key::KP_Up => match now {
                    Some(now) if now > 0 => now - 1,
                    // Above the first one there may be something else.
                    _ => return glib::Propagation::Proceed,
                },
                gdk::Key::Home | gdk::Key::KP_Home => 0,
                gdk::Key::End | gdk::Key::KP_End => rows.len().saturating_sub(1),
                _ => return glib::Propagation::Proceed,
            };
            if let Some(row) = rows.get(next) {
                row.grab_focus();
            }
            glib::Propagation::Stop
        }
    ));
    list.add_controller(keys);
}
