// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A magnifying glass over pictures of the screens, to pick the color of a single pixel.
//!
//! The caller takes the pictures and makes a window over each screen: this module knows no
//! compositor and starts no program. The pictures stand still, so nothing moves away while the user
//! aims.
//!
//! The glass follows the pointer. Scrolling, the keys 1 and 2, or the bar at the bottom choose
//! between [two levels](LEVELS). A click or Enter picks, the arrow keys go one pixel (ten with
//! Shift), and Escape ends it. The bar goes away while the button is held, so the pixels below it
//! can be picked too.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};
use sway_things_core::command::Color;

use crate::{Segments, appear, style};

/// How many times as large a pixel of the screen gets.
pub const LEVELS: [f64; 2] = [10.0, 20.0];

/// The texts of the bar, translated by the caller.
#[derive(Debug, Clone, Copy)]
pub struct Names<'a> {
    /// Of the choice between the two levels.
    pub zoom: &'a str,
    /// How to change it without the bar.
    pub hint: &'a str,
    /// Of the button that ends it.
    pub cancel: &'a str,
}

/// A picture of a screen in its own pixels, three bytes each.
#[derive(Debug, Clone)]
pub struct Picture {
    width: usize,
    height: usize,
    rgb: glib::Bytes,
}

impl Picture {
    /// Reads a binary PPM with 8 bits a channel, as grim writes it.
    pub fn from_ppm(bytes: &[u8]) -> Option<Self> {
        let mut rest = bytes.strip_prefix(b"P6")?;
        let mut numbers = [0_usize; 3];
        for number in &mut numbers {
            loop {
                match rest.first()? {
                    b'#' => {
                        let end = rest.iter().position(|byte| *byte == b'\n')?;
                        rest = rest.get(end..)?;
                    }
                    byte if byte.is_ascii_whitespace() => rest = rest.get(1..)?,
                    _ => break,
                }
            }
            let end = rest.iter().position(|byte| !byte.is_ascii_digit())?;
            *number = std::str::from_utf8(rest.get(..end)?).ok()?.parse().ok()?;
            rest = rest.get(end..)?;
        }
        let [width, height, most] = numbers;
        let size = width.checked_mul(height)?.checked_mul(3)?;
        if size == 0 || most != 255 {
            return None;
        }
        Some(Self {
            width,
            height,
            // One white space ends the head.
            rgb: glib::Bytes::from(rest.get(1..)?.get(..size)?),
        })
    }

    /// The color of one pixel.
    pub fn color(&self, x: usize, y: usize) -> Option<Color> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let start = (y * self.width + x) * 3;
        match self.rgb.get(start..start + 3)? {
            [red, green, blue] => Some(Color::rgb(*red, *green, *blue)),
            _ => None,
        }
    }

    fn texture(&self) -> Option<gdk::Texture> {
        let size = |size: usize| i32::try_from(size).ok();
        Some(
            gdk::MemoryTexture::new(
                size(self.width)?,
                size(self.height)?,
                gdk::MemoryFormat::R8g8b8,
                &self.rgb,
                self.width * 3,
            )
            .upcast(),
        )
    }
}

/// A screen: its picture, and a window that covers it and isn't shown yet.
#[derive(Debug, Clone)]
pub struct Screen {
    /// The window.
    pub window: gtk::Window,
    /// What the screen shows.
    pub picture: Picture,
}

mod imp {
    use std::cell::{Cell, OnceCell};

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{gdk, glib, graphene, gsk};
    use sway_things_core::command::Color;

    use super::{LEVELS, Picture};
    use crate::Swatch;
    use crate::hsv::rgba;
    use crate::motion::{self, Spring, Ticker};

    /// Half the size of the glass, and the width of its rim.
    const RADIUS: f32 = 92.0;
    const RIM: f32 = 9.0;
    /// How far the code is below the glass.
    const BELOW: f32 = 12.0;

    pub struct Loupe {
        pub picture: OnceCell<Picture>,
        pub texture: OnceCell<gdk::Texture>,
        /// The pixel in the middle of the glass.
        pub pixel: Cell<Option<(usize, usize)>>,
        /// The color and its code.
        pub code: gtk::Box,
        pub text: gtk::Label,
        pub sample: Swatch,
        shown: Cell<Spring>,
        zoom: Cell<Spring>,
        ticker: Ticker,
    }

    impl Default for Loupe {
        fn default() -> Self {
            let (sample, text) = (Swatch::new(Color::rgb(0, 0, 0)), gtk::Label::new(None));
            let code = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            code.append(&sample);
            code.append(&text);
            code.add_css_class("st-loupe-code");
            code.set_can_target(false);
            Self {
                picture: OnceCell::new(),
                texture: OnceCell::new(),
                pixel: Cell::default(),
                code,
                text,
                sample,
                shown: Cell::new(Spring::new(0.0, motion::LEAD)),
                zoom: Cell::new(Spring::new(LEVELS[0], motion::MOVE)),
                ticker: Ticker::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Loupe {
        const NAME: &'static str = "StLoupe";
        type Type = super::Loupe;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-loupe");
        }
    }

    impl ObjectImpl for Loupe {
        fn constructed(&self) {
            self.parent_constructed();
            self.code.set_parent(&*self.obj());
            self.obj().set_cursor_from_name(Some("none"));
            self.obj().set_overflow(gtk::Overflow::Hidden);
        }

        fn dispose(&self) {
            self.code.unparent();
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "pixels of a screen"
    )]
    impl WidgetImpl for Loupe {
        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            let (_, long, _, _) = self.code.measure(gtk::Orientation::Horizontal, -1);
            let (_, high, _, _) = self.code.measure(gtk::Orientation::Vertical, -1);
            let middle = self.middle().unwrap_or(graphene::Point::zero());
            let away = RADIUS + BELOW;
            // Above the glass where there is no room below it.
            let y = if middle.y() + away + high as f32 > height as f32 - BELOW {
                middle.y() - away - high as f32
            } else {
                middle.y() + away
            };
            let most = (width - long).max(0) as f32;
            let x = (middle.x() - long as f32 / 2.0).clamp(0.0, most);
            let place = gsk::Transform::new().translate(&graphene::Point::new(x, y));
            self.code.allocate(long, high, -1, Some(place));
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let loupe = self.obj();
            let (wide, high) = (loupe.width() as f32, loupe.height() as f32);
            let Some(texture) = self.texture.get() else {
                return;
            };
            snapshot.append_texture(texture, &graphene::Rect::new(0.0, 0.0, wide, high));
            let shown = self.shown.get().value().clamp(0.0, 1.0);
            let (Some(middle), Some((x, y))) = (self.middle(), self.pixel.get()) else {
                return;
            };
            if shown <= 0.01 {
                return;
            }
            snapshot.push_opacity(shown);
            snapshot.save();
            snapshot.translate(&middle);
            let grown = 0.7 + 0.3 * shown as f32;
            snapshot.scale(grown, grown);
            // From here on the middle of the glass is the origin.
            let glass = graphene::Rect::new(-RADIUS, -RADIUS, 2.0 * RADIUS, 2.0 * RADIUS);
            let round = gsk::RoundedRect::from_rect(glass, RADIUS);
            let black = |alpha: f32| gdk::RGBA::new(0.0, 0.0, 0.0, alpha);
            snapshot.append_outset_shadow(&round, &black(0.45), 0.0, 6.0, 0.0, 26.0);
            snapshot.push_rounded_clip(&round);
            // What lies beyond the edge of the screen.
            snapshot.append_color(&gdk::RGBA::new(0.09, 0.09, 0.1, 1.0), &glass);
            let cell = self.cell();
            let whole = graphene::Rect::new(
                -(x as f32 + 0.5) * cell,
                -(y as f32 + 0.5) * cell,
                texture.width() as f32 * cell,
                texture.height() as f32 * cell,
            );
            snapshot.append_scaled_texture(texture, gsk::ScalingFilter::Nearest, &whole);
            grid(snapshot, cell);
            for (inset, color) in [(1.5, black(0.75)), (0.0, gdk::RGBA::WHITE)] {
                let half = cell / 2.0 + inset;
                let pixel = graphene::Rect::new(-half, -half, 2.0 * half, 2.0 * half);
                snapshot.append_border(
                    &gsk::RoundedRect::from_rect(pixel, 1.5),
                    &[1.5; 4],
                    &[color; 4],
                );
            }
            snapshot.pop();
            let color = self.color().map_or(gdk::RGBA::BLACK, rgba);
            for (radius, width, color) in [
                (RADIUS - RIM / 2.0, RIM, color),
                (RADIUS, 2.0, gdk::RGBA::WHITE),
                (RADIUS - RIM, 1.0, gdk::RGBA::new(1.0, 1.0, 1.0, 0.7)),
                (RADIUS + 1.5, 1.0, black(0.4)),
            ] {
                let path = gsk::PathBuilder::new();
                path.add_circle(&graphene::Point::zero(), radius);
                snapshot.append_stroke(&path.to_path(), &gsk::Stroke::new(width), &color);
            }
            snapshot.restore();
            loupe.snapshot_child(&self.code, snapshot);
            snapshot.pop();
        }
    }

    /// Fine lines between the pixels, once they are large enough for that.
    fn grid(snapshot: &gtk::Snapshot, cell: f32) {
        let strength = ((cell - 7.0) / 4.0).clamp(0.0, 1.0) * 0.16;
        if strength <= 0.0 {
            return;
        }
        let color = gdk::RGBA::new(0.5, 0.5, 0.5, strength * 2.0);
        let mut place = cell / 2.0;
        while place < RADIUS {
            for at in [place, -place] {
                let long = 2.0 * RADIUS;
                snapshot.append_color(&color, &graphene::Rect::new(at - 0.5, -RADIUS, 1.0, long));
                snapshot.append_color(&color, &graphene::Rect::new(-RADIUS, at - 0.5, long, 1.0));
            }
            place += cell;
        }
    }

    impl Loupe {
        /// How many units of the window a pixel of the picture is long, on a scaled screen less
        /// than one.
        #[expect(clippy::cast_precision_loss, reason = "pixels of a screen")]
        pub fn unit(&self) -> f64 {
            let wide = self.picture.get().map_or(1, |picture| picture.width);
            f64::from(self.obj().width().max(1)) / wide.max(1) as f64
        }

        /// The size of a pixel in the glass.
        #[expect(clippy::cast_possible_truncation, reason = "pixels of a screen")]
        fn cell(&self) -> f32 {
            (self.zoom.get().value().max(1.0) * self.unit()) as f32
        }

        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_precision_loss,
            reason = "pixels of a screen"
        )]
        fn middle(&self) -> Option<graphene::Point> {
            let (x, y) = self.pixel.get()?;
            let place = |pixel: usize| ((pixel as f64 + 0.5) * self.unit()) as f32;
            Some(graphene::Point::new(place(x), place(y)))
        }

        pub fn color(&self) -> Option<Color> {
            let (x, y) = self.pixel.get()?;
            self.picture.get()?.color(x, y)
        }

        /// Goes to a pixel, or to the nearest one on the screen.
        pub fn go(&self, x: usize, y: usize) {
            let Some(picture) = self.picture.get() else {
                return;
            };
            let last = |size: usize| size.saturating_sub(1);
            self.pixel.set(Some((
                x.min(last(picture.width)),
                y.min(last(picture.height)),
            )));
            if let Some(color) = self.color() {
                self.text.set_label(&color.to_string());
                self.sample.set_color(color);
            }
            self.obj().queue_allocate();
            self.obj().queue_draw();
        }

        pub fn show(&self, shown: bool) {
            self.aim(&self.shown, if shown { 1.0 } else { 0.0 });
        }

        pub fn magnify(&self, level: f64) {
            self.aim(&self.zoom, level);
        }

        pub fn is_shown(&self) -> bool {
            self.shown.get().target() >= 1.0
        }

        fn aim(&self, way: &Cell<Spring>, target: f64) {
            let loupe = self.obj();
            let mut spring = way.get();
            if !loupe.is_mapped() || !motion::enabled(&*loupe) {
                spring.jump(target);
                way.set(spring);
                loupe.queue_draw();
                return;
            }
            spring.aim(target);
            way.set(spring);
            self.ticker.run(&*loupe, |loupe, passed| {
                let imp = loupe.imp();
                let mut rests = true;
                for way in [&imp.shown, &imp.zoom] {
                    let mut spring = way.get();
                    spring.step(passed);
                    rests &= spring.at_rest();
                    way.set(spring);
                }
                loupe.queue_draw();
                if rests {
                    glib::ControlFlow::Break
                } else {
                    glib::ControlFlow::Continue
                }
            });
        }
    }
}

glib::wrapper! {
    /// The picture of one screen with the glass over it. In CSS it is `st-loupe`.
    pub struct Loupe(ObjectSubclass<imp::Loupe>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

type Done = Box<dyn FnOnce(Option<Color>)>;

/// What all screens share.
struct Session {
    windows: RefCell<Vec<gtk::Window>>,
    screens: RefCell<Vec<(Loupe, Segments)>>,
    /// The screen the pointer is on.
    active: RefCell<glib::WeakRef<Loupe>>,
    level: Cell<usize>,
    /// Whether Tab moved the focus to a button last, which Enter and Space press then.
    on_button: Cell<bool>,
    done: RefCell<Option<Done>>,
}

impl Session {
    /// Closes the windows and says what was picked, once.
    fn end(&self, color: Option<Color>) {
        let Some(done) = self.done.take() else {
            return;
        };
        self.screens.take();
        for window in self.windows.take() {
            window.destroy();
        }
        done(color);
    }

    fn pick(&self) {
        let active = self.active.borrow().upgrade();
        if let Some(color) = active.and_then(|loupe| loupe.imp().color()) {
            self.end(Some(color));
        }
    }

    /// Changes the level on all screens.
    fn magnify(&self, level: usize) {
        let Some(factor) = LEVELS.get(level) else {
            return;
        };
        if self.level.replace(level) == level {
            return;
        }
        for (loupe, levels) in self.screens.borrow().iter() {
            loupe.imp().magnify(*factor);
            levels.pick(level);
        }
    }

    /// The pointer or a key brought `loupe` to a place: the glass is on that screen alone.
    fn enter(&self, active: &Loupe) {
        self.active.replace(active.downgrade());
        for (loupe, _) in self.screens.borrow().iter() {
            let is_active = loupe == active;
            if loupe.imp().is_shown() != is_active {
                loupe.imp().show(is_active);
            }
        }
    }

    fn step(&self, across: isize, down: isize) {
        let active = self.active.borrow().upgrade();
        // Without a pointer it starts in the middle of the first screen.
        let first = || {
            self.screens
                .borrow()
                .first()
                .map(|(loupe, _)| loupe.clone())
        };
        let Some(loupe) = active.or_else(first) else {
            return;
        };
        let imp = loupe.imp();
        let middle = || {
            let picture = imp.picture.get()?;
            Some((picture.width / 2, picture.height / 2))
        };
        if let Some((x, y)) = imp.pixel.get().or_else(middle) {
            imp.go(
                x.saturating_add_signed(across),
                y.saturating_add_signed(down),
            );
            self.enter(&loupe);
        }
    }

    fn key(&self, key: gdk::Key, state: gdk::ModifierType) -> glib::Propagation {
        let by = if state.contains(gdk::ModifierType::SHIFT_MASK) {
            10
        } else {
            1
        };
        match key {
            gdk::Key::Tab | gdk::Key::ISO_Left_Tab => {
                self.on_button.set(true);
                return glib::Propagation::Proceed;
            }
            gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::space if self.on_button.get() => {
                return glib::Propagation::Proceed;
            }
            _ => self.on_button.set(false),
        }
        match key {
            gdk::Key::Escape => self.end(None),
            gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::space => self.pick(),
            gdk::Key::Left | gdk::Key::KP_Left => self.step(-by, 0),
            gdk::Key::Right | gdk::Key::KP_Right => self.step(by, 0),
            gdk::Key::Up | gdk::Key::KP_Up => self.step(0, -by),
            gdk::Key::Down | gdk::Key::KP_Down => self.step(0, by),
            gdk::Key::_1 | gdk::Key::KP_1 | gdk::Key::minus | gdk::Key::KP_Subtract => {
                self.magnify(0);
            }
            gdk::Key::_2 | gdk::Key::KP_2 | gdk::Key::plus | gdk::Key::KP_Add => self.magnify(1),
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    }
}

/// Shows the glass over `screens` and calls `done` once: with the color that was picked, or with
/// nothing if the user ended it.
pub fn pick(screens: Vec<Screen>, names: Names, done: impl FnOnce(Option<Color>) + 'static) {
    let session = Rc::new(Session {
        windows: RefCell::default(),
        screens: RefCell::default(),
        active: RefCell::default(),
        level: Cell::default(),
        on_button: Cell::default(),
        done: RefCell::new(Some(Box::new(done))),
    });
    for screen in screens {
        cover(&session, screen, names);
    }
    let windows = session.windows.borrow().clone();
    if windows.is_empty() {
        session.end(None);
    }
    for window in windows {
        window.present();
    }
}

/// Fills the window of `screen`.
fn cover(session: &Rc<Session>, screen: Screen, names: Names) {
    let Screen { window, picture } = screen;
    let Some(texture) = picture.texture() else {
        return;
    };
    let loupe: Loupe = glib::Object::new();
    loupe.imp().picture.get_or_init(|| picture);
    loupe.imp().texture.get_or_init(|| texture);
    let (bar, levels) = bar(session, names);
    follow(session, &loupe, &bar);
    let whole = gtk::Overlay::builder().child(&loupe).build();
    whole.add_css_class(style::ROOT);
    whole.add_overlay(&bar);
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let pressed = Rc::downgrade(session);
    keys.connect_key_pressed(move |_, key, _, state| match pressed.upgrade() {
        Some(session) => session.key(key, state),
        None => glib::Propagation::Proceed,
    });
    window.add_controller(keys);
    window.set_child(Some(&whole));
    // Such as when its screen is unplugged.
    let closed = Rc::downgrade(session);
    window.connect_destroy(move |_| {
        if let Some(session) = closed.upgrade() {
            session.end(None);
        }
    });
    session.screens.borrow_mut().push((loupe, levels));
    session.windows.borrow_mut().push(window);
}

/// Has the glass follow the pointer, and pick on a click.
fn follow(session: &Rc<Session>, loupe: &Loupe, bar: &gtk::Box) {
    let to = {
        let session = Rc::clone(session);
        move |loupe: &Loupe, x: f64, y: f64| {
            let unit = loupe.imp().unit();
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a place on the screen, not below 0"
            )]
            let pixel = |place: f64| (place / unit).floor().max(0.0) as usize;
            loupe.imp().go(pixel(x), pixel(y));
            session.enter(loupe);
        }
    };
    let motion = gtk::EventControllerMotion::new();
    for enters in [true, false] {
        let to = to.clone();
        let moved = glib::clone!(
            #[weak]
            loupe,
            move |_: &gtk::EventControllerMotion, x: f64, y: f64| to(&loupe, x, y)
        );
        if enters {
            motion.connect_enter(moved);
        } else {
            motion.connect_motion(moved);
        }
    }
    motion.connect_leave(glib::clone!(
        #[weak]
        loupe,
        move |_| loupe.imp().show(false)
    ));
    loupe.add_controller(motion);
    let drag = gtk::GestureDrag::new();
    drag.connect_drag_begin(glib::clone!(
        #[weak]
        bar,
        move |_, _, _| bar.add_css_class("is-away")
    ));
    drag.connect_drag_update(glib::clone!(
        #[weak]
        loupe,
        move |drag, x, y| {
            if let Some((from_x, from_y)) = drag.start_point() {
                to(&loupe, from_x + x, from_y + y);
            }
        }
    ));
    let released = Rc::downgrade(session);
    drag.connect_drag_end(move |_, _, _| {
        if let Some(session) = released.upgrade() {
            session.pick();
        }
    });
    loupe.add_controller(drag);
    let wheel = gtk::EventControllerScroll::new(
        gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::DISCRETE,
    );
    let scrolled = Rc::downgrade(session);
    wheel.connect_scroll(move |_, _, down| {
        if let Some(session) = scrolled.upgrade() {
            session.magnify(usize::from(down < 0.0));
        }
        glib::Propagation::Stop
    });
    loupe.add_controller(wheel);
}

/// The bar with the two levels and the way out.
fn bar(session: &Rc<Session>, names: Names) -> (gtk::Box, Segments) {
    let levels = LEVELS.map(|level| format!("{level:.0}×"));
    let levels = Segments::new(&levels.each_ref().map(String::as_str));
    levels.update_property(&[gtk::accessible::Property::Label(names.zoom)]);
    let picked = Rc::downgrade(session);
    levels.connect_picked(move |_, level| {
        if let Some(session) = picked.upgrade() {
            session.magnify(usize::try_from(level).unwrap_or_default());
        }
    });
    let hint = gtk::Label::new(Some(names.hint));
    hint.add_css_class("st-dim");
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    content.append(&gtk::Label::new(Some(names.cancel)));
    content.append(&crate::tip::keys(&["Esc"]));
    let cancel = gtk::Button::builder().child(&content).build();
    cancel.add_css_class("flat");
    let ended = Rc::downgrade(session);
    cancel.connect_clicked(move |_| {
        if let Some(session) = ended.upgrade() {
            session.end(None);
        }
    });
    let bar = gtk::Box::builder()
        .halign(gtk::Align::Center)
        .valign(gtk::Align::End)
        .build();
    bar.add_css_class("st-loupe-bar");
    bar.append(&levels);
    bar.append(&hint);
    bar.append(&cancel);
    appear(&bar);
    (bar, levels)
}

#[cfg(test)]
mod tests {
    use super::Picture;
    use sway_things_core::command::Color;

    #[test]
    fn a_picture_of_grim_is_read() {
        let bytes =
            b"P6\n# made by hand\n2 2\n255\n\x01\x02\x03\x0a\x0b\x0c\xff\x00\x00\x00\x00\xff";
        let picture = Picture::from_ppm(bytes);
        let color = |x, y| picture.as_ref().and_then(|picture| picture.color(x, y));
        assert_eq!(color(0, 0), Some(Color::rgb(1, 2, 3)));
        // Its first byte is a line break: only one white space ends the head.
        assert_eq!(color(1, 0), Some(Color::rgb(10, 11, 12)));
        assert_eq!(color(0, 1), Some(Color::rgb(255, 0, 0)));
        assert_eq!(color(1, 1), Some(Color::rgb(0, 0, 255)));
        assert_eq!((color(2, 0), color(0, 2)), (None, None));
    }

    #[test]
    fn what_is_no_such_picture_is_refused() {
        for bytes in [
            &b""[..],
            b"P6",
            b"P5\n1 1\n255\n\x01\x02\x03",
            b"P6\n1 1\n255\n\x01\x02",
            b"P6\n0 5\n255\n",
            b"P6\n1 1\n65535\n\x01\x02\x03\x04\x05\x06",
            b"P6\n99999999999 99999999999\n255\n\x01",
            b"\x89PNG\r\n",
        ] {
            assert!(Picture::from_ppm(bytes).is_none(), "{bytes:?}");
        }
    }
}
