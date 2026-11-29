// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The XKB rules of the system, for the Keyboard page: the keyboard models, layouts, variants and
//! options to pick from. They are read once at startup, off the main context ([`preload`]).

use std::future::Future;
use std::sync::OnceLock;

use gtk::{gio, glib};
use sway_things_core::xkb::{Item, XkbRules};

/// The rules [`preload`] read.
static RULES: OnceLock<XkbRules> = OnceLock::new();

/// Starts reading the XKB rules of the system in `gio::spawn_blocking`; the future keeps them for
/// [`rules`] once read. A file that can't be read is logged. The app awaits it before it builds
/// its window, so every page finds them; a test that builds a window awaits it first too.
pub fn preload() -> impl Future<Output = ()> {
    let loading = gio::spawn_blocking(XkbRules::load_on_disk);
    async move {
        let Ok((rules, errors)) = loading.await else {
            glib::g_warning!("sway-things", "XKB rules: reading them stopped");
            return;
        };
        for error in errors {
            glib::g_warning!("sway-things", "XKB rules: {error}");
        }
        // Read twice, the first ones stay.
        if RULES.set(rules).is_err() {
            glib::g_debug!("sway-things", "XKB rules: already read");
        }
    }
}

/// The XKB rules of the system, as [`preload`] read them; empty before or without the base file.
/// Then the lists are empty, and the page shows the names it gets from the settings.
pub fn rules() -> &'static XkbRules {
    static EMPTY: OnceLock<XkbRules> = OnceLock::new();
    RULES
        .get()
        .unwrap_or_else(|| EMPTY.get_or_init(XkbRules::default))
}

/// The name of a layout to show: its description, or its name if the rules don't know it.
pub fn layout_label(layout: &str) -> String {
    rules()
        .layout(layout)
        .map_or_else(|| layout.to_owned(), |known| known.item.shown().to_owned())
}

/// The name of a variant of `layout` to show.
pub fn variant_label(layout: &str, variant: &str) -> String {
    rules()
        .variant(layout, variant)
        .map_or_else(|| variant.to_owned(), |known| known.shown().to_owned())
}

/// Whether `item` matches the lowercase `query`: its name, description (in English or as shown),
/// short description, or one of its languages or countries.
pub fn matches(item: &Item, query: &str) -> bool {
    let contains = |text: &str| text.to_lowercase().contains(query);
    contains(&item.name)
        || item.description.as_deref().is_some_and(contains)
        || contains(item.shown())
        || item.short_description.as_deref().is_some_and(contains)
        || item.languages.iter().any(|language| contains(language))
        || item.countries.iter().any(|country| contains(country))
}

#[cfg(test)]
mod tests {
    use super::matches;
    use sway_things_core::xkb::Item;

    #[test]
    fn search_matches_names_descriptions_languages_and_countries() {
        let item = Item {
            name: "de".to_owned(),
            description: Some("German".to_owned()),
            languages: vec!["ger".to_owned()],
            countries: vec!["AT".to_owned()],
            ..Item::default()
        };
        for query in ["de", "germ", "ger", "at"] {
            assert!(matches(&item, query), "{query}");
        }
        assert!(!matches(&item, "french"));
    }
}
