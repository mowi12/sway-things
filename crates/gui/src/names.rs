// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! How a text away from a setting's row names the setting.

use sway_things_core::registry::Setting;

use crate::i18n::tr;

/// The setting with what tells it from others of the same title, and the `device` it is for:
/// "Focused window › Border", "Mouse › MX Master 3 › Enabled". Where the setting has the name of
/// its section, it is named once.
pub fn with_place(setting: &Setting, device: Option<&str>) -> String {
    let (place, title) = (tr(setting.place()), tr(setting.title()));
    let mut parts = Vec::from_iter([place].into_iter().chain(device));
    if place.to_lowercase() != title.to_lowercase() {
        parts.push(title);
    }
    parts.join(" › ")
}
