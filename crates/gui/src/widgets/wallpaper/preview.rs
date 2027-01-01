// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The preview of the displays, each a tile with its wallpaper placed like the output layout,
//! and what the edited display shows: its picture, collection or color, the fit and the color.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use sway_things_core::registry::Value;
use sway_things_core::registry::wallpaper::{COLOR, FILL};
use sway_things_core::state::State;
use sway_things_core::sway_outputs::{Output, Rect};
use sway_things_core::wallpaper::{self, Upcoming};

use super::colors::solid;
use super::images::{own_size_into, set_frame_color, thumbnail_into, when_readable};
use super::{FITS, Look, Ui, index_of};
use crate::i18n::{msg, msg_plural, ntrf, tr, trf};
use crate::model::measure::part;
use crate::widgets::dialog::{is_confirmed, window_of};
use crate::widgets::live::on_screen;
use crate::widgets::setting_row::tilde;
use sway_things_ui::Disc;
use sway_things_ui::ask::Weight;
use sway_things_ui::badge;

/// The size of a screen whose size isn't known, in pixels.
const SCREEN: (i32, i32) = (1920, 1080);

/// How often the page looks at when the next picture comes, in seconds.
const LOOK_AGAIN: u32 = 20;

impl Ui {
    /// The card with the preview, what the edited display shows, the fit and the color.
    pub(super) fn current_card(self: &Rc<Self>) -> gtk::Box {
        let card = gtk::Box::new(gtk::Orientation::Vertical, 14);
        card.add_css_class("st-wallpaper-card");
        crate::widgets::list::card(&card, crate::widgets::list::Card::Regular);

        let header = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let heading = crate::widgets::list::heading_label(tr(msg!("Displays")));
        heading.set_hexpand(true);
        let same_label = gtk::Label::new(Some(tr(msg!("Same wallpaper on all displays"))));
        crate::widgets::text::wrap(&same_label);
        same_label.set_xalign(1.0);
        self.same
            .update_property(&[gtk::accessible::Property::Label(tr(msg!(
                "Same wallpaper on all displays"
            )))]);
        header.append(&heading);
        header.append(&same_label);
        header.append(&self.guards.around(&[self.same.upcast_ref()]));
        card.append(&header);

        card.append(&self.preview);

        let info = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        text.set_hexpand(true);
        text.set_valign(gtk::Align::Center);
        text.append(&self.title);
        text.append(&self.detail);
        text.append(&self.until);
        info.append(&text);
        info.append(&self.guards.around(&[
            self.previous.upcast_ref(),
            self.next.upcast_ref(),
            self.use_default.upcast_ref(),
        ]));
        card.append(&info);
        card.append(&crate::widgets::message::wrap(
            crate::widgets::message::Kind::Warning,
            &self.warning,
        ));

        // The fits below the preview, the color at the end.
        let color = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let color_label = gtk::Label::new(Some(tr(msg!("Background color"))));
        color.append(&color_label);
        color.append(&self.color.button);
        self.fits.set_halign(gtk::Align::Start);
        let controls = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let layout = crate::widgets::RowLayout::default();
        layout.set_below_at_start(true);
        controls.set_layout_manager(Some(layout));
        controls.append(&self.fits);
        controls.append(&color);
        self.controls
            .append(&self.guards.around(&[controls.upcast_ref()]));
        card.append(&self.controls);

        let weak = Rc::downgrade(self);
        self.same.connect_active_notify(move |switch| {
            if let Some(ui) = weak.upgrade() {
                ui.switch_same(switch.active());
            }
        });
        let weak = Rc::downgrade(self);
        self.previous.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.trouble.acts_at(&ui.controls);
                ui.model.previous_picture(ui.collection_output().as_deref());
            }
        });
        let weak = Rc::downgrade(self);
        self.next.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.trouble.acts_at(&ui.controls);
                ui.next_picture();
            }
        });
        let weak = Rc::downgrade(self);
        self.use_default.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.trouble.acts_at(&ui.controls);
                ui.use_default();
            }
        });
        let weak = Rc::downgrade(self);
        self.fits.connect_picked(move |_, picked| {
            if let (Some(ui), Some((id, _))) = (weak.upgrade(), FITS.get(index_of(picked))) {
                ui.trouble.acts_at(&ui.controls);
                ui.take_over();
                ui.set(FILL, Value::Choice((*id).to_owned()));
            }
        });
        let weak = Rc::downgrade(self);
        self.color.connect_picked(move |color| {
            if let Some(ui) = weak.upgrade() {
                ui.trouble.acts_at(&ui.controls);
                ui.take_over();
                ui.set(COLOR, Value::Color(color));
            }
        });
        card
    }

    /// The tiles of the displays, placed like the output layout.
    pub(super) fn refresh_preview(self: &Rc<Self>, outputs: &[Output], separate: bool) {
        let selected = self.selected.borrow().clone();
        let tiles = arrange(outputs)
            .into_iter()
            .map(|(output, rect)| {
                let name = output.map(|output| output.identifier().to_owned());
                let shows = if separate { name.as_deref() } else { None };
                let number = name.as_deref().and_then(|name| self.number(name));
                let tile = self.tile(output, shows, number);
                let editing = separate && name.is_some() && name == selected;
                if editing {
                    tile.add_css_class("st-editing");
                }
                if separate {
                    if let Some(name) = name {
                        let weak = Rc::downgrade(self);
                        tile.connect_clicked(move |_| {
                            if let Some(ui) = weak.upgrade() {
                                ui.selected.replace(Some(name.clone()));
                                ui.refresh();
                            }
                        });
                    }
                } else {
                    tile.set_can_target(false);
                }
                (tile, rect)
            })
            .collect();
        self.preview.set_tiles(tiles);
    }

    /// The number of the output `identifier`, as the Displays page shows it.
    fn number(&self, identifier: &str) -> Option<usize> {
        let displays = self.model.displays().numbered();
        let at = displays
            .iter()
            .position(|output| output.identifier() == identifier);
        at.map(|index| index + 1)
    }

    /// The tile of `output` (`None`: every output) with the wallpaper of `shows` and `number`.
    pub(super) fn tile(
        &self,
        output: Option<&Output>,
        shows: Option<&str>,
        number: Option<usize>,
    ) -> gtk::Button {
        let picture = gtk::Picture::new();
        picture.set_can_shrink(true);
        picture.add_css_class("st-wallpaper-screen");
        let color = self.color_value(shows);
        picture.set_paintable(Some(&solid(color)));
        // Stretched, so the one pixel stays inside the tile.
        picture.set_content_fit(gtk::ContentFit::Fill);
        // How swaybg puts the picture on the screen: scaled, or at its own size.
        let fill = match self.value(FILL, shows) {
            Some(Value::Choice(fill)) if fill == "fit" => Ok(gtk::ContentFit::Contain),
            Some(Value::Choice(fill)) if fill == "stretch" => Ok(gtk::ContentFit::Fill),
            Some(Value::Choice(fill)) if fill == "center" => Err(false),
            Some(Value::Choice(fill)) if fill == "tile" => Err(true),
            _ => Ok(gtk::ContentFit::Cover),
        };
        // Without a session, a common screen.
        let pixels = output
            .and_then(Output::pixels)
            .and_then(|(width, height)| {
                Some((i32::try_from(width).ok()?, i32::try_from(height).ok()?))
            })
            .unwrap_or(SCREEN);
        let path = self.picture_of(shows);
        let screen = gtk::Overlay::new();
        screen.set_child(Some(&picture));
        screen.set_overflow(gtk::Overflow::Hidden);
        screen.add_css_class("st-wallpaper-screen");
        match (path, fill) {
            (Some(path), Ok(fit)) => {
                let image = gtk::Picture::new();
                image.set_content_fit(fit);
                image.set_can_shrink(true);
                thumbnail_into(&image, &path);
                screen.add_overlay(&image);
            }
            (Some(path), Err(repeat)) => {
                let area = gtk::DrawingArea::new();
                own_size_into(&area, &path, pixels, repeat);
                screen.add_overlay(&area);
            }
            (None, _) => {}
        }
        if let Look::Collection(name, _) = self.look(shows) {
            let badge = badge::badge(&name, Some("view-grid-symbolic"), badge::Look::Picture);
            badge.set_valign(gtk::Align::Start);
            screen.add_overlay(&badge);
        }
        let name = match output {
            Some(output) if output.label() != output.name() => {
                format!("{} · {}", output.label(), output.name())
            }
            Some(output) => output.name().to_owned(),
            None => tr(msg!("All displays")).to_owned(),
        };
        // The number of the display, as on the Displays page, small in the corner.
        if let Some(number) = number {
            let label = Disc::new(&number.to_string());
            label.set_halign(gtk::Align::End);
            label.set_valign(gtk::Align::Start);
            label.set_can_target(false);
            screen.add_overlay(&label);
        }
        let tile = gtk::Button::new();
        tile.set_child(Some(&screen));
        tile.set_overflow(gtk::Overflow::Hidden);
        tile.add_css_class("flat");
        tile.add_css_class("st-wallpaper-tile");
        tile.set_tooltip_text(Some(&name));
        let description = match number {
            Some(number) => trf(
                msg!("Display {number}, {name}"),
                &[("number", &number), ("name", &name)],
            ),
            None => name,
        };
        tile.update_property(&[gtk::accessible::Property::Label(&description)]);
        tile
    }

    /// What the edited output shows and where it comes from, the fit and the color.
    pub(super) fn refresh_current(self: &Rc<Self>, target: Option<&str>) {
        let look = part("wallpaper current look", || self.look(target));
        let color = self.color_value(target);
        let home = glib::home_dir();
        let (title, detail) = part("wallpaper current text", || match &look {
            Look::Picture(image) => {
                let path = wallpaper::expand(image, Some(&home));
                let folder = path.parent().map(tilde).unwrap_or_default();
                // TRANSLATORS: Where the picture a display shows is, {folder} like ~/Pictures.
                let place = trf(msg!("Picture in {folder}"), &[("folder", &folder)]);
                (self.title_of(&path), self.with_author(&path, place))
            }
            Look::Collection(name, current) => {
                // TRANSLATORS: What a display shows: a picture of the collection {name}.
                let from = trf(msg!("Collection {name}"), &[("name", name)]);
                match current {
                    Some(path) => (self.title_of(path), self.with_author(path, from)),
                    None => (tr(msg!("No picture")).to_owned(), from),
                }
            }
            Look::Color => (
                tr(msg!("Solid color")).to_owned(),
                // TRANSLATORS: What a display shows: one color, {color} like #285577.
                trf(msg!("Color {color}"), &[("color", &color.to_string())]),
            ),
        });
        for (label, text) in [(&self.title, title), (&self.detail, detail)] {
            label.set_text(&text);
            label.set_tooltip_text(Some(&text));
        }
        // The default is shown: say where it comes from; else offer to go back to it.
        let own = part("wallpaper current own keys", || {
            !self.own_keys(target).is_empty()
        });
        self.use_default.set_sensitive(own);
        let origin = part("wallpaper current origin", || self.fallback_origin(target));
        self.use_default.set_tooltip_text(Some(&origin));
        self.shown_picture.replace(self.picture_of(target));
        if matches!(look, Look::Collection(..)) {
            self.ask_outlook((!own).then_some(origin));
        } else {
            // Nothing asked before counts any more.
            self.asked.set(self.asked.get().wrapping_add(1));
            self.show_until(&if own {
                tr(msg!("Stays until you pick something else")).to_owned()
            } else {
                origin
            });
            self.previous.set_sensitive(false);
            self.next.set_sensitive(false);
        }
        part("wallpaper current check picture", || {
            self.check_picture(self.picture_of(target));
        });
        part("wallpaper current buttons", || {
            let fill = match self.value(FILL, target) {
                Some(Value::Choice(fill)) => fill,
                _ => "fill".to_owned(),
            };
            self.fits.show(FITS.iter().position(|(id, _)| *id == fill));
            self.fits.set_sensitive(!matches!(look, Look::Color));
            self.color.show(color);
        });
        part("wallpaper current frame color", || set_frame_color(color));
    }

    /// The title of a downloaded photo, else the name of the file.
    fn title_of(&self, path: &Path) -> String {
        if let Some(photo) = self.photos.photo_at(path) {
            return photo.title.clone();
        }
        path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        )
    }

    /// `place` after who took the picture at `path`, if that is known.
    fn with_author(&self, path: &Path, place: String) -> String {
        match self.photos.author(path) {
            Some(author) => format!("{author} · {place}"),
            None => place,
        }
    }

    fn show_until(&self, text: &str) {
        self.until.set_text(text);
        self.until.set_tooltip_text(Some(text));
    }

    /// Says when the next picture of the collection comes, after its `origin` if it is the
    /// default, and whether there are others to go to.
    fn ask_outlook(self: &Rc<Self>, origin: Option<String>) {
        let Some(state) = self.model.state() else {
            return;
        };
        let asked = self.asked.get().wrapping_add(1);
        self.asked.set(asked);
        let output = self.collection_output();
        let state = State::clone(&state);
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let outlook = wallpaper::outlook(&state, output.as_deref()).await;
            let Some(ui) = weak.upgrade().filter(|ui| ui.asked.get() == asked) else {
                return;
            };
            let next = outlook.map(|outlook| coming(outlook.next));
            let texts: Vec<String> = origin.into_iter().chain(next).collect();
            ui.show_until(&texts.join(" · "));
            ui.previous
                .set_sensitive(outlook.is_some_and(|outlook| outlook.has_previous));
            ui.next
                .set_sensitive(outlook.is_some_and(|outlook| outlook.has_next));
        });
    }

    /// Looks now and then, while the page is seen, at how long the picture stays, and whether its
    /// timer changed it.
    pub(super) fn follow_time(self: &Rc<Self>) {
        let look = |ui: &Rc<Self>| {
            let target = ui.target();
            let target = target.as_deref();
            if *ui.shown_picture.borrow() != ui.picture_of(target) {
                ui.refresh();
            } else if matches!(ui.look(target), Look::Collection(..)) {
                let is_default = ui.own_keys(target).is_empty();
                ui.ask_outlook(is_default.then(|| ui.fallback_origin(target)));
            }
        };
        let weak = Rc::downgrade(self);
        glib::timeout_add_seconds_local(LOOK_AGAIN, move || {
            let Some(ui) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if on_screen(&ui.body) {
                look(&ui);
            }
            glib::ControlFlow::Continue
        });
        let weak = Rc::downgrade(self);
        self.body.connect_map(move |_| {
            if let Some(ui) = weak.upgrade() {
                look(&ui);
            }
        });
    }

    /// Says below what the edited output shows if its picture `path` doesn't exist or can't be
    /// read, so swaybg can't show it either.
    fn check_picture(self: &Rc<Self>, path: Option<PathBuf>) {
        if *self.checked.borrow() == path {
            return;
        }
        self.checked.replace(path.clone());
        self.warning.set_visible(false);
        let Some(path) = path else { return };
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        let shown = path.clone();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let exists = {
                let path = path.clone();
                gio::spawn_blocking(move || path.exists()).await
            };
            let warn = move |text: &str| {
                let ui = weak.upgrade();
                if let Some(ui) = ui.filter(|ui| ui.checked.borrow().as_ref() == Some(&path)) {
                    ui.warning.set_text(text);
                    ui.warning.set_visible(true);
                }
            };
            if matches!(exists, Ok(false)) {
                warn(&trf(
                    msg!("{picture} doesn\u{2019}t exist, so the display stays black"),
                    &[("picture", &name)],
                ));
                return;
            }
            when_readable(&shown, move |readable| {
                if !readable {
                    warn(&trf(
                        msg!(
                            "{picture} can\u{2019}t be read, so swaybg likely can\u{2019}t show it \
                             either. Pictures in WebP, AVIF or JPEG XL need an image loader for \
                             gdk-pixbuf, like webp-pixbuf-loader."
                        ),
                        &[("picture", &name)],
                    ));
                }
            });
        });
    }

    /// Switches between editing every output and one output at a time. Back to every output,
    /// the values of single outputs go, after asking.
    pub(super) fn switch_same(self: &Rc<Self>, same: bool) {
        if self.syncing.get() {
            return;
        }
        if !same {
            self.separate.set(Some(true));
            self.refresh();
            return;
        }
        let own = self
            .model
            .state()
            .map(|state| own_outputs(&state))
            .unwrap_or_default();
        if own.is_empty() {
            self.separate.set(Some(false));
            self.refresh();
            return;
        }
        let weak = Rc::downgrade(self);
        let window = window_of(&self.body);
        glib::spawn_future_local(async move {
            let is_yes = is_confirmed(
                window.as_ref(),
                (
                    tr(msg!("Use the same wallpaper on all displays?")),
                    tr(msg!(
                        "The wallpapers set for single displays are removed, and every display \
                         shows the wallpaper set for all of them"
                    )),
                ),
                tr(msg!("Use the Same Wallpaper")),
                Weight::Plain,
            )
            .await;
            let Some(ui) = weak.upgrade() else { return };
            if is_yes {
                ui.trouble.acts_at(&ui.controls);
                for (key, output) in &own {
                    ui.model.reset(key, Some(output));
                }
                ui.separate.set(Some(false));
            }
            ui.refresh();
        });
    }

    /// Shows the next picture of the edited output's collection. The page shows it when the model
    /// says it changed, and a failure as one of the collection's.
    pub(super) fn next_picture(&self) {
        self.model.next_picture(self.collection_output().as_deref());
    }
}

/// When the next picture comes.
fn coming(next: Upcoming) -> String {
    let left = match next {
        Upcoming::Never => return tr(msg!("Stays until you pick another picture")).to_owned(),
        Upcoming::Login => return tr(msg!("Next picture at login")).to_owned(),
        Upcoming::Tomorrow => return tr(msg!("Next picture tomorrow")).to_owned(),
        Upcoming::In(left) => left,
    };
    // Up to the next whole one: "in 1 minute" until it changes.
    let minutes = usize::try_from(left.as_secs().div_ceil(60).max(1)).unwrap_or(usize::MAX);
    if minutes < 2 * 60 {
        return ntrf(
            msg_plural!(
                "Next picture in {count} minute",
                "Next picture in {count} minutes"
            ),
            minutes,
            &[("count", &minutes)],
        );
    }
    let hours = (minutes + 30) / 60;
    if hours < 48 {
        return ntrf(
            msg_plural!(
                "Next picture in {count} hour",
                "Next picture in {count} hours"
            ),
            hours,
            &[("count", &hours)],
        );
    }
    let days = (hours + 12) / 24;
    ntrf(
        msg_plural!(
            "Next picture in {count} day",
            "Next picture in {count} days"
        ),
        days,
        &[("count", &days)],
    )
}

/// Where the tiles of `outputs` go in the preview: at their places in the output layout. Without
/// a session, when no output has a place, they stand side by side at the size of their screens;
/// without outputs, one tile stands for all of them.
pub(super) fn arrange(outputs: &[Output]) -> Vec<(Option<&Output>, Rect)> {
    let placed: Vec<(Option<&Output>, Rect)> = outputs
        .iter()
        .filter_map(|output| Some((Some(output), output.rect()?)))
        .collect();
    if !placed.is_empty() {
        return placed;
    }
    if outputs.is_empty() {
        return vec![(None, screen_at(0, SCREEN))];
    }
    let mut x = 0;
    outputs
        .iter()
        .map(|output| {
            let size = output
                .pixels()
                .and_then(|(width, height)| {
                    Some((i32::try_from(width).ok()?, i32::try_from(height).ok()?))
                })
                .unwrap_or(SCREEN);
            let rect = screen_at(x, size);
            x = x.saturating_add(size.0);
            (Some(output), rect)
        })
        .collect()
}

/// A screen of `width` × `height` at `x` on the top edge.
fn screen_at(x: i32, (width, height): (i32, i32)) -> Rect {
    Rect {
        x,
        y: 0,
        width,
        height,
    }
}

/// The outputs with a wallpaper value of their own: each key and output.
pub(super) fn own_outputs(state: &State) -> Vec<(&'static str, String)> {
    state
        .entries()
        .into_iter()
        .filter(|entry| entry.setting.key().starts_with("wallpaper."))
        .filter_map(|entry| Some((entry.setting.key(), entry.device?.to_owned())))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use sway_things_core::wallpaper::Upcoming;

    use super::coming;

    #[test]
    fn the_next_picture_comes_in_round_numbers() {
        let at = |seconds| coming(Upcoming::In(Duration::from_secs(seconds)));
        assert_eq!(at(0), "Next picture in 1 minute");
        assert_eq!(at(11 * 60 + 1), "Next picture in 12 minutes");
        assert_eq!(at(3 * 3600 - 60), "Next picture in 3 hours");
        assert_eq!(at(72 * 3600), "Next picture in 3 days");
    }
}
