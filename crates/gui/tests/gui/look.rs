// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Apps Look & Feel with GSettings in memory.

use super::*;
pub(crate) fn check_look() -> Vec<(String, Outcome)> {
    vec![
        (
            "look: a row shows what GSettings has and a pick writes it there".to_owned(),
            check_look_gsettings(),
        ),
        (
            "look: a font row shows the font and keeps it".to_owned(),
            check_look_font(),
        ),
        (
            "look: the automatic style shows its schedule and until when it stays".to_owned(),
            check_look_automatic(),
        ),
        (
            "look: a value GSettings refuses shows under its row".to_owned(),
            check_look_refused(),
        ),
    ]
}

/// GSettings without the schema: every write fails.
#[derive(Debug)]
pub(crate) struct NoSchema;

impl GSettingsStore for NoSchema {
    fn set(&self, key: GSettingsKey, _: &Value) -> Result<(), GSettingsError> {
        Err(GSettingsError::NoSchema { key })
    }
    fn reset(&self, key: GSettingsKey) -> Result<(), GSettingsError> {
        Err(GSettingsError::NoSchema { key })
    }
    fn value(&self, _: GSettingsKey) -> Option<Value> {
        None
    }
    fn check(&self, key: GSettingsKey, _: &Value) -> Result<(), GSettingsError> {
        Err(GSettingsError::NoSchema { key })
    }
}

/// The rows of the automatic style show only with it, in place of the one GTK theme, and the note
/// below it says until when it stays, or what is wrong with the times.
pub(crate) fn check_look_automatic() -> Outcome {
    const ITS_OWN: [&str; 5] = [
        "look.schedule",
        "look.dark_from",
        "look.dark_to",
        "look.gtk_theme_light",
        "look.gtk_theme_dark",
    ];
    let stored = "version = 1\n\n[look]\nstyle = \"auto\"\nschedule = \"times\"\n";
    let fixture = fixture(SWAY, stored, USERS, true)?;
    let window = open(&fixture, Page::AppsLookFeel)?;
    let shows = |key: &str| row(&window, key).is_ok_and(|row| row.is_mapped());
    let said = || {
        let content = window.content();
        content.map_or_else(Vec::new, |content| {
            all::<gtk::Label>(&content)
                .iter()
                .filter(|label| label.is_mapped())
                .map(|label| label.text().to_string())
                .collect()
        })
    };
    let until = |text: &String| text == "Dark until 07:00" || text == "Light until 20:00";
    let ready = run_until(Duration::from_secs(5), || {
        ITS_OWN.iter().all(|key| shows(key)) && said().iter().any(until)
    });
    ensure(ready, &format!("the page says {:?}", said()))?;
    ensure(!shows("look.gtk_theme"), "the one GTK theme shows too")?;
    let theme = row(&window, "look.gtk_theme_dark")?;
    ensure(theme.dropdown().is_some(), "the dark theme is no drop-down")?;

    let set = |key: &'static str, value: Value| {
        fixture.model.set(key, None, value);
        wait_for_model(&fixture.model)
    };
    set("look.dark_to", Value::Text("20:00".to_owned()))?;
    let wrong = run_until(Duration::from_secs(5), || {
        said()
            .iter()
            .any(|text| text.contains("Set two different times"))
    });
    ensure(wrong, "two equal times aren't a problem")?;

    set("look.style", Value::Choice("prefer-light".to_owned()))?;
    let gone = run_until(Duration::from_secs(5), || {
        !ITS_OWN.iter().any(|key| shows(key)) && shows("look.gtk_theme")
    });
    ensure(gone, "the schedule still shows with the light style")?;
    ensure(
        !said().iter().any(|text| text.contains("different times")),
        "the note stays",
    )?;
    window.destroy();
    Ok(())
}

/// A style GSettings can't take is stored, and its row says that apps keep their own.
pub(crate) fn check_look_refused() -> Outcome {
    let fixture = fixture_with_gsettings(
        SWAY,
        "version = 1\n",
        USERS,
        true,
        None,
        None,
        Some(Box::new(NoSchema)),
    )?;
    let window = open(&fixture, Page::AppsLookFeel)?;
    let style = row(&window, "look.style")?;
    let choice = style
        .controls()
        .into_iter()
        .find_map(|control| control.downcast::<gtk::DropDown>().ok())
        .ok_or_else(|| "  the style row has no drop-down".to_owned())?;
    choice.set_selected(2);
    wait_for_model(&fixture.model)?;
    let shown = run_until(Duration::from_secs(5), || style.error().is_some());
    ensure(shown, "the row shows no error")?;
    let error = style.error().unwrap_or_default();
    ensure(
        error.contains("org.gnome.desktop.interface"),
        &format!("the row shows {error:?}"),
    )?;
    window.destroy();
    Ok(())
}

/// The key of `key` in the interface schema.
pub(crate) fn interface(key: &'static str) -> GSettingsKey {
    GSettingsKey {
        schema: INTERFACE,
        key,
    }
}

/// Apps Look & Feel with GSettings in memory: a theme set with another tool shows in its row as
/// GSettings', a style picked in the app goes to `color-scheme` as its id, and a reset puts the
/// key back to its default.
pub(crate) fn check_look_gsettings() -> Outcome {
    let store = MemoryGSettings::default();
    store
        .set(
            interface("gtk-theme"),
            &Value::Text("Elsewhere-dark".to_owned()),
        )
        .map_err(|error| error.to_string())?;
    let fixture = fixture_with_gsettings(
        SWAY,
        "version = 1\n",
        USERS,
        true,
        None,
        None,
        Some(Box::new(store.clone())),
    )?;
    let window = open(&fixture, Page::AppsLookFeel)?;
    let theme = row(&window, "look.gtk_theme")?;
    let dropdown = theme
        .dropdown()
        .ok_or_else(|| "  the theme row has no drop-down".to_owned())?;
    let shown = dropdown
        .selected_item()
        .and_downcast::<gtk::StringObject>()
        .map(|item| item.string().to_string());
    // Not installed, so it shows by its name.
    ensure(
        shown.as_deref() == Some("Elsewhere-dark"),
        &format!("the theme row shows {shown:?}, not GSettings' theme"),
    )?;
    let setting = |key| {
        Registry::builtin()
            .get(key)
            .ok_or_else(|| format!("  no setting {key}"))
    };
    let view = fixture
        .model
        .view(setting("look.gtk_theme")?, None)
        .ok_or("  no settings")?;
    ensure(view.source == Source::Desktop, "the theme isn't GSettings'")?;

    let style = row(&window, "look.style")?;
    let choice = style
        .controls()
        .into_iter()
        .find_map(|control| control.downcast::<gtk::DropDown>().ok())
        .ok_or_else(|| "  the style row has no drop-down".to_owned())?;
    // Default, Light, Dark, Automatic.
    choice.set_selected(2);
    wait_for_model(&fixture.model)?;
    ensure(
        store.get(INTERFACE, "color-scheme") == Some(Value::Text("prefer-dark".to_owned())),
        "Dark didn't reach color-scheme",
    )?;
    ensure(style.error().is_none(), "the change shows an error")?;
    fixture.model.reset("look.style", None);
    wait_for_model(&fixture.model)?;
    ensure(
        store.get(INTERFACE, "color-scheme").is_none(),
        "the reset didn't reset color-scheme",
    )?;
    window.destroy();
    Ok(())
}

/// The interface font shows as it is stored, in a button that opens the font picker.
pub(crate) fn check_look_font() -> Outcome {
    let fixture = fixture(
        SWAY,
        "version = 1\n\n[look]\nfont = \"Cantarell Bold 12\"\n",
        USERS,
        true,
    )?;
    let window = open(&fixture, Page::AppsLookFeel)?;
    let font = row(&window, "look.font")?;
    let button = font
        .controls()
        .into_iter()
        .find_map(|control| control.downcast::<gtk::MenuButton>().ok())
        .ok_or_else(|| "  the font row has no button".to_owned())?;
    let shows: Vec<_> = all::<gtk::Label>(button.upcast_ref())
        .iter()
        .map(|label| label.text().to_string())
        .collect();
    ensure(
        shows.iter().any(|text| text == "Cantarell Bold 12"),
        &format!("  the font row shows {shows:?}"),
    )?;
    window.destroy();
    Ok(())
}
