// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The parts of the [color picker](crate::color_picker) that show colors to pick from: a field with
//! how colorful and how bright, and a slider over a gradient.

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};
use sway_things_core::command::Color;

use crate::hsv::Hsv;

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{gdk, glib, graphene, gsk};

    use crate::hsv::{Hsv, rgba};
    use crate::motion::{self, Spring, Ticker};
    use crate::swatch::checkered;

    pub type Picked = Box<dyn Fn(f64, f64)>;

    pub struct ColorField {
        pub color: Cell<Hsv>,
        pub picked: RefCell<Option<Picked>>,
        /// Where the handle is seen, on its way to the color.
        across: Cell<Spring>,
        up: Cell<Spring>,
        ticker: Ticker,
    }

    impl Default for ColorField {
        fn default() -> Self {
            Self {
                color: Cell::default(),
                picked: RefCell::default(),
                across: Cell::new(Spring::new(0.0, motion::MOVE)),
                up: Cell::new(Spring::new(0.0, motion::MOVE)),
                ticker: Ticker::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ColorField {
        const NAME: &'static str = "StColorField";
        type Type = super::ColorField;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-color-field");
            klass.set_accessible_role(gtk::AccessibleRole::Slider);
        }
    }

    impl ObjectImpl for ColorField {
        fn constructed(&self) {
            self.parent_constructed();
            let field = self.obj();
            field.set_focusable(true);
            let drag = gtk::GestureDrag::new();
            drag.connect_drag_begin(glib::clone!(
                #[weak]
                field,
                move |_, x, y| {
                    field.grab_focus();
                    field.imp().point(x, y);
                }
            ));
            drag.connect_drag_update(glib::clone!(
                #[weak]
                field,
                move |drag, x, y| {
                    if let Some((from_x, from_y)) = drag.start_point() {
                        field.imp().point(from_x + x, from_y + y);
                    }
                }
            ));
            field.add_controller(drag);
            let keys = gtk::EventControllerKey::new();
            keys.connect_key_pressed(glib::clone!(
                #[weak]
                field,
                #[upgrade_or]
                glib::Propagation::Proceed,
                move |_, key, _, state| {
                    let by = if state.contains(gdk::ModifierType::SHIFT_MASK) {
                        0.1
                    } else {
                        0.01
                    };
                    let (across, up) = match key {
                        gdk::Key::Left | gdk::Key::KP_Left => (-by, 0.0),
                        gdk::Key::Right | gdk::Key::KP_Right => (by, 0.0),
                        gdk::Key::Up | gdk::Key::KP_Up => (0.0, by),
                        gdk::Key::Down | gdk::Key::KP_Down => (0.0, -by),
                        _ => return glib::Propagation::Proceed,
                    };
                    let color = field.imp().color.get();
                    field
                        .imp()
                        .pick(color.saturation + across, color.value + up);
                    glib::Propagation::Stop
                }
            ));
            field.add_controller(keys);
        }
    }

    impl WidgetImpl for ColorField {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_precision_loss,
            reason = "pixels of a small control"
        )]
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let field = self.obj();
            let (wide, high) = (field.width() as f32, field.height() as f32);
            let area = graphene::Rect::new(0.0, 0.0, wide, high);
            let color = self.color.get();
            snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(area, 10.0));
            snapshot.append_color(&rgba(color.pure().color()), &area);
            let point = graphene::Point::new;
            for (tone, from, to) in [
                (1.0, point(0.0, 0.0), point(wide, 0.0)),
                (0.0, point(0.0, high), point(0.0, 0.0)),
            ] {
                let stops = [(0.0, 1.0), (1.0, 0.0)].map(|(place, alpha)| {
                    gsk::ColorStop::new(place, gdk::RGBA::new(tone, tone, tone, alpha))
                });
                snapshot.append_linear_gradient(&area, &from, &to, &stops);
            }
            snapshot.pop();
            let seen = Hsv {
                saturation: self.across.get().value().clamp(0.0, 1.0),
                value: self.up.get().value().clamp(0.0, 1.0),
                ..color
            };
            let place = point(
                seen.saturation as f32 * wide,
                (1.0 - seen.value) as f32 * high,
            );
            handle(snapshot, place, &rgba(seen.color()));
        }

        fn unmap(&self) {
            self.arrive();
            self.parent_unmap();
        }
    }

    /// A round handle in `color`, with a white ring that is seen on every color.
    fn handle(snapshot: &gtk::Snapshot, place: graphene::Point, color: &gdk::RGBA) {
        for (radius, color) in [
            (11.0, gdk::RGBA::new(0.0, 0.0, 0.0, 0.28)),
            (10.0, gdk::RGBA::WHITE),
            (7.0, *color),
        ] {
            let path = gsk::PathBuilder::new();
            path.add_circle(&place, radius);
            snapshot.append_fill(&path.to_path(), gsk::FillRule::Winding, &color);
        }
    }

    impl ColorField {
        fn point(&self, x: f64, y: f64) {
            let field = self.obj();
            let (wide, high) = (f64::from(field.width()), f64::from(field.height()));
            if wide > 0.0 && high > 0.0 {
                self.pick(x / wide, 1.0 - y / high);
            }
        }

        fn pick(&self, saturation: f64, value: f64) {
            if let Some(picked) = self.picked.borrow().as_ref() {
                picked(saturation.clamp(0.0, 1.0), value.clamp(0.0, 1.0));
            }
        }

        /// Shows `color`, whose handle glides there if `glides`.
        pub fn show(&self, color: Hsv, glides: bool) {
            let field = self.obj();
            self.color.set(color);
            for (way, target) in [(&self.across, color.saturation), (&self.up, color.value)] {
                let mut spring = way.get();
                spring.aim(target);
                way.set(spring);
            }
            field.queue_draw();
            if !glides || !field.is_mapped() || !motion::enabled(&*field) {
                self.arrive();
                return;
            }
            self.ticker.run(&*field, |field, passed| {
                let imp = field.imp();
                let mut rests = true;
                for way in [&imp.across, &imp.up] {
                    let mut spring = way.get();
                    spring.step(passed);
                    rests &= spring.at_rest();
                    way.set(spring);
                }
                field.queue_draw();
                if rests {
                    glib::ControlFlow::Break
                } else {
                    glib::ControlFlow::Continue
                }
            });
        }

        fn arrive(&self) {
            for way in [&self.across, &self.up] {
                let mut spring = way.get();
                spring.jump(spring.target());
                way.set(spring);
            }
        }
    }

    /// What a gradient goes through.
    #[derive(Clone, Copy)]
    pub enum Through {
        /// All hues.
        Hues,
        /// From nothing to this color.
        Alpha(gdk::RGBA),
    }

    pub struct Shade {
        pub scale: OnceCell<gtk::Scale>,
        pub through: Cell<Through>,
    }

    impl Default for Shade {
        fn default() -> Self {
            Self {
                scale: OnceCell::new(),
                through: Cell::new(Through::Hues),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Shade {
        const NAME: &'static str = "StShade";
        type Type = super::Shade;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-shade");
            klass.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for Shade {
        fn dispose(&self) {
            if let Some(scale) = self.scale.get() {
                scale.unparent();
            }
        }
    }

    impl WidgetImpl for Shade {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_precision_loss,
            reason = "pixels of a small control"
        )]
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let shade = self.obj();
            let Some(scale) = self.scale.get() else {
                return;
            };
            let track = scale.range_rect();
            let start = scale
                .compute_point(&*shade, &graphene::Point::new(track.x() as f32, 0.0))
                .map_or(0.0, |point| point.x());
            let (wide, high) = (track.width() as f32, 14.0);
            let area = graphene::Rect::new(start, (shade.height() as f32 - high) / 2.0, wide, high);
            // The middle of the handle doesn't reach the ends.
            let inset = crate::track::length(scale) as f32 / 2.0;
            let mut ends = [
                graphene::Point::new(start + inset, 0.0),
                graphene::Point::new(start + wide - inset, 0.0),
            ];
            if scale.direction() == gtk::TextDirection::Rtl {
                ends.reverse();
            }
            snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(area, high / 2.0));
            let stops: Vec<gsk::ColorStop> = match self.through.get() {
                Through::Hues => (0_u8..=6)
                    .map(|sixth| {
                        let hue = Hsv {
                            hue: f64::from(sixth) * 60.0,
                            ..Hsv::default()
                        };
                        gsk::ColorStop::new(f32::from(sixth) / 6.0, rgba(hue.pure().color()))
                    })
                    .collect(),
                Through::Alpha(color) => {
                    checkered(snapshot, &area);
                    [0.0, 1.0]
                        .map(|alpha| gsk::ColorStop::new(alpha, color.with_alpha(alpha)))
                        .into()
                }
            };
            snapshot.append_linear_gradient(&area, &ends[0], &ends[1], &stops);
            snapshot.pop();
            shade.snapshot_child(scale, snapshot);
        }
    }
}

glib::wrapper! {
    /// Colors of one hue: more colorful to the end, brighter to the top. In CSS it is
    /// `st-color-field`.
    pub struct ColorField(ObjectSubclass<imp::ColorField>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl ColorField {
    /// A field named `name` that calls `picked` with the saturation and the value picked in it. It
    /// moves its handle only once it is [shown](Self::show) the new color.
    pub fn new(name: &str, picked: impl Fn(f64, f64) + 'static) -> Self {
        let field: Self = glib::Object::new();
        field.update_property(&[gtk::accessible::Property::Label(name)]);
        field.imp().picked.replace(Some(Box::new(picked)));
        field
    }

    /// Shows `color`, whose handle glides there if `glides`.
    pub fn show(&self, color: Hsv, glides: bool) {
        self.imp().show(color, glides);
        self.update_property(&[
            gtk::accessible::Property::ValueMin(0.0),
            gtk::accessible::Property::ValueMax(100.0),
            gtk::accessible::Property::ValueNow((color.saturation * 100.0).round()),
            gtk::accessible::Property::ValueText(&color.color().to_string()),
        ]);
    }
}

glib::wrapper! {
    /// A slider over the colors it goes through. In CSS it is `st-shade` with GTK's `scale` in it.
    pub struct Shade(ObjectSubclass<imp::Shade>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Shade {
    /// A slider named `name` from 0 to `most` over all hues.
    pub fn new(name: &str, most: f64) -> Self {
        let shade: Self = glib::Object::new();
        let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, most, 1.0);
        scale.set_hexpand(true);
        scale.update_property(&[gtk::accessible::Property::Label(name)]);
        crate::track::follow_pointer(&scale, |_, _| None);
        scale.set_parent(&shade);
        shade.imp().scale.get_or_init(|| scale);
        shade
    }

    /// GTK's slider in it.
    pub fn scale(&self) -> Option<&gtk::Scale> {
        self.imp().scale.get()
    }

    /// Goes from nothing to `color` instead.
    pub fn fade_to(&self, color: Color) {
        let color: gdk::RGBA = crate::hsv::rgba(color.opaque());
        self.imp().through.set(imp::Through::Alpha(color));
        self.queue_draw();
    }
}
