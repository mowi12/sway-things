// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The area the display tiles of the preview stand in: each tile at its output's place, fitted
//! into the area as the Displays canvas fits the arrangement ([`View`]), but with little room
//! around the displays, and as tall as they need at the area's width.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use sway_things_core::sway_outputs::Rect;

use crate::widgets::displays::{View, extent};

/// The room around the displays, in pixels: little, so the displays are as big as they can be.
const PADDING: f64 = 12.0;

/// The least and the most height of the preview, in pixels.
const HEIGHTS: (i32, i32) = (120, 220);

mod imp {
    use std::cell::RefCell;

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    #[derive(Debug, Default)]
    pub struct Stage {
        /// The tiles and the places of their outputs.
        pub(super) tiles: RefCell<Vec<super::Tile>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Stage {
        const NAME: &'static str = "StWallpaperStage";
        type Type = super::Stage;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-wallpaper-stage");
            klass.set_accessible_role(gtk::AccessibleRole::Group);
        }
    }

    impl ObjectImpl for Stage {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Stage {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            if orientation == gtk::Orientation::Horizontal {
                return crate::widgets::displays::measure(orientation);
            }
            // As tall as the displays need at this width, the same as minimum and natural: a
            // scrolled page gives its content the minimum height, so a natural height above it
            // would make the preview shrink once the page scrolls.
            let height = self.obj().height_for(for_size);
            (height, height, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _baseline: i32) {
            self.obj().place_tiles(width, height);
        }
    }
}

/// A tile and the place of its output.
type Tile = (gtk::Button, Rect);

glib::wrapper! {
    /// The display tiles of the Wallpaper page, placed like the output layout.
    pub struct Stage(ObjectSubclass<imp::Stage>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Stage {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl Stage {
    /// Shows `tiles` in place of the ones shown: each a button and the place of its output.
    pub fn set_tiles(&self, tiles: Vec<Tile>) {
        for (tile, _) in self.imp().tiles.take() {
            tile.unparent();
        }
        for (tile, _) in &tiles {
            tile.set_parent(self);
        }
        self.imp().tiles.replace(tiles);
        // The height follows the shape of the arrangement.
        self.queue_resize();
    }

    /// The places of the outputs of the tiles.
    fn rects(&self) -> Vec<Rect> {
        self.imp()
            .tiles
            .borrow()
            .iter()
            .map(|(_, rect)| *rect)
            .collect()
    }

    /// The height at `width` (`-1`: the natural width) that fits the displays side to side with
    /// [`PADDING`] around them, between [`HEIGHTS`].
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the height is clamped to a few hundred pixels"
    )]
    fn height_for(&self, width: i32) -> i32 {
        let width = if width < 0 {
            crate::widgets::displays::measure(gtk::Orientation::Horizontal).1
        } else {
            width
        };
        let Some(extent) = extent(&self.rects()) else {
            return HEIGHTS.0;
        };
        let usable = (f64::from(width) - 2.0 * PADDING).max(1.0);
        let height = usable * f64::from(extent.height.max(1)) / f64::from(extent.width.max(1))
            + 2.0 * PADDING;
        (height.round() as i32).clamp(HEIGHTS.0, HEIGHTS.1)
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "positions in the preview are within its few hundred pixels"
    )]
    fn place_tiles(&self, width: i32, height: i32) {
        let rects = self.rects();
        let Some(extent) = extent(&rects) else {
            return;
        };
        let view = View::fit_within(extent, f64::from(width), f64::from(height), PADDING);
        let tiles = self.imp().tiles.borrow();
        for (tile, rect) in tiles.iter() {
            let (x, y, w, h) = view.tile(*rect);
            tile.size_allocate(
                &gtk::Allocation::new(
                    x.round() as i32,
                    y.round() as i32,
                    w.round() as i32,
                    h.round() as i32,
                ),
                -1,
            );
        }
    }
}
