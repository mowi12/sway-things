// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The indicators of a row, the resets and the accent.

use super::*;
/// The checks of the indicators of the rows and of the page reset.
pub(crate) fn check_indicators() -> Vec<(String, Outcome)> {
    vec![
        (
            "indicators: reset and this machine only".to_owned(),
            check_reset_and_machine(),
        ),
        (
            "indicators: conflicts with the user's config".to_owned(),
            check_conflicts(),
        ),
        (
            "indicators: a risky reset goes through the safety net".to_owned(),
            check_risky_reset(),
        ),
        (
            "indicators: a device's own value is reset".to_owned(),
            check_device_reset(),
        ),
        (
            "indicators: a reset goes back to the user's config".to_owned(),
            check_reset_to_config(),
        ),
        ("indicators: reset a page".to_owned(), check_page_reset()),
    ]
}

pub(crate) const TOUCHPAD_ACCEL: &str = "input.touchpad.pointer_accel";

/// The setting `key`.
pub(crate) fn setting(key: &str) -> Result<&'static sway_things_core::registry::Setting, String> {
    Registry::builtin()
        .get(key)
        .ok_or_else(|| format!("  no setting {key}"))
}

/// A stored value has a reset button and a "This machine only" toggle; the toggle moves it to
/// the host overlay, the reset removes it. A value that isn't stored has neither.
pub(crate) fn check_reset_and_machine() -> Outcome {
    let fixture = fixture(SWAYFX, STORED, USERS, true)?;
    let window = open(&fixture, Page::MouseTouchpad)?;
    let accel = row(&window, TOUCHPAD_ACCEL)?;
    let tap = row(&window, "input.touchpad.tap")?;
    ensure(
        tap.reset_button().is_none() && tap.machine_toggle().is_none(),
        "a value that isn't stored has indicators",
    )?;
    let machine = accel
        .machine_toggle()
        .ok_or_else(|| "  the stored speed has no machine toggle".to_owned())?;
    ensure(
        !machine.is_active(),
        "a shared value is for this machine only",
    )?;
    machine.set_active(true);
    wait_for_model(&fixture.model)?;
    ensure(
        fixture.model.stored_in(setting(TOUCHPAD_ACCEL)?, None) == Some(Layer::Host),
        "the value didn't move to the host overlay",
    )?;
    let reset = accel
        .reset_button()
        .ok_or_else(|| "  the stored speed has no reset button".to_owned())?;
    reset.emit_clicked();
    wait_for_model(&fixture.model)?;
    ensure(
        fixture
            .model
            .stored_in(setting(TOUCHPAD_ACCEL)?, None)
            .is_none(),
        "the reset value is still stored",
    )?;
    ensure(
        accel.reset_button().is_none() && accel.machine_toggle().is_none(),
        "the reset row still has its indicators",
    )?;
    window.destroy();
    Ok(())
}

/// A line of the user's config before the include line is overridden, one after it wins; both
/// show a badge and the ⋮ menu with the line. Letting the config win removes the stored value.
pub(crate) fn check_conflicts() -> Outcome {
    let fixture = fixture(SWAYFX, STORED, USERS, true)?;
    let before = format!(
        "input type:touchpad pointer_accel 0.1\n{}",
        fixture.include_line()
    );
    fixture.model.set_status(fixture.status_of(&before));
    let window = open(&fixture, Page::MouseTouchpad)?;
    let accel = row(&window, TOUCHPAD_ACCEL)?;
    ensure(
        accel.badges() == ["Overridden"],
        &format!("  a line before the include shows {:?}", accel.badges()),
    )?;
    let (title, place, line) = accel
        .conflict_details()
        .ok_or_else(|| "  no ⋮ menu for the overridden line".to_owned())?;
    ensure(
        title == "Overridden in your config"
            && place.ends_with("config:1")
            && line == "input type:touchpad pointer_accel 0.1",
        &format!("  the menu shows {title:?}, {place:?}, {line:?}"),
    )?;
    ensure(
        row(&window, "input.touchpad.tap")?
            .conflict_button()
            .is_none(),
        "a row without a conflict has a ⋮ menu",
    )?;

    let after = format!(
        "{}input type:touchpad pointer_accel 0.5\n",
        fixture.include_line()
    );
    fixture.model.set_status(fixture.status_of(&after));
    settle(&window)?;
    ensure(
        accel.badges() == ["Your config wins"],
        &format!("  a line after the include shows {:?}", accel.badges()),
    )?;
    accel.let_config_win();
    wait_for_model(&fixture.model)?;
    let view = fixture
        .model
        .view(setting(TOUCHPAD_ACCEL)?, None)
        .ok_or_else(|| "  no settings".to_owned())?;
    ensure(
        view.value == Value::Decimal(0.5) && matches!(view.source, Source::Config { .. }),
        &format!("  after letting the config win: {view:?}"),
    )?;
    ensure(
        accel.badges().is_empty() && accel.conflict_button().is_none(),
        "the row still shows the conflict",
    )?;
    window.destroy();
    Ok(())
}

/// Resetting a risky value tries it with the safety net, and removes it on Keep.
pub(crate) fn check_risky_reset() -> Outcome {
    let sway = laptop();
    let stored = "version = 1\n\n[input.pointer]\nevents = false\n";
    let fixture = live_fixture(&sway, stored)?;
    let window = open(&fixture, Page::MouseTouchpad)?;
    let enabled = row(&window, POINTER_EVENTS)?;
    let reset = enabled
        .reset_button()
        .ok_or_else(|| "  the stored value has no reset button".to_owned())?;
    reset.emit_clicked();
    wait_for_model(&fixture.model)?;
    let banner = window.safety_banner().unwrap_or_default();
    ensure(
        banner.starts_with("Keep the change to Mouse › Enabled?"),
        &format!("  the banner says {banner:?}"),
    )?;
    ensure(
        sway.commands()
            .last()
            .is_some_and(|command| command.ends_with("events enabled")),
        "the default wasn't tried",
    )?;
    window.keep_button().emit_clicked();
    wait_for_model(&fixture.model)?;
    ensure(
        fixture
            .model
            .stored_in(setting(POINTER_EVENTS)?, None)
            .is_none(),
        "the kept reset left the value stored",
    )?;
    window.destroy();
    Ok(())
}

/// The reset of a device's own value goes back to the value of all mice.
pub(crate) fn check_device_reset() -> Outcome {
    let sway = laptop();
    let stored =
        format!("version = 1\n\n[device.\"{MOUSE_ID}\".input.pointer]\npointer_accel = 0.5\n");
    let fixture = live_fixture(&sway, &stored)?;
    let window = open(&fixture, Page::MouseTouchpad)?;
    selector(&window, InputType::Pointer)?.select_device(Some(MOUSE_ID));
    settle(&window)?;
    let accel = row(&window, "input.pointer.pointer_accel")?;
    let reset = accel
        .reset_button()
        .ok_or_else(|| "  the mouse's own value has no reset button".to_owned())?;
    ensure(
        reset.tooltip_text().as_deref() == Some("Use the value of all mice"),
        &format!("  the reset button says {:?}", reset.tooltip_text()),
    )?;
    reset.emit_clicked();
    wait_for_model(&fixture.model)?;
    ensure(
        accel.note().as_deref() == Some("Same as all mice"),
        &format!("  after the reset the row says {:?}", accel.note()),
    )?;
    window.destroy();
    Ok(())
}

/// The reset of a value the user's config also sets (`gaps inner 6` in [`USERS`]) says so, and
/// goes back to the config's value and sends it to every workspace, where sway's default would
/// leave them without gaps; a value the config doesn't set is reset to the default.
pub(crate) fn check_reset_to_config() -> Outcome {
    let sway = laptop();
    let stored = "version = 1\n\n[windows]\nsmart_gaps = \"on\"\n\n[windows.gaps]\ninner = 12\n";
    let fixture = live_fixture(&sway, stored)?;
    let window = open(&fixture, Page::Windows)?;
    let smart = row(&window, "windows.smart_gaps")?
        .reset_button()
        .ok_or_else(|| "  the stored smart gaps have no reset button".to_owned())?;
    ensure(
        smart.tooltip_text().as_deref() == Some("Reset to default"),
        &format!(
            "  without a line of the user's it says {:?}",
            smart.tooltip_text()
        ),
    )?;
    let gaps = row(&window, "windows.gaps.inner")?;
    let reset = gaps
        .reset_button()
        .ok_or_else(|| "  the stored gaps have no reset button".to_owned())?;
    ensure(
        reset.tooltip_text().as_deref() == Some("Use your config's value"),
        &format!("  the reset button says {:?}", reset.tooltip_text()),
    )?;
    reset.emit_clicked();
    wait_for_model(&fixture.model)?;
    ensure(
        sway.commands()
            .iter()
            .any(|command| command == "gaps inner all set 6"),
        &format!("  the config's gaps weren't sent: {:?}", sway.commands()),
    )?;
    let view = fixture
        .model
        .view(setting("windows.gaps.inner")?, None)
        .ok_or_else(|| "  no settings".to_owned())?;
    ensure(
        view.value == Value::Integer(6) && matches!(view.source, Source::Config { .. }),
        &format!("  after the reset: {view:?}"),
    )?;
    window.destroy();
    Ok(())
}

/// A page reset removes every stored value of the page but those that can lock the user out.
pub(crate) fn check_page_reset() -> Outcome {
    let stored = "version = 1\n\n[input.pointer]\nevents = false\n\n\
                  [input.touchpad]\npointer_accel = 0.3\ntap = true\n";
    let fixture = fixture(SWAYFX, stored, USERS, true)?;
    let window = open(&fixture, Page::MouseTouchpad)?;
    let plan = fixture.model.page_reset(Page::MouseTouchpad);
    let removed = plan.removed.len();
    let kept: Vec<&str> = plan.kept.iter().map(|setting| setting.key()).collect();
    ensure(
        removed == 2 && kept == [POINTER_EVENTS],
        &format!("  the page reset removes {removed} and keeps {kept:?}"),
    )?;
    let content = window
        .content()
        .and_downcast::<PageView>()
        .ok_or_else(|| "  the page isn't a page view".to_owned())?;
    let button = content
        .reset_button()
        .ok_or_else(|| "  no Reset page button".to_owned())?;
    ensure(button.is_sensitive(), "Reset page can't be pressed")?;
    button.emit_clicked();
    wait_for_model(&fixture.model)?;
    let note = open_note(content.upcast_ref()).ok_or("  no note after the page reset")?;
    ensure(
        note.text()
            == "2 settings of this page were reset\nMouse \u{203a} Enabled can lock you out and \
                keeps its value. Reset it from its row.",
        &format!("  the note says {:?}", note.text()),
    )?;
    ensure(
        fixture
            .model
            .page_reset(Page::MouseTouchpad)
            .removed
            .is_empty(),
        "values are left after the page reset",
    )?;
    ensure(
        fixture
            .model
            .stored_in(setting(POINTER_EVENTS)?, None)
            .is_some(),
        "the page reset removed a risky value",
    )?;
    ensure(
        !button.is_sensitive(),
        "Reset page can be pressed with only risky values left",
    )?;
    button_in(note.upcast_ref(), "Undo")
        .ok_or("  no Undo")?
        .emit_clicked();
    wait_for_model(&fixture.model)?;
    ensure(
        fixture.model.page_reset(Page::MouseTouchpad).removed.len() == 2 && !note.open(),
        "Undo didn't take the page reset back",
    )?;
    window.destroy();
    Ok(())
}

/// The Mouse & Touchpad page with stored values, both kinds of conflict and the machine toggle,
/// checked like the pages.
pub(crate) fn check_indicators_screen(screenshots: Option<&Path>, scheme: &str) -> Outcome {
    let stored = STORED.replace("pointer_accel = 0.3\n", "pointer_accel = 0.3\ntap = true\n");
    let fixture = fixture(SWAYFX, &format!("{stored}{DIRECTIVES}"), USERS, true)?;
    let after = format!(
        "input type:touchpad tap disabled\n{}input type:touchpad pointer_accel 0.5\n",
        fixture.include_line()
    );
    fixture.model.set_status(fixture.status_of(&after));
    let window = Window::with_model(&fixture.model);
    window.present();
    let directory = screenshots.map(|dir| dir.join("indicators"));
    let outcome = check_page(&window, Page::MouseTouchpad, directory.as_deref(), scheme);
    window.destroy();
    outcome
}

/// The accent is the stored focus color, follows a change of it, and gives way to the app's own
/// with the preference. A dialog has the look as well.
pub(crate) fn check_accent() -> Outcome {
    let fixture = fixture(SWAYFX, STORED, USERS, true)?;
    let window = open(&fixture, Page::About)?;
    let accent = || theme::shown().map(|wishes| wishes.accent.to_string());
    let is = |expected: &str, when: &str| {
        let found = accent();
        ensure(
            found.as_deref() == Some(expected),
            &format!("{when}: the accent is {found:?}, not {expected}"),
        )
    };
    is("#3b6e4f", "with a stored focus color")?;
    fixture.model.set(
        "windows.focused.child_border",
        None,
        Value::Color(sway_things_core::command::Color::rgb(0xe0, 0x1b, 0x24)),
    );
    wait_for_model(&fixture.model)?;
    is("#e01b24", "after a change of the focus color")?;
    fixture
        .model
        .set("app.accent_source", None, Value::Choice("theme".to_owned()));
    wait_for_model(&fixture.model)?;
    is(
        &sway_things_ui::tokens::OWN_ACCENT.to_string(),
        "with the app's own chosen",
    )?;
    let dialog = gtk::Window::new();
    ensure(
        dialog.has_css_class(sway_things_ui::style::ROOT),
        "a new window doesn't have the look",
    )?;
    dialog.destroy();
    window.destroy();
    Ok(())
}

/// The look follows what GTK knows of the desktop's preferences.
pub(crate) fn check_wishes() -> Outcome {
    let fixture = fixture(SWAYFX, STORED, USERS, true)?;
    let window = open(&fixture, Page::About)?;
    let settings = gtk::Settings::default().ok_or("  no GTK settings")?;
    let wishes = || theme::shown().map(|wishes| (wishes.dark, wishes.high_contrast));
    for dark in [true, false] {
        set_dark(&settings, dark);
        ensure(
            wishes() == Some((dark, false)),
            &format!("dark is {dark}, but the look is made for {:?}", wishes()),
        )?;
    }
    // Before 4.20 GTK doesn't know it, and the portal is asked.
    let more = settings
        .find_property("gtk-interface-contrast")
        .and_then(|property| {
            let class = glib::EnumClass::with_type(property.value_type())?;
            Some((
                class.to_value_by_nick("more")?,
                class.to_value_by_nick("no-preference")?,
            ))
        });
    if let Some((more, usual)) = more {
        settings.set_property_from_value("gtk-interface-contrast", &more);
        let high = wishes();
        settings.set_property_from_value("gtk-interface-contrast", &usual);
        ensure(high == Some((false, true)), "more contrast isn't followed")?;
        ensure(wishes() == Some((false, false)), "more contrast stays")?;
    }
    window.destroy();
    Ok(())
}

/// Rules of the user's own for everything, as some have them in their `gtk.css`, change no color,
/// background or border of the app.
pub(crate) fn check_users_css() -> Outcome {
    let fixture = fixture(SWAYFX, STORED, USERS, true)?;
    let window = open(&fixture, Page::MouseTouchpad)?;
    // No cursor that blinks.
    gtk::prelude::GtkWindowExt::set_focus(&window, None::<&gtk::Widget>);
    let display = gtk::gdk::Display::default().ok_or("  no display")?;
    let drawn = || -> Result<glib::Bytes, String> {
        settle(&window)?;
        wait_for_paint(&window)?;
        let node = render_drawn(&window)?;
        let renderer = window.renderer().ok_or("  no renderer")?;
        Ok(renderer.render_texture(&node, None).save_to_png_bytes())
    };
    let before = drawn()?;
    let users = gtk::CssProvider::new();
    users.load_from_string(
        "* { background-color: #004400; color: #ff0000; }
         label, box, row, list, button, entry { background: #0000ff; border: 3px solid #ff0000; }
         @define-color theme_bg_color #ff00ff;",
    );
    gtk::style_context_add_provider_for_display(
        &display,
        &users,
        gtk::STYLE_PROVIDER_PRIORITY_USER,
    );
    let after = drawn();
    gtk::style_context_remove_provider_for_display(&display, &users);
    ensure(after? == before, "the window looks different with it")?;
    window.destroy();
    Ok(())
}
