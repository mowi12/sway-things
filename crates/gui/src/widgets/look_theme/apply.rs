// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Puts many settings in place at once, with a note that offers _Undo_: a color preset of the
//! Windows page, and a theme, which colors the apps and, if asked, the windows around them.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::look::theme::Palette;
use sway_things_core::registry::look::STYLE;
use sway_things_core::registry::windows::FOCUSED_CHILD_BORDER;
use sway_things_core::registry::{Registry, Value};
use sway_things_core::view::Source;

use super::creator;
use crate::i18n::{Msg, msg, tr};
use crate::model::Model;
use crate::widgets::toast::Toast;

/// Said once a theme is on that colors only the apps.
const APPS: Msg = msg!("The apps use your new theme");
/// Said once a theme is on that colors the windows too.
const EVERYTHING: Msg = msg!("The windows and the apps use your colors");

/// The stored value of each setting before, `None` where none was stored.
type Step = Vec<(&'static str, Option<Value>)>;

/// Sets many settings as one step.
#[derive(Debug, Clone)]
pub struct Apply {
    /// What the last step replaced.
    before: Rc<RefCell<Step>>,
    toast: Toast,
}

impl Apply {
    /// Sets through `model`.
    pub fn new(model: &Model) -> Self {
        let before: Rc<RefCell<Step>> = Rc::default();
        let toast = Toast::new(glib::clone!(
            #[weak]
            model,
            #[strong]
            before,
            move || {
                for (key, value) in before.take() {
                    match value {
                        Some(value) => model.set(key, None, value),
                        None => model.reset(key, None),
                    }
                }
            }
        ));
        Self { before, toast }
    }

    /// The note with _Undo_.
    pub fn note(&self) -> &impl IsA<gtk::Widget> {
        self.toast.widget()
    }

    /// Stores `settings`, says `done` and offers _Undo_.
    pub fn settings(&self, model: &Model, settings: Vec<(&'static str, Value)>, done: &str) {
        let before = settings
            .iter()
            .filter_map(|(key, _)| {
                let view = model.view(Registry::builtin().get(key)?, None)?;
                // A theme another tool set lives only in GSettings: a reset would lose it.
                let keep = matches!(view.source, Source::Stored { .. } | Source::Desktop);
                Some((*key, keep.then_some(view.value)))
            })
            .collect();
        self.before.replace(before);
        for (key, value) in settings {
            model.set(key, None, value);
        }
        self.toast.show(done);
    }

    /// Makes `palette` the theme of the apps and turns it on, with the style that fits it: apps
    /// draw what the theme doesn't reach in that style, and light text on a light theme can't be
    /// read. With `windows`, the title bars and borders get its colors too.
    pub fn theme(&self, model: &Model, palette: &Palette, windows: bool, done: Option<Msg>) {
        let style = if palette.is_dark() {
            "prefer-dark"
        } else {
            "prefer-light"
        };
        let mut settings = palette.settings().to_vec();
        settings.push((STYLE, Value::Choice(style.to_owned())));
        if windows {
            settings.extend(palette.windows());
        }
        let done = done.unwrap_or(if windows { EVERYTHING } else { APPS });
        self.settings(model, settings, tr(done));
    }

    /// Opens the dialog that creates a theme, starting with `current`, and applies what it makes.
    pub fn create(&self, from: &gtk::Button, model: &Model, current: &Palette) {
        let apply = self.clone();
        let windows = windows_locked(model).is_none();
        creator::open(
            from,
            current,
            windows,
            glib::clone!(
                #[weak]
                model,
                move |palette, windows| apply.theme(&model, &palette, windows, None)
            ),
        );
    }
}

/// Why the colors of the windows can't be set, if they can't.
pub fn windows_locked(model: &Model) -> Option<String> {
    Registry::builtin()
        .get(FOCUSED_CHILD_BORDER)
        .and_then(|setting| model.view(setting, None))
        .and_then(|view| view.locked)
        .map(|locked| locked.text().translated())
}
