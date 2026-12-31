// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the look of the app follows: light or dark, more contrast, and the accent.
//!
//! The look itself is `sway-things-ui`'s. The accent is sway's focus color, or the app's own with
//! `app.accent_source`. GTK 4.20 and newer tell what the desktop prefers. Before, the app reads
//! the XDG Settings portal
//! ([`Appearance`](sway_things_core::environment::portals::appearance::Appearance)) and follows
//! its changes. The user's GTK theme changes nothing in the app: [`load`] pins GTK's own one.

use std::cell::{Cell, RefCell};

use futures_lite::StreamExt;
use gtk::glib;
use gtk::prelude::*;
use sway_things_core::command::Color;
use sway_things_core::dbus::Endpoint;
use sway_things_core::environment::portals::appearance::{Appearance, Change};
use sway_things_core::registry::{Registry, Value};
use sway_things_ui::style::{ROOT, Sheet};
use sway_things_ui::tokens::{OWN_ACCENT, Wishes};

use crate::model::Model;
use crate::model::measure::part;

/// The setting whose color is the accent.
const ACCENT_KEY: &str = sway_things_core::registry::windows::FOCUSED_CHILD_BORDER;
/// The preference that says where the accent comes from.
const SOURCE_KEY: &str = sway_things_core::registry::app::ACCENT_SOURCE;

/// GTK's own theme, which the look is made for.
const GTK_THEME: &str = "Default";

thread_local! {
    /// The stylesheet of the look on the default display, with what it was made for.
    static LOOK: RefCell<Option<(Sheet, Option<Wishes>)>> = const { RefCell::new(None) };
    /// Whether the portal asks for more contrast, on GTK versions that don't know it.
    static HIGH_CONTRAST: Cell<bool> = const { Cell::new(false) };
}

/// Brings the look to the default display and to every window of the app, as the desktop asks for
/// it. Call it once, after GTK is initialized; [`follow`] brings sway's accent.
pub fn load(display: &gtk::gdk::Display) {
    let settings = gtk::Settings::for_display(display);
    // Many choose the dark style by the name of their theme, which isn't used from here on.
    if settings
        .gtk_theme_name()
        .is_some_and(|name| name.to_lowercase().ends_with("-dark"))
    {
        settings.set_gtk_application_prefer_dark_theme(true);
    }
    settings.set_gtk_theme_name(Some(GTK_THEME));
    LOOK.set(Some((Sheet::install(display), None)));
    let windows = gtk::Window::toplevels();
    let dress = |windows: &gtk::gio::ListModel, from: u32, count: u32| {
        for index in from..from.saturating_add(count) {
            if let Some(window) = windows.item(index).and_downcast::<gtk::Window>() {
                window.add_css_class(ROOT);
            }
        }
    };
    dress(&windows, 0, windows.n_items());
    windows.connect_items_changed(move |windows, from, _, added| dress(windows, from, added));
    show(OWN_ACCENT);
    for property in [
        "gtk-application-prefer-dark-theme",
        "gtk-interface-color-scheme",
        "gtk-interface-contrast",
        "gtk-interface-reduced-motion",
    ] {
        if settings.find_property(property).is_some() {
            settings.connect_notify_local(Some(property), |_, _| {
                show(shown().map_or(OWN_ACCENT, |wishes| wishes.accent));
            });
        }
    }
}

/// Keeps the accent of the look as the settings of `model` ask for it.
pub fn follow(model: &Model) {
    show(accent_of(model));
    model.connect_changed(|model| show(accent_of(model)));
}

/// What the look was made for last, or `None` before [`load`].
pub fn shown() -> Option<Wishes> {
    LOOK.with_borrow(|look| look.as_ref().and_then(|(_, wishes)| *wishes))
}

/// Makes the look with `accent` and what the desktop asks for, if that isn't what it was made for.
fn show(accent: Color) {
    let Some(settings) = gtk::Settings::default() else {
        return;
    };
    let wishes = Wishes {
        dark: is_dark(&settings),
        high_contrast: HIGH_CONTRAST.get()
            || nick(&settings, "gtk-interface-contrast").is_some_and(|nick| nick == "more"),
        still: nick(&settings, "gtk-interface-reduced-motion").is_some_and(|nick| nick == "reduce"),
        accent,
    };
    LOOK.with_borrow_mut(|look| {
        let Some((sheet, shown)) = look else { return };
        if *shown != Some(wishes) {
            part("look load", || sheet.show(wishes));
            *shown = Some(wishes);
        }
    });
}

/// Whether GTK shows its dark style.
fn is_dark(settings: &gtk::Settings) -> bool {
    match nick(settings, "gtk-interface-color-scheme").as_deref() {
        Some("dark") => true,
        Some("light") => false,
        _ => settings.is_gtk_application_prefer_dark_theme(),
    }
}

/// The value of the setting `property`, an enumeration, as GTK spells it. `None` on a GTK version
/// without it.
fn nick(settings: &gtk::Settings, property: &str) -> Option<String> {
    settings.find_property(property)?;
    let value = settings.property_value(property);
    let (_, value) = glib::EnumValue::from_value(&value)?;
    Some(value.nick().to_owned())
}

/// The accent: sway's focus color, or the app's own while the preference asks for it or sway's
/// isn't known.
fn accent_of(model: &Model) -> Color {
    let value = |key: &str| {
        Registry::builtin()
            .get(key)
            .and_then(|setting| model.view(setting, None))
            .map(|view| view.value)
    };
    if value(SOURCE_KEY) == Some(Value::Choice("theme".to_owned())) {
        return OWN_ACCENT;
    }
    match value(ACCENT_KEY) {
        Some(Value::Color(color)) => color,
        _ => OWN_ACCENT,
    }
}

/// Follows the desktop's preferences from the XDG Settings portal, on GTK versions that don't do
/// that themselves (before 4.20). Without a portal nothing changes.
pub fn follow_portal() {
    let Some(settings) = gtk::Settings::default() else {
        return;
    };
    if settings
        .find_property("gtk-interface-color-scheme")
        .is_some()
    {
        // GTK reads the portal itself.
        return;
    }
    glib::spawn_future_local(async move {
        // What the user's GTK settings say without a preference from the desktop.
        let initial = settings.is_gtk_application_prefer_dark_theme();
        let apply = |change: Change| match change {
            Change::ColorScheme(scheme) => settings
                .set_gtk_application_prefer_dark_theme(scheme.prefers_dark().unwrap_or(initial)),
            Change::HighContrast(high) => {
                HIGH_CONTRAST.set(high);
                // GTK has no setting for it: this one tells every window to look again.
                settings.notify("gtk-application-prefer-dark-theme");
            }
        };
        if let Err(error) = follow_changes(apply).await {
            glib::g_debug!("sway-things", "no preferences from the portal: {error}");
        }
    });
}

/// Calls `apply` with the preferences the portal on the session bus reports, and again with each
/// change, for as long as the app runs.
async fn follow_changes(apply: impl Fn(Change)) -> Result<(), String> {
    let Some(appearance) = Appearance::connect(&Endpoint::Session).await else {
        return Ok(());
    };
    let appearance = appearance.map_err(|error| error.to_string())?;
    // First the subscription, so a change in between isn't missed.
    let mut changes = appearance
        .changes()
        .await
        .map_err(|error| error.to_string())?;
    if let Some(scheme) = appearance.color_scheme().await {
        apply(Change::ColorScheme(scheme));
    }
    if let Some(high) = appearance.high_contrast().await {
        apply(Change::HighContrast(high));
    }
    while let Some(change) = changes.next().await {
        apply(change);
    }
    Ok(())
}

/// Whether the XDG Settings portal reports a light/dark preference, which is how GTK 4,
/// libadwaita and the browsers learn it. Without a backend that provides it (such as
/// xdg-desktop-portal-gtk) they don't, whatever GSettings says.
pub async fn portal_has_color_scheme() -> bool {
    match Appearance::connect(&Endpoint::Session).await {
        Some(Ok(appearance)) => appearance.color_scheme().await.is_some(),
        _ => false,
    }
}
