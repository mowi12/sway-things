// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What each display shows of the wallpaper, read from the model alone: what Sway Things stores
//! for it, else its default ([`Fallback`]). The page reads it through its `Ui`, and other pages
//! (the colors from the wallpaper on the Windows page) read it here.

use std::path::PathBuf;

use sway_things_core::command::Color;
use sway_things_core::home;
use sway_things_core::registry::wallpaper::{COLOR, FILL, IMAGE};
use sway_things_core::registry::{Registry, Value};
use sway_things_core::sway_outputs::Output;
use sway_things_core::wallpaper::{self, COLLECTION};

use super::{Fallback, Look};
use crate::model::Model;

/// The wallpaper settings Sway Things stores for exactly `output` (`None`: every output).
pub(super) fn own_keys(model: &Model, output: Option<&str>) -> Vec<&'static str> {
    model
        .state()
        .map(|state| {
            state
                .entries()
                .into_iter()
                .filter(|entry| {
                    entry.setting.key().starts_with("wallpaper.") && entry.device == output
                })
                .map(|entry| entry.setting.key())
                .collect()
        })
        .unwrap_or_default()
}

/// What `output` (`None`: every output) shows once Sway Things stores no wallpaper for it.
pub(super) fn fallback(model: &Model, output: Option<&str>) -> Fallback {
    if output.is_some() && !own_keys(model, None).is_empty() {
        return Fallback::AllDisplays;
    }
    let registry = Registry::builtin();
    let line = registry
        .get(IMAGE)
        .and_then(|image| model.report(image, output))
        .and_then(|report| report.user_value().cloned());
    let Some(line) = line else {
        return Fallback::Sway;
    };
    let image = match &line.value {
        Ok(Value::Text(image)) if !image.is_empty() => Some(image.clone()),
        _ => None,
    };
    let fill = match registry
        .get(FILL)
        .and_then(|fill| fill.read(&line.directive))
    {
        Some(Ok(Value::Choice(fill))) => Some(fill),
        _ => None,
    };
    let color = match registry
        .get(COLOR)
        .and_then(|color| color.read(&line.directive))
    {
        Some(Ok(Value::Color(color))) => color,
        _ => Color::rgb(0, 0, 0),
    };
    Fallback::Config {
        image,
        fill,
        color,
        file: line.file().to_path_buf(),
        line: line.line(),
    }
}

/// The picture and color `output` shows once Sway Things stores no wallpaper for it.
pub(super) fn fallback_look(model: &Model, output: Option<&str>) -> (Option<PathBuf>, Color) {
    match fallback(model, output) {
        Fallback::AllDisplays => (picture_of(model, None), color_value(model, None)),
        Fallback::Config { image, color, .. } => (
            image.map(|image| home::expand(&image, Some(&gtk::glib::home_dir()))),
            color,
        ),
        Fallback::Sway => (None, Color::rgb(0, 0, 0)),
    }
}

/// The picture `output` shows now, if any: its own, or the current one of its collection.
pub(super) fn picture_of(model: &Model, output: Option<&str>) -> Option<PathBuf> {
    match look(model, output) {
        Look::Picture(image) => Some(home::expand(&image, Some(&gtk::glib::home_dir()))),
        Look::Collection(_, current) => current,
        Look::Color => None,
    }
}

/// What `output` shows (`None`: every output).
pub(super) fn look(model: &Model, output: Option<&str>) -> Look {
    let text = |key| match value(model, key, output) {
        Some(Value::Text(text)) => text,
        _ => String::new(),
    };
    let collection = text(COLLECTION);
    if !collection.is_empty() {
        // The link of the output's own collection, else of every output's.
        let current = model.state().and_then(|state| {
            let own = wallpaper::shown_on(&state, output).is_some();
            wallpaper::current(
                &state
                    .paths()
                    .wallpaper_link(if own { output } else { None }),
            )
        });
        return Look::Collection(collection, current);
    }
    let image = text(IMAGE);
    if image.is_empty() {
        Look::Color
    } else {
        Look::Picture(image)
    }
}

/// The value of `key` in effect for `output`.
pub(super) fn value(model: &Model, key: &str, output: Option<&str>) -> Option<Value> {
    let setting = Registry::builtin().get(key)?;
    Some(model.view(setting, output)?.value)
}

/// The color in effect for `output`.
pub(super) fn color_value(model: &Model, output: Option<&str>) -> Color {
    match value(model, COLOR, output) {
        Some(Value::Color(color)) => color,
        _ => Color::rgb(0, 0, 0),
    }
}

/// The outputs to show: the connected ones that show a wallpaper (on, and not showing another
/// display's picture), else the connected ones, else those with stored values.
pub(super) fn outputs(model: &Model) -> Vec<Output> {
    let all: Vec<Output> = model
        .outputs()
        .map(|outputs| outputs.iter().cloned().collect())
        .unwrap_or_default();
    let connected: Vec<Output> = all
        .iter()
        .filter(|output| output.is_connected())
        .cloned()
        .collect();
    let mirrors = model.displays().mirrors().unwrap_or_default();
    let showing: Vec<Output> = connected
        .iter()
        .filter(|output| {
            output.is_enabled()
                && output.rect().is_some()
                && !mirrors.contains_key(output.identifier())
        })
        .cloned()
        .collect();
    if !showing.is_empty() {
        showing
    } else if connected.is_empty() {
        all
    } else {
        connected
    }
}
