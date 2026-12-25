// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A picture to pick from several, in a `gtk::FlowBox`.

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};

mod imp {
    use std::cell::{Cell, OnceCell};

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{glib, graphene, gsk};

    use crate::motion::{self, Spring, Ticker};
    use crate::outline::close_around;

    /// The corners of a tile, and the width of its ring.
    const ROUND: f32 = 12.0;
    const RING: f32 = 3.0;

    pub struct Tile {
        pub picture: OnceCell<gtk::Widget>,
        /// The least width and the height that goes with it, which the tile keeps to at any width.
        pub shape: Cell<Option<(i32, i32)>>,
        way: Cell<Spring>,
        ticker: Ticker,
    }

    impl Default for Tile {
        fn default() -> Self {
            Self {
                picture: OnceCell::new(),
                shape: Cell::new(None),
                way: Cell::new(Spring::new(0.0, motion::LEAD)),
                ticker: Ticker::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Tile {
        const NAME: &'static str = "StTile";
        type Type = super::Tile;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-tile");
        }
    }

    impl ObjectImpl for Tile {
        fn dispose(&self) {
            if let Some(picture) = self.picture.get() {
                picture.unparent();
            }
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "pixels of a tile"
    )]
    impl WidgetImpl for Tile {
        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            if let Some((width, height)) = self.shape.get() {
                let size = match orientation {
                    gtk::Orientation::Horizontal => width,
                    _ => for_size.max(width) * height / width.max(1),
                };
                return (size, size, -1, -1);
            }
            self.picture.get().map_or((0, 0, -1, -1), |picture| {
                let (minimum, natural, _, _) = picture.measure(orientation, for_size);
                (minimum, natural, -1, -1)
            })
        }

        fn request_mode(&self) -> gtk::SizeRequestMode {
            if self.shape.get().is_some() {
                return gtk::SizeRequestMode::HeightForWidth;
            }
            self.picture
                .get()
                .map_or(gtk::SizeRequestMode::ConstantSize, |picture| {
                    picture.request_mode()
                })
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            if let Some(picture) = self.picture.get() {
                picture.allocate(width, height, -1, None);
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let tile = self.obj();
            let Some(picture) = self.picture.get() else {
                return;
            };
            let (wide, high) = (tile.width() as f32, tile.height() as f32);
            let way = self.way.get().value() as f32;
            let picked = way.clamp(0.0, 1.0);
            let whole = graphene::Rect::new(0.0, 0.0, wide, high);
            // How far the picture draws in from each side.
            let inset = (RING + 3.0) * way;
            // `color` is that of the ring.
            let ring = tile.color();
            snapshot.save();
            let middle = graphene::Point::new(wide / 2.0, high / 2.0);
            snapshot.translate(&middle);
            snapshot.scale(
                (wide - 2.0 * inset) / wide.max(1.0),
                (high - 2.0 * inset) / high.max(1.0),
            );
            snapshot.translate(&graphene::Point::new(-middle.x(), -middle.y()));
            // The corners stay parallel to those of the ring.
            let round = gsk::RoundedRect::from_rect(whole, (ROUND - inset).max(3.0));
            snapshot.push_rounded_clip(&round);
            tile.snapshot_child(picture, snapshot);
            snapshot.pop();
            snapshot.restore();
            close_around(snapshot, &whole, [ROUND; 4], picked, &ring);
        }

        fn unmap(&self) {
            let mut way = self.way.get();
            way.jump(way.target());
            self.way.set(way);
            self.parent_unmap();
        }
    }

    impl Tile {
        pub fn is_picked(&self) -> bool {
            self.way.get().target() > 0.5
        }

        pub fn pick(&self, picked: bool) {
            let tile = self.obj();
            let target = if picked { 1.0 } else { 0.0 };
            let mut way = self.way.get();
            if (way.target() - target).abs() < 0.5 {
                return;
            }
            if !tile.is_mapped() || !motion::enabled(&*tile) {
                way.jump(target);
                self.way.set(way);
                tile.queue_draw();
                return;
            }
            way.aim(target);
            self.way.set(way);
            self.ticker.run(&*tile, |tile, passed| {
                let way = &tile.imp().way;
                let mut spring = way.get();
                spring.step(passed);
                way.set(spring);
                tile.queue_draw();
                if spring.at_rest() {
                    glib::ControlFlow::Break
                } else {
                    glib::ControlFlow::Continue
                }
            });
        }
    }
}

glib::wrapper! {
    /// The picture with its mark. In CSS it is `st-tile`, and its `color` is that of the ring.
    pub struct Tile(ObjectSubclass<imp::Tile>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

/// `picture` for a flow box that [`picks_one`]. `name` is for screen readers.
pub fn tile(picture: &impl IsA<gtk::Widget>, name: &str) -> gtk::FlowBoxChild {
    child_with(&ringed(picture), name)
}

/// [`tile`] with its `name` below the picture, and `detail` below the name. The ring goes around
/// the picture alone.
pub fn titled(picture: &impl IsA<gtk::Widget>, name: &str, detail: &str) -> gtk::FlowBoxChild {
    let line = |text: &str, class: &str| {
        let line = gtk::Label::new(Some(text));
        line.set_xalign(0.0);
        line.set_ellipsize(gtk::pango::EllipsizeMode::End);
        line.add_css_class(class);
        line
    };
    let texts = gtk::Box::new(gtk::Orientation::Vertical, 0);
    texts.append(&line(name, "heading"));
    texts.append(&line(detail, "st-dim"));
    let whole = gtk::Box::new(gtk::Orientation::Vertical, 8);
    whole.append(&ringed(picture));
    whole.append(&texts);
    child_with(&whole, name)
}

/// Lets the picture of `child` be `width` pixels wide or more, and as high as `height` is to
/// `width`, however wide its place is.
pub fn keep_shape(child: &gtk::FlowBoxChild, (width, height): (i32, i32)) {
    if let Some(tile) = tile_of(child) {
        tile.imp().shape.set(Some((width, height)));
        tile.queue_resize();
    }
}

fn ringed(picture: &impl IsA<gtk::Widget>) -> Tile {
    let tile: Tile = glib::Object::new();
    let picture = picture.as_ref();
    picture.set_parent(&tile);
    tile.imp().picture.get_or_init(|| picture.clone());
    tile
}

fn child_with(content: &impl IsA<gtk::Widget>, name: &str) -> gtk::FlowBoxChild {
    let child = gtk::FlowBoxChild::builder().child(content).build();
    child.update_property(&[gtk::accessible::Property::Label(name)]);
    child.update_state(&[gtk::accessible::State::Selected(Some(false))]);
    child
}

/// The tile in `child`: all of it, or its first part if there is a name below.
fn tile_of(child: &gtk::FlowBoxChild) -> Option<Tile> {
    let content = child.child()?;
    content
        .clone()
        .downcast()
        .ok()
        .or_else(|| content.first_child().and_downcast())
}

/// Lets the user pick one of the tiles in `tiles` with a click, Enter or Space, and calls `picked`
/// with it. Tab and the arrow keys only go from one to the next: GTK's own selection would come
/// along with them.
pub fn picks_one(tiles: &gtk::FlowBox, picked: impl Fn(&gtk::FlowBoxChild) + 'static) {
    tiles.set_selection_mode(gtk::SelectionMode::None);
    tiles.set_activate_on_single_click(true);
    tiles.connect_child_activated(move |tiles, child| {
        pick(tiles, Some(child));
        picked(child);
    });
    // GTK activates with Enter only.
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(glib::clone!(
        #[weak]
        tiles,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, _| {
            let child = tiles
                .focus_child()
                .and_downcast::<gtk::FlowBoxChild>()
                .filter(|_| matches!(key, gdk::Key::space | gdk::Key::KP_Space));
            child.map_or(glib::Propagation::Proceed, |child| {
                child.activate();
                glib::Propagation::Stop
            })
        }
    ));
    tiles.add_controller(keys);
}

/// Shows `child` as the one that is picked, or none, and tells nobody.
pub fn pick(tiles: &gtk::FlowBox, child: Option<&gtk::FlowBoxChild>) {
    for index in 0.. {
        let Some(other) = tiles.child_at_index(index) else {
            return;
        };
        let is_picked = child == Some(&other);
        if let Some(tile) = tile_of(&other) {
            tile.imp().pick(is_picked);
        }
        other.update_state(&[gtk::accessible::State::Selected(Some(is_picked))]);
    }
}

/// Whether `child` is shown as the one that is picked.
pub fn is_picked(child: &gtk::FlowBoxChild) -> bool {
    tile_of(child).is_some_and(|tile| tile.imp().is_picked())
}
