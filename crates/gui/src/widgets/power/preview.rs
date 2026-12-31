// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The preview of the lock screen, drawn in GTK from the same [`Look`] the idle hook writes for
//! swaylock: the focused display's background (its color, its picture with the fit, blurred with
//! swaylock-effects' blur), or the first picture of the folder, and the indicator as it shows while
//! typing, in its colors and size, with the clock where it has one. Below it, _Lock Now to Try_
//! locks the screen with the look shown.
//!
//! For the blurred screen, the look's own picture stands in for the screen and its windows,
//! blurred with the lock's own blur ([`lock_screen::blurred`]) and darkened as the screen would
//! be.
//!
//! The picture is read off the main loop, scaled down, and kept while the look names it.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use gtk::{cairo, gdk_pixbuf};
use sway_things_core::command::Color;
use sway_things_core::command::output::Fill;
use sway_things_core::power::lock_screen::{self, Background, Look};

use crate::i18n::{msg, tr};
use crate::widgets::message;
use crate::widgets::rows::plain_row;

/// The size of the screen the preview stands for: swaylock's sizes are pixels of it.
const SCREEN_WIDTH: f64 = 1920.0;
/// The size the picture is read at.
const PICTURE: (i32, i32) = (480, 300);

/// A picture read off the main loop: its pixels, which can leave the thread they were read in.
struct Pixels {
    width: i32,
    height: i32,
    stride: i32,
    alpha: bool,
    bytes: glib::Bytes,
}

/// The picture drawn, with the paths it was looked for at.
type Drawn = (Vec<PathBuf>, gdk_pixbuf::Pixbuf);

/// A picture blurred for the screen: the blur's strength, the picture and the blurred one.
type Blurred = (u32, gdk_pixbuf::Pixbuf, gdk_pixbuf::Pixbuf);

/// The preview and the button that tries the look.
pub struct Preview {
    /// The preview.
    pub picture_row: gtk::AspectFrame,
    /// The button that tries the look, with why the last try didn't lock.
    pub action_row: gtk::Box,
    area: gtk::DrawingArea,
    /// The look drawn.
    look: Rc<RefCell<Option<Look>>>,
    /// The picture drawn.
    picture: Rc<RefCell<Option<Drawn>>>,
    /// Where the picture to draw is looked for.
    wanted: Rc<RefCell<Vec<PathBuf>>>,
    /// The picture drawn, blurred for the screen last.
    blurred: Rc<RefCell<Option<Blurred>>>,
    /// Why the last try didn't lock.
    error: gtk::Label,
}

impl Preview {
    /// The preview, empty until [`Preview::show`]; `to_try` gives the look to try.
    pub fn new(to_try: impl Fn() -> Option<Look> + 'static) -> Self {
        let area = gtk::DrawingArea::new();
        area.set_content_width(320);
        area.set_content_height(200);
        area.set_halign(gtk::Align::Center);
        area.add_css_class("st-lock-preview");
        area.set_accessible_role(gtk::AccessibleRole::Img);
        area.update_property(&[gtk::accessible::Property::Label(tr(msg!(
            "Preview of the lock screen"
        )))]);
        let frame = gtk::AspectFrame::new(0.5, 0.5, 16.0 / 10.0, false);
        frame.set_child(Some(&area));
        let action = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let button = gtk::Button::with_label(tr(msg!("Lock Now to Try")));
        button.set_valign(gtk::Align::Center);
        action.append(&plain_row(
            tr(msg!("Try the lock screen")),
            Some(tr(msg!("Unlock it with your password"))),
            &button,
        ));
        let error = gtk::Label::new(None);
        crate::widgets::text::wrap(&error);
        error.set_visible(false);
        action.append(&message::wrap(message::Kind::Error, &error));
        let preview = Self {
            picture_row: frame,
            action_row: action,
            area,
            look: Rc::default(),
            picture: Rc::default(),
            wanted: Rc::default(),
            blurred: Rc::default(),
            error,
        };
        let (look, picture) = (Rc::clone(&preview.look), Rc::clone(&preview.picture));
        let blurred = Rc::clone(&preview.blurred);
        preview.area.set_draw_func(move |_, cairo, width, height| {
            if let Some(look) = look.borrow().as_ref() {
                let picture = picture.borrow().as_ref().map(|(_, pixbuf)| pixbuf.clone());
                let picture = match (&look.background, picture) {
                    (Background::Screen(effect), Some(picture)) => {
                        Some(blurred_for(&blurred, &picture, effect.blur))
                    }
                    (_, picture) => picture,
                };
                draw(cairo, look, picture.as_ref(), width, height);
            }
        });
        let weak = preview.error.downgrade();
        button.connect_clicked(move |button| {
            let Some(look) = to_try() else {
                return;
            };
            button.set_sensitive(false);
            let (button, weak) = (button.downgrade(), weak.clone());
            glib::spawn_future_local(async move {
                let (locked, problem) = lock_screen::lock_with(look).await;
                if let Some(button) = button.upgrade() {
                    button.set_sensitive(true);
                }
                let Some(error) = weak.upgrade() else {
                    return;
                };
                let text = match (locked, problem) {
                    (Err(failed), _) => Some(failed.text().translated()),
                    (Ok(_), Some(problem)) => Some(problem.text().translated()),
                    (Ok(_), None) => None,
                };
                error.set_text(text.as_deref().unwrap_or_default());
                error.set_visible(text.is_some());
            });
        });
        preview
    }

    /// Draws `look`, on the display named `display` (the focused one).
    pub fn show(&self, look: Look, display: Option<&str>) {
        let folder = match &look.background {
            Background::Folder { folder, .. } => Some(folder.clone()),
            Background::Look | Background::Screen(_) => None,
        };
        let wanted: Vec<PathBuf> = folder
            .into_iter()
            .chain(look.image_on(display).map(PathBuf::from))
            .collect();
        let same = self.look.borrow().as_ref() == Some(&look);
        self.look.replace(Some(look));
        let known = self
            .picture
            .borrow()
            .as_ref()
            .is_some_and(|(paths, _)| *paths == wanted);
        self.wanted.replace(wanted.clone());
        if wanted.is_empty() {
            self.picture.replace(None);
        } else if !known {
            self.read(wanted);
        }
        if !same {
            self.area.queue_draw();
        }
    }

    /// Reads the first of `paths` that has a picture off the main loop, then draws it.
    fn read(&self, paths: Vec<PathBuf>) {
        self.picture.replace(None);
        let (picture, area) = (Rc::downgrade(&self.picture), self.area.downgrade());
        let wanted = Rc::clone(&self.wanted);
        glib::spawn_future_local(async move {
            let read = {
                let paths = paths.clone();
                gtk::gio::spawn_blocking(move || paths.iter().find_map(|path| pixels(path))).await
            };
            let (Some(picture), Some(area), Ok(Some(pixels))) =
                (picture.upgrade(), area.upgrade(), read)
            else {
                return;
            };
            // Another one was chosen meanwhile.
            if *wanted.borrow() != paths {
                return;
            }
            let pixbuf = gdk_pixbuf::Pixbuf::from_bytes(
                &pixels.bytes,
                gdk_pixbuf::Colorspace::Rgb,
                pixels.alpha,
                8,
                pixels.width,
                pixels.height,
                pixels.stride,
            );
            picture.replace(Some((paths, pixbuf)));
            area.queue_draw();
        });
    }
}

/// Reads `path`, or the first picture in it if it is a folder, scaled down to [`PICTURE`]; `None`
/// if it can't be read.
fn pixels(path: &std::path::Path) -> Option<Pixels> {
    let first = path
        .is_dir()
        .then(|| sway_things_core::wallpaper::pictures_in(path).ok())
        .flatten()
        .and_then(|pictures| pictures.into_iter().next());
    let path = first.as_deref().unwrap_or(path);
    let pixbuf = gdk_pixbuf::Pixbuf::from_file_at_scale(path, PICTURE.0, PICTURE.1, true).ok()?;
    Some(Pixels {
        width: pixbuf.width(),
        height: pixbuf.height(),
        stride: pixbuf.rowstride(),
        alpha: pixbuf.has_alpha(),
        bytes: pixbuf.read_pixel_bytes(),
    })
}

/// Sets `color` as the source of `cairo`.
fn source(cairo: &cairo::Context, color: Color) {
    let [red, green, blue] = color.channels();
    let alpha = color.alpha().unwrap_or(0xff);
    cairo.set_source_rgba(
        f64::from(red) / 255.0,
        f64::from(green) / 255.0,
        f64::from(blue) / 255.0,
        f64::from(alpha) / 255.0,
    );
}

/// Draws `look` on an area of `width` × `height`, with the picture `picture`.
fn draw(
    cairo: &cairo::Context,
    look: &Look,
    picture: Option<&gdk_pixbuf::Pixbuf>,
    width: i32,
    height: i32,
) {
    let (width, height) = (f64::from(width), f64::from(height));
    source(cairo, look.color);
    crate::draw::done(cairo.paint());
    if let Some(picture) = picture {
        draw_picture(cairo, look, picture, width, height);
    }
    if let Background::Screen(effect) = look.background {
        cairo.set_source_rgba(0.0, 0.0, 0.0, f64::from(effect.darken) / 100.0);
        crate::draw::done(cairo.paint());
    }
    if look.indicator {
        draw_indicator(cairo, look, width, height);
    }
}

/// `picture` blurred by `strength` percent as the screen is, the one kept in `kept` if it is
/// that; `picture` itself if it can't be.
fn blurred_for(
    kept: &RefCell<Option<Blurred>>,
    picture: &gdk_pixbuf::Pixbuf,
    strength: u32,
) -> gdk_pixbuf::Pixbuf {
    if let Some((kept_strength, source, blurred)) = kept.borrow().as_ref()
        && *kept_strength == strength
        && source == picture
    {
        return blurred.clone();
    }
    let Some(blurred) = blur(picture, strength) else {
        return picture.clone();
    };
    kept.replace(Some((strength, picture.clone(), blurred.clone())));
    blurred
}

/// `picture` blurred by `strength` percent ([`lock_screen::blurred`]), without its alpha.
fn blur(picture: &gdk_pixbuf::Pixbuf, strength: u32) -> Option<gdk_pixbuf::Pixbuf> {
    let width = usize::try_from(picture.width()).ok()?;
    let height = usize::try_from(picture.height()).ok()?;
    let stride = usize::try_from(picture.rowstride()).ok()?;
    let channels = usize::try_from(picture.n_channels()).ok()?;
    if picture.bits_per_sample() != 8 || channels < 3 {
        return None;
    }
    let bytes = picture.read_pixel_bytes();
    let mut rgb = Vec::with_capacity(width * height * 3);
    for row in 0..height {
        let start = row * stride;
        let line = bytes.get(start..start + width * channels)?;
        for pixel in line.chunks_exact(channels) {
            rgb.extend_from_slice(pixel.get(..3)?);
        }
    }
    let rgb = lock_screen::blurred(width, height, rgb, strength)?;
    Some(gdk_pixbuf::Pixbuf::from_bytes(
        &glib::Bytes::from_owned(rgb),
        gdk_pixbuf::Colorspace::Rgb,
        false,
        8,
        picture.width(),
        picture.height(),
        picture.width() * 3,
    ))
}

/// Draws `picture` as `look.scaling` says, blurred for swaylock-effects' blur: drawn small and
/// scaled up again, which is close enough at this size.
fn draw_picture(
    cairo: &cairo::Context,
    look: &Look,
    picture: &gdk_pixbuf::Pixbuf,
    width: f64,
    height: f64,
) {
    let (picture_width, picture_height) = (
        f64::from(picture.width().max(1)),
        f64::from(picture.height().max(1)),
    );
    // The picture is read at a third of a screen's width, so its own size is a third here too.
    let own = width / SCREEN_WIDTH * 4.0;
    let (scale_x, scale_y) = match look.scaling {
        Fill::Fill => {
            let scale = (width / picture_width).max(height / picture_height);
            (scale, scale)
        }
        Fill::Fit => {
            let scale = (width / picture_width).min(height / picture_height);
            (scale, scale)
        }
        Fill::Stretch => (width / picture_width, height / picture_height),
        Fill::Center | Fill::Tile => (own, own),
    };
    let save = cairo.save();
    crate::draw::done(save);
    cairo.rectangle(0.0, 0.0, width, height);
    cairo.clip();
    if look.scaling == Fill::Tile {
        cairo.scale(scale_x, scale_y);
    } else {
        cairo.translate(
            (width - picture_width * scale_x) / 2.0,
            (height - picture_height * scale_y) / 2.0,
        );
        cairo.scale(scale_x, scale_y);
    }
    // How much smaller the copy is that is drawn large again.
    let factor = 8.0;
    if look.extras.blur {
        // A small copy, drawn large with smoothing.
        let small = cairo::ImageSurface::create(
            cairo::Format::ARgb32,
            smaller(picture_width, factor),
            smaller(picture_height, factor),
        );
        if let Ok(small) = small {
            if let Ok(context) = cairo::Context::new(&small) {
                context.scale(1.0 / factor, 1.0 / factor);
                context.set_source_pixbuf(picture, 0.0, 0.0);
                crate::draw::done(context.paint());
            }
            cairo.scale(factor, factor);
            crate::draw::done(cairo.set_source_surface(&small, 0.0, 0.0));
            cairo.source().set_filter(cairo::Filter::Good);
        }
    } else {
        cairo.set_source_pixbuf(picture, 0.0, 0.0);
    }
    if look.scaling == Fill::Tile {
        cairo.source().set_extend(cairo::Extend::Repeat);
    }
    crate::draw::done(cairo.paint());
    crate::draw::done(cairo.restore());
}

/// `size` pixels in a copy `factor` times as small.
#[allow(
    clippy::cast_possible_truncation,
    reason = "the size of a preview's picture, which is at most a few hundred pixels"
)]
fn smaller(size: f64, factor: f64) -> i32 {
    (size / factor).ceil() as i32 + 1
}

/// Draws the indicator as it shows while typing: the inside, the ring with a key press on it,
/// the lines around the ring, and the clock where the look has one.
fn draw_indicator(cairo: &cairo::Context, look: &Look, width: f64, height: f64) {
    let scale = width / SCREEN_WIDTH;
    let radius = f64::from(look.radius.unwrap_or(50)) * scale;
    let thickness = f64::from(look.radius.map_or(10, |radius| (radius / 5).max(2))) * scale;
    let (x, y) = (width / 2.0, height / 2.0);
    let full = std::f64::consts::TAU;
    let colors = &look.colors;
    cairo.new_path();
    cairo.arc(x, y, radius - thickness / 2.0, 0.0, full);
    source(cairo, colors.inside);
    crate::draw::done(cairo.fill());
    cairo.set_line_width(thickness);
    cairo.arc(x, y, radius, 0.0, full);
    source(cairo, colors.ring);
    crate::draw::done(cairo.stroke());
    // A key press lights up part of the ring.
    cairo.arc(x, y, radius, full * 0.6, full * 0.75);
    source(cairo, colors.key);
    crate::draw::done(cairo.stroke());
    cairo.set_line_width((scale * 2.0).max(1.0));
    for edge in [radius - thickness / 2.0, radius + thickness / 2.0] {
        cairo.new_path();
        cairo.arc(x, y, edge, 0.0, full);
        source(cairo, colors.line);
        crate::draw::done(cairo.stroke());
    }
    if look.extras.clock {
        let time = glib::DateTime::now_local()
            .and_then(|now| now.format("%H:%M"))
            .map(|time| time.to_string())
            .unwrap_or_default();
        cairo.set_font_size(radius * 0.45);
        if let Ok(extents) = cairo.text_extents(&time) {
            cairo.move_to(
                x - extents.width() / 2.0 - extents.x_bearing(),
                y - extents.height() / 2.0 - extents.y_bearing(),
            );
            source(cairo, colors.text);
            crate::draw::done(cairo.show_text(&time));
        }
    }
}
