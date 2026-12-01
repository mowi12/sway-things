// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Brightness section with a keyboard light of a fake sysfs and logind's stand-in.

use sway_things_core::brightness::stand_in::StandIn as LogindStandIn;

use super::*;

pub(crate) fn check_brightness() -> Vec<(String, Outcome)> {
    vec![(
        "brightness: a keyboard light in auto mode, then a step chosen".to_owned(),
        check_keyboard_auto(),
    )]
}

/// The labels of the keyboard light's buttons that show, and the active one.
fn steps(panel: &gtk::Widget) -> (Vec<String>, Option<String>) {
    let buttons: Vec<gtk::ToggleButton> = all::<gtk::ToggleButton>(panel)
        .into_iter()
        .filter(WidgetExt::is_visible)
        .collect();
    let labels = buttons
        .iter()
        .filter_map(|button| button.label().map(|label| label.to_string()))
        .collect();
    let active = buttons
        .iter()
        .find(|button| button.is_active())
        .and_then(|button| button.label().map(|label| label.to_string()));
    (labels, active)
}

/// A keyboard light that reads 3 of 2, as `thinkpad_acpi` in auto mode: _Auto_ shows after _Off_,
/// active, not clickable and with its hint. Choosing a step sends it to logind, and once the
/// light reads that step, _Auto_ hides again.
fn check_keyboard_auto() -> Outcome {
    let root = tempfile::tempdir().map_err(|error| format!("  {error}"))?;
    let dir = root.path().join("leds").join("tpacpi::kbd_backlight");
    let write = |value: u32| -> Outcome {
        std::fs::create_dir_all(&dir).map_err(|error| format!("  {error}"))?;
        std::fs::write(dir.join("brightness"), format!("{value}\n"))
            .map_err(|error| format!("  {error}"))?;
        std::fs::write(dir.join("max_brightness"), "2\n").map_err(|error| format!("  {error}"))
    };
    write(3)?;
    let stand_in = async_io::block_on(LogindStandIn::start())
        .map_err(|error| format!("  logind's stand-in: {error}"))?;
    let panel = sway_things_gui::widgets::brightness_panel(
        root.path().to_path_buf(),
        Some(stand_in.logind()),
    );
    let window = gtk::Window::new();
    window.set_default_size(720, 400);
    window.set_child(Some(&scrolled(&panel)));
    window.present();
    settle(&window)?;
    let auto_shown =
        || steps(&panel) == (strings(&["Off", "Auto", "1", "2"]), Some("Auto".to_owned()));
    ensure(
        run_until(Duration::from_secs(5), auto_shown),
        &format!("the steps in auto mode: {:?}", steps(&panel)),
    )?;
    let buttons = all::<gtk::ToggleButton>(&panel);
    let label_of = |button: &gtk::ToggleButton| button.label().map(|label| label.to_string());
    let auto = buttons
        .iter()
        .find(|button| label_of(button).as_deref() == Some("Auto"))
        .ok_or("  no Auto button")?;
    ensure(!auto.is_sensitive(), "Auto can be clicked")?;
    ensure(
        auto.tooltip_text()
            .is_some_and(|tooltip| tooltip.contains("Fn+Space")),
        &format!("Auto's tooltip: {:?}", auto.tooltip_text()),
    )?;
    shoot(&window, "brightness-keyboard-auto")?;
    let one = buttons
        .iter()
        .find(|button| label_of(button).as_deref() == Some("1"))
        .ok_or("  no step 1")?;
    one.set_active(true);
    ensure(
        run_until(Duration::from_secs(5), || {
            stand_in.calls() == [("leds".into(), "tpacpi::kbd_backlight".into(), 1)]
        }),
        &format!("logind was asked: {:?}", stand_in.calls()),
    )?;
    write(1)?;
    ensure(
        run_until(Duration::from_secs(6), || {
            steps(&panel) == (strings(&["Off", "1", "2"]), Some("1".to_owned()))
        }),
        &format!("the steps after choosing one: {:?}", steps(&panel)),
    )?;
    window.destroy();
    Ok(())
}
