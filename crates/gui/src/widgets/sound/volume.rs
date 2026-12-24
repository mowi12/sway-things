// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A volume control: a mute button, a slider and the level in percent.
//!
//! Moving the slider sends the level at once, but never two requests at a time: while one is on
//! its way, only the newest level waits, and it is sent next. What the server reports while the
//! slider is being moved (and for a moment after) doesn't move it back, so a slow answer can't
//! make the slider jump under the pointer.

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::glib;
use gtk::prelude::*;

use crate::i18n::{msg, tr, trf};
use sway_things_ui::{Slider, Toggle};

/// How long after the last move of the slider the server's reports are ignored for it.
const HOLD: Duration = Duration::from_millis(800);

/// What a control does with a level (a fraction, 1.0 is 100 %) or a mute.
pub type Send<T> = Rc<dyn Fn(T) -> Pin<Box<dyn Future<Output = ()>>>>;

/// Whether the control is for something that plays or something that records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// An output or a stream that plays: speaker icons.
    Playing,
    /// An input or a stream that records: microphone icons.
    Recording,
}

/// A mute button, a slider and the level in percent, in one line.
#[derive(Clone)]
pub struct VolumeControl {
    line: gtk::Box,
    mute: Toggle,
    slider: Slider,
    kind: Kind,
    state: Rc<State>,
}

#[derive(Default)]
struct State {
    /// Set while the control is updated from the server, so the change isn't sent back.
    updating: Cell<bool>,
    /// Until when the server's reports don't move the slider.
    held_until: Cell<Option<Instant>>,
    /// The newest level not sent yet, while a request is on its way.
    wanted: Cell<Option<f64>>,
    /// Whether a request is on its way.
    busy: Cell<bool>,
    level: RefCell<Option<Send<f64>>>,
    muted: RefCell<Option<Send<bool>>>,
    /// The mute button's name for screen readers.
    mute_name: RefCell<String>,
    /// The level the server reported last, shown once the slider is let go.
    reported: Cell<Option<f64>>,
    /// How far the slider goes, a fraction.
    loudest: Cell<f64>,
}

impl VolumeControl {
    /// A control named `name` for screen readers ("Output volume").
    pub fn new(name: &str, kind: Kind) -> Self {
        let mute = Toggle::default();
        mute.add_css_class("flat");
        mute.set_valign(gtk::Align::Center);
        let slider = Slider::over((0.0, 100.0), 1.0, |percent| {
            trf(msg!("{percent} %"), &[("percent", &percent.round())])
        });
        slider.set_hexpand(true);
        slider.set_width_request(140);
        slider.set_valign(gtk::Align::Center);
        slider.scale().set_increments(5.0, 10.0);
        slider.set_name_for_readers(name);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        line.set_hexpand(true);
        line.append(&mute);
        line.append(&slider);
        let control = Self {
            line,
            mute,
            slider,
            kind,
            state: Rc::default(),
        };
        control.state.mute_name.replace(tr(msg!("Mute")).to_owned());
        control.connect();
        control.show(0.0, false, 1.0);
        control
    }

    /// The line to put into a row.
    pub fn widget(&self) -> &gtk::Box {
        &self.line
    }

    /// The slider, in percent; for tests.
    pub fn slider(&self) -> &Slider {
        &self.slider
    }

    /// The mute button, for tests.
    pub fn mute_button(&self) -> &Toggle {
        &self.mute
    }

    /// Names the slider `volume` and the mute button `mute` for screen readers, such as
    /// "Volume of Firefox" and "Mute Firefox".
    pub fn set_names(&self, volume: &str, mute: &str) {
        self.slider.set_name_for_readers(volume);
        if *self.state.mute_name.borrow() != mute {
            self.state.mute_name.replace(mute.to_owned());
            show_muted(
                &self.mute,
                self.kind,
                &self.state,
                self.level(),
                self.mute.is_active(),
            );
        }
    }

    /// Sends a new level with `level` and a mute with `muted`.
    pub fn on_change(&self, level: Send<f64>, muted: Send<bool>) {
        self.state.level.replace(Some(level));
        self.state.muted.replace(Some(muted));
    }

    /// Shows the server's `level` (a fraction) and `muted`, with the slider going up to
    /// `loudest`; the slider keeps its place while it is being moved.
    pub fn show(&self, level: f64, muted: bool, loudest: f64) {
        let state = &self.state;
        state.reported.set(Some(level));
        state.updating.set(true);
        // While a level is on its way or was just set, the server's report may be older.
        let held = state.busy.get()
            || state
                .held_until
                .get()
                .is_some_and(|until| Instant::now() < until);
        // Above the loudest offered (set elsewhere), the slider reaches the level.
        let loudest = loudest.max(level).max(1.0);
        if (state.loudest.replace(loudest) - loudest).abs() > f64::EPSILON {
            self.slider.set_range(0.0, loudest * 100.0);
            // Louder than this can distort.
            self.slider.set_mark((loudest > 1.0).then_some(100.0));
        }
        if !held {
            self.slider.show(level * 100.0);
        }
        self.mute.set_active(muted);
        show_muted(&self.mute, self.kind, state, self.level(), muted);
        state.updating.set(false);
    }

    /// The level at the slider, a fraction.
    fn level(&self) -> f64 {
        self.slider.value() / 100.0
    }

    /// Connects the slider and the mute button. The handlers hold the widgets weakly, so a
    /// control whose row goes is freed with it.
    fn connect(&self) {
        let (mute, kind) = (self.mute.downgrade(), self.kind);
        let state = Rc::clone(&self.state);
        let shown = self.slider.downgrade();
        self.slider.scale().connect_value_changed(move |scale| {
            let Some(mute) = mute.upgrade() else {
                return;
            };
            let level = scale.value() / 100.0;
            show_muted(&mute, kind, &state, level, mute.is_active());
            if state.updating.get() {
                return;
            }
            state.held_until.set(Some(Instant::now() + HOLD));
            send_level(&state, level, shown.clone());
        });
        let slider = self.slider.downgrade();
        let state = Rc::clone(&self.state);
        self.mute.connect_toggled(move |mute| {
            let Some(slider) = slider.upgrade() else {
                return;
            };
            show_muted(mute, kind, &state, slider.value() / 100.0, mute.is_active());
            if state.updating.get() {
                return;
            }
            let send = state.muted.borrow().clone();
            if let Some(send) = send {
                glib::spawn_future_local(send(mute.is_active()));
            }
        });
    }
}

/// Shows `muted` on `mute`, with the icon of `level` (a fraction).
fn show_muted(mute: &Toggle, kind: Kind, state: &State, level: f64, muted: bool) {
    mute.set_icon_name(icon(kind, level, muted));
    // The button's name stays; its pressed state says whether it is muted.
    let tooltip = if muted {
        tr(msg!("Unmute"))
    } else {
        tr(msg!("Mute"))
    };
    mute.set_tooltip_text(Some(tooltip));
    mute.set_name_for_readers(&state.mute_name.borrow());
}

/// Sends `level` with `state`'s sender, or keeps it for after the request on its way.
fn send_level(state: &Rc<State>, level: f64, slider: glib::WeakRef<Slider>) {
    if state.busy.get() {
        state.wanted.set(Some(level));
        return;
    }
    let Some(send) = state.level.borrow().clone() else {
        return;
    };
    state.busy.set(true);
    let state = Rc::clone(state);
    glib::spawn_future_local(async move {
        send(level).await;
        while let Some(level) = state.wanted.take() {
            send(level).await;
        }
        state.busy.set(false);
        // The protection lasts a moment after the last answer, for the report that follows it.
        state.held_until.set(Some(Instant::now() + HOLD));
        // Then the slider shows what the server has, also when it refused the last level and
        // reported nothing new.
        glib::timeout_future(HOLD).await;
        let held = state.busy.get()
            || state
                .held_until
                .get()
                .is_some_and(|until| Instant::now() < until);
        if let (false, Some(slider), Some(reported)) =
            (held, slider.upgrade(), state.reported.get())
        {
            state.updating.set(true);
            slider.show(reported * 100.0);
            state.updating.set(false);
        }
    });
}

/// The icon for `level` (a fraction) and `muted`, by `kind`.
fn icon(kind: Kind, level: f64, muted: bool) -> &'static str {
    match kind {
        Kind::Playing if muted || level <= 0.0 => "audio-volume-muted-symbolic",
        Kind::Playing if level < 0.34 => "audio-volume-low-symbolic",
        Kind::Playing if level < 0.67 => "audio-volume-medium-symbolic",
        Kind::Playing => "audio-volume-high-symbolic",
        Kind::Recording if muted || level <= 0.0 => "microphone-sensitivity-muted-symbolic",
        Kind::Recording if level < 0.34 => "microphone-sensitivity-low-symbolic",
        Kind::Recording if level < 0.67 => "microphone-sensitivity-medium-symbolic",
        Kind::Recording => "microphone-sensitivity-high-symbolic",
    }
}

#[cfg(test)]
mod tests {
    use super::{Kind, icon};

    #[test]
    fn the_icon_follows_the_level_and_the_mute() {
        assert_eq!(
            icon(Kind::Playing, 0.5, true),
            "audio-volume-muted-symbolic"
        );
        assert_eq!(
            icon(Kind::Playing, 0.0, false),
            "audio-volume-muted-symbolic"
        );
        assert_eq!(icon(Kind::Playing, 0.2, false), "audio-volume-low-symbolic");
        assert_eq!(
            icon(Kind::Playing, 1.4, false),
            "audio-volume-high-symbolic"
        );
        assert_eq!(
            icon(Kind::Recording, 0.5, false),
            "microphone-sensitivity-medium-symbolic"
        );
    }
}
