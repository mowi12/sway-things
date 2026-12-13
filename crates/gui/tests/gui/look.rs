// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Apps Look & Feel with GSettings in memory.

use sway_things_core::command::Color;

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
            "look: a value GSettings refuses shows under its row".to_owned(),
            check_look_refused(),
        ),
        (
            "look: the colors of our theme wait for it and ask for the fitting style".to_owned(),
            check_own_theme(),
        ),
        (
            "look: the preview of a theme keeps the user's own styles out".to_owned(),
            check_theme_preview(),
        ),
        (
            "look: a theme is created from a main color and can be undone".to_owned(),
            check_theme_creator(
                std::env::var_os("SWAY_THINGS_SCREENSHOTS")
                    .map(PathBuf::from)
                    .as_deref(),
            ),
        ),
    ]
}

/// While another theme is picked, the settings of Sway Things' own can't be changed; once it is
/// picked they can, and with its dark colors a note offers the dark style.
pub(crate) fn check_own_theme() -> Outcome {
    let fixture = fixture_with_gsettings(
        SWAY,
        "version = 1\n",
        USERS,
        true,
        None,
        None,
        Some(Box::new(MemoryGSettings::default())),
    )?;
    let window = open(&fixture, Page::AppsLookFeel)?;
    let accent = row(&window, "look.theme.accent")?;
    ensure(
        accent
            .controls()
            .iter()
            .all(|control| !control.is_sensitive()),
        "the accent can be changed without the theme",
    )?;
    fixture.model.set(
        "look.gtk_theme",
        None,
        Value::Text("Sway-Things".to_owned()),
    );
    wait_for_model(&fixture.model)?;
    ensure(
        accent
            .controls()
            .iter()
            .any(gtk::prelude::WidgetExt::is_sensitive),
        "the accent can't be changed with the theme",
    )?;
    let content = window.content().ok_or("  no content pane")?;
    let button = all::<gtk::Button>(&content)
        .into_iter()
        .find(|button| button.label().as_deref() == Some("Use Dark Style"))
        .ok_or("  no button for the dark style")?;
    button.emit_clicked();
    wait_for_model(&fixture.model)?;
    let state = fixture.model.state().ok_or("  no state")?;
    ensure(
        state.get("look.style", None) == Some(&Value::Choice("prefer-dark".to_owned())),
        "the button doesn't set the dark style",
    )?;
    ensure(
        !all::<gtk::Button>(&content)
            .iter()
            .any(|button| button.label().as_deref() == Some("Use Dark Style")),
        "the note stays with the dark style",
    )?;
    window.destroy();
    Ok(())
}

/// The open dialog of _Create Theme…_.
pub(crate) fn creator() -> Option<gtk::Window> {
    gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|window| window.downcast::<gtk::Window>().ok())
        .find(|window| window.has_css_class("st-theme-creator"))
}

/// Opens the dialog of _Create Theme…_ from `content`, picks a light theme, and names the white
/// texts of its preview.
fn white_in_light_preview(content: &gtk::Widget) -> Result<Vec<String>, String> {
    button_labeled(content, "Create Theme…")
        .ok_or("  no button to create a theme")?
        .emit_clicked();
    run_until(Duration::from_secs(5), || creator().is_some());
    let dialog = creator().ok_or("  no dialog to create a theme")?;
    // Of the finished themes, a light one.
    let suggestions = all::<gtk::Button>(dialog.upcast_ref())
        .into_iter()
        .filter(|button| button.has_css_class("st-theme-suggestion"))
        .collect::<Vec<_>>();
    suggestions
        .get(4)
        .ok_or("  no finished themes")?
        .emit_clicked();
    settle(&dialog)?;
    wait_for_paint(&dialog)?;
    let place = all::<gtk::Box>(dialog.upcast_ref())
        .into_iter()
        .find(|place| place.has_css_class("st-theme-window"))
        .ok_or("  no preview")?;
    let white = all::<gtk::Label>(place.upcast_ref())
        .into_iter()
        .filter(|label| {
            let color = label.color();
            color.red() + color.green() + color.blue() > 2.9
        })
        .map(|label| label.text().to_string())
        .collect::<Vec<_>>();
    dialog.destroy();
    Ok(white)
}

/// The user's own styles reach into the preview of the dialog, and stay out of what it shows.
pub(crate) fn check_theme_preview() -> Outcome {
    let fixture = fixture_with_gsettings(
        SWAY,
        "version = 1\n",
        USERS,
        true,
        None,
        None,
        Some(Box::new(MemoryGSettings::default())),
    )?;
    let window = open(&fixture, Page::AppsLookFeel)?;
    let content = window.content().ok_or("  no content pane")?;
    // Styles of the user's own that give every widget light text, as dark setups have them.
    let users = gtk::CssProvider::new();
    users.load_from_string("* { color: #ffffff; } button { background: #222222; }");
    let display = gtk::gdk::Display::default().ok_or("  no display")?;
    gtk::style_context_add_provider_for_display(
        &display,
        &users,
        gtk::STYLE_PROVIDER_PRIORITY_USER,
    );
    let light = white_in_light_preview(&content);
    gtk::style_context_remove_provider_for_display(&display, &users);
    let light = light?;
    // Only what stands on the accent or on red is white.
    ensure(
        light
            .iter()
            .all(|text| ["Focused window", "Music", "Save", "Delete"].contains(&text.as_str())),
        &format!("  the user's white text reaches the light preview: {light:?}"),
    )?;
    window.destroy();
    Ok(())
}

/// _Create Theme…_ makes the colors of one main color, and only _Use Theme_ stores them: then the
/// theme is on, and _Undo_ takes it back. Saves the dialog to `screenshots`, in dark and light.
pub(crate) fn check_theme_creator(screenshots: Option<&Path>) -> Outcome {
    let fixture = fixture_with_gsettings(
        SWAY,
        "version = 1\n",
        USERS,
        true,
        None,
        None,
        Some(Box::new(MemoryGSettings::default())),
    )?;
    let window = open(&fixture, Page::AppsLookFeel)?;
    let content = window.content().ok_or("  no content pane")?;
    let opened = || -> Result<gtk::Window, String> {
        button_labeled(&content, "Create Theme…")
            .ok_or("  no button to create a theme")?
            .emit_clicked();
        run_until(Duration::from_secs(5), || creator().is_some());
        let dialog = creator().ok_or("  no dialog to create a theme")?;
        settle(&dialog)?;
        wait_for_paint(&dialog)?;
        Ok(dialog)
    };
    let button = |dialog: &gtk::Window, label: &str| {
        button_labeled(dialog.upcast_ref(), label).ok_or(format!("  no button {label}"))
    };
    let stored = |key: &str| {
        fixture
            .model
            .state()
            .and_then(|state| state.get(key, None).cloned())
    };

    let dialog = opened()?;
    let colors = all::<gtk::ColorDialogButton>(dialog.upcast_ref());
    let main = colors.first().ok_or("  no main color")?;
    main.set_rgba(&gtk::gdk::RGBA::new(0.0, 0.5, 0.5, 1.0));
    // The preview has drop-downs of no kind, so these are the second color, style and contrast.
    let choices = all::<gtk::DropDown>(dialog.upcast_ref());
    let [harmony, style, _] = choices.as_slice() else {
        return Err(format!("  {} drop-downs instead of three", choices.len()));
    };
    harmony.set_selected(3);
    let mut problems = String::new();
    for (selected, scheme) in [(1, "light"), (0, "dark")] {
        style.set_selected(selected);
        settle(&dialog)?;
        wait_for_paint(&dialog)?;
        let file = screenshots.map(|dir| dir.join(format!("theme-creator--{scheme}.png")));
        problems.push_str(&check_screen(&dialog, file)?);
    }
    ensure(problems.is_empty(), &problems)?;
    button(&dialog, "Cancel")?.emit_clicked();
    run_until(Duration::from_secs(5), || creator().is_none());
    ensure(
        stored("look.theme.accent").is_none() && stored("look.gtk_theme").is_none(),
        "the theme changed without Use Theme",
    )?;

    let dialog = opened()?;
    let colors = all::<gtk::ColorDialogButton>(dialog.upcast_ref());
    let main = colors.first().ok_or("  no main color")?;
    main.set_rgba(&gtk::gdk::RGBA::new(0.0, 0.5, 0.5, 1.0));
    button(&dialog, "Use Theme")?.emit_clicked();
    wait_for_model(&fixture.model)?;
    ensure(
        stored("look.gtk_theme") == Some(Value::Text("Sway-Things".to_owned())),
        "the new theme isn't on",
    )?;
    let teal = Some(Value::Color(Color::rgb(0x00, 0x80, 0x80)));
    ensure(
        stored("look.theme.accent") == teal && stored("look.theme.second") == teal,
        "the accent isn't the main color",
    )?;
    ensure(
        stored("windows.focused.child_border") == teal,
        "the windows didn't get the main color",
    )?;
    button_labeled(&content, "Undo")
        .ok_or("  no Undo after the new theme")?
        .emit_clicked();
    wait_for_model(&fixture.model)?;
    ensure(
        stored("look.theme.accent").is_none() && stored("windows.focused.child_border").is_none(),
        "Undo keeps the new theme",
    )?;

    // Without the windows, they keep their colors.
    let dialog = opened()?;
    all::<gtk::CheckButton>(dialog.upcast_ref())
        .into_iter()
        .find(|check| check.label().as_deref() == Some("Also color the window borders"))
        .ok_or("  no choice about the windows")?
        .set_active(false);
    button(&dialog, "Use Theme")?.emit_clicked();
    wait_for_model(&fixture.model)?;
    ensure(
        stored("look.theme.accent").is_some() && stored("windows.focused.child_border").is_none(),
        "the windows got the colors of a theme for the apps",
    )?;
    window.destroy();
    Ok(())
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
    // Default, Light, Dark.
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

/// The interface font shows as it is stored, in a button that opens the font dialog.
pub(crate) fn check_look_font() -> Outcome {
    let fixture = fixture(
        SWAY,
        "version = 1\n\n[look]\nfont = \"Cantarell Bold 12\"\n",
        USERS,
        true,
    )?;
    let window = open(&fixture, Page::AppsLookFeel)?;
    let font = row(&window, "look.font")?;
    let label = font
        .controls()
        .into_iter()
        .find_map(|control| control.downcast::<gtk::Button>().ok())
        .and_then(|button| button.child().and_downcast::<gtk::Label>())
        .ok_or_else(|| "  the font row has no button with a label".to_owned())?;
    ensure(
        label.text() == "Cantarell Bold 12",
        &format!("the font row shows {:?}", label.text()),
    )?;
    window.destroy();
    Ok(())
}
