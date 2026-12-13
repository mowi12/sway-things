// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Windows page: the color presets, the workspaces with gaps of their own, the apps with an
//! opacity of their own.

use super::*;

/// The checks of the Windows page's own widgets.
pub(crate) fn check_windows() -> Vec<(String, Outcome)> {
    vec![
        (
            "windows page: a color preset sets every color and is undone".to_owned(),
            check_color_presets(),
        ),
        (
            "windows page: colors of one's own are a preset for the windows and the apps"
                .to_owned(),
            check_own_preset(
                std::env::var_os("SWAY_THINGS_SCREENSHOTS")
                    .map(PathBuf::from)
                    .as_deref(),
            ),
        ),
        (
            "windows page: workspaces get gaps of their own and lose them".to_owned(),
            check_workspace_gaps(),
        ),
        (
            "windows page: apps get an opacity of their own and lose it".to_owned(),
            check_app_opacity(),
        ),
        (
            "windows page: blur that shows nothing leads to the opacity".to_owned(),
            check_blur_note(),
        ),
    ]
}

const WORKSPACE_GAPS_INNER: &str = "workspace.gaps.inner";
const WORKSPACE_GAPS_OUTER: &str = "workspace.gaps.outer";

/// The row of the setting `key` of the workspace `name` in the list.
fn workspace_row(list: &gtk::Box, key: &str, name: &str) -> Result<SettingRow, String> {
    rows(list.upcast_ref())
        .into_iter()
        .find(|row| {
            row.setting().is_some_and(|setting| setting.key() == key)
                && row.device().as_deref() == Some(name)
        })
        .ok_or_else(|| format!("  no row of {key} for {name}"))
}

/// A workspace at the gaps of every workspace has no reset buttons; the reset buttons of
/// workspace 3 set its gaps to those of every workspace and keep it in the list.
fn check_workspace_reset(fixture: &Fixture, list: &gtk::Box) -> Outcome {
    for key in [WORKSPACE_GAPS_INNER, WORKSPACE_GAPS_OUTER] {
        ensure(
            workspace_row(list, key, "5: web")?.reset_button().is_none(),
            &format!("  {key} of a workspace at the gaps of every workspace has a reset button"),
        )?;
        workspace_row(list, key, "3")?
            .reset_button()
            .ok_or_else(|| format!("  no reset button of {key} of a changed workspace"))?
            .emit_clicked();
        wait_for_model(&fixture.model)?;
    }
    let state = fixture.model.state().ok_or("  no state")?;
    ensure(
        state.get(WORKSPACE_GAPS_INNER, Some("3")) == Some(&Value::Integer(8))
            && state.get(WORKSPACE_GAPS_OUTER, Some("3")) == Some(&Value::Integer(2)),
        "  the reset workspace doesn't have the gaps of every workspace",
    )?;
    for key in [WORKSPACE_GAPS_INNER, WORKSPACE_GAPS_OUTER] {
        ensure(
            workspace_row(list, key, "3")?.reset_button().is_none(),
            &format!("  {key} of the reset workspace still has a reset button"),
        )?;
    }
    Ok(())
}

/// A stored workspace has its rows; one added by name starts from the gaps of every workspace;
/// the reset buttons of a workspace set the gaps of every workspace and keep it listed; a removed
/// one loses both values.
pub(crate) fn check_workspace_gaps() -> Outcome {
    let sway = obedient_with_inputs(SWAY_1_10, "[]");
    let stored = "version = 1\n\n[windows.gaps]\ninner = 8\nouter = 2\n\n\
                  [workspace.3.gaps]\ninner = 20\nouter = 0\n";
    let fixture = live_fixture(&sway, stored)?;
    let window = open(&fixture, Page::Windows)?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let list = all::<gtk::Box>(&content)
        .into_iter()
        .find(|widget| widget.has_css_class("st-workspace-gaps"))
        .ok_or_else(|| "  no list of workspaces with gaps of their own".to_owned())?;
    let devices = |list: &gtk::Box| {
        rows(list.upcast_ref())
            .iter()
            .map(|row| {
                let key = row
                    .setting()
                    .map(sway_things_core::registry::Setting::key)
                    .unwrap_or_default();
                (key, row.device().unwrap_or_default())
            })
            .collect::<Vec<_>>()
    };
    ensure(
        devices(&list)
            == [
                (WORKSPACE_GAPS_INNER, "3".to_owned()),
                (WORKSPACE_GAPS_OUTER, "3".to_owned()),
            ],
        &format!("  the list shows {:?}", devices(&list)),
    )?;
    let entry = all::<gtk::Entry>(list.upcast_ref())
        .into_iter()
        .next()
        .ok_or_else(|| "  no field for a workspace name".to_owned())?;

    // A name sway would read as a keyword is refused.
    entry.set_text("gaps");
    entry.emit_activate();
    wait_for_model(&fixture.model)?;
    ensure(
        sway.commands().is_empty() && entry.text() == "gaps",
        &format!("  a reserved name was added: {:?}", sway.commands()),
    )?;

    entry.set_text("5: web");
    entry.emit_activate();
    wait_for_model(&fixture.model)?;
    let state = fixture.model.state().ok_or("  no state")?;
    ensure(
        state.get(WORKSPACE_GAPS_INNER, Some("5: web")) == Some(&Value::Integer(8))
            && state.get(WORKSPACE_GAPS_OUTER, Some("5: web")) == Some(&Value::Integer(2)),
        "  the added workspace doesn't start from the gaps of every workspace",
    )?;
    ensure(
        sway.commands()
            .iter()
            .any(|command| command == r#"workspace "5: web" gaps inner 8"#),
        &format!("  sway got {:?}", sway.commands()),
    )?;
    ensure(
        devices(&list).len() == 4 && entry.text().is_empty(),
        &format!("  the list shows {:?} after adding", devices(&list)),
    )?;
    check_workspace_reset(&fixture, &list)?;
    ensure(
        devices(&list).len() == 4,
        &format!("  the list shows {:?} after a reset", devices(&list)),
    )?;

    let remove = all::<gtk::Button>(list.upcast_ref())
        .into_iter()
        .find(|button| {
            button.icon_name().as_deref() == Some("window-close-symbolic")
                && button
                    .tooltip_text()
                    .is_some_and(|tip| tip.contains("every workspace"))
        })
        .ok_or_else(|| "  no remove button".to_owned())?;
    remove.emit_clicked();
    wait_for_model(&fixture.model)?;
    let state = fixture.model.state().ok_or("  no state")?;
    ensure(
        state.get(WORKSPACE_GAPS_INNER, Some("3")).is_none()
            && state.get(WORKSPACE_GAPS_OUTER, Some("3")).is_none(),
        "  the removed workspace keeps its gaps",
    )?;
    ensure(
        devices(&list)
            == [
                (WORKSPACE_GAPS_INNER, "5: web".to_owned()),
                (WORKSPACE_GAPS_OUTER, "5: web".to_owned()),
            ],
        &format!("  the list shows {:?} after removing", devices(&list)),
    )?;
    window.destroy();
    Ok(())
}

/// SwayFX 0.5, the oldest one supported.
const SWAYFX_0_5: &str = r#"{"human_readable": "swayfx version 0.5 (based on sway 1.10)", "variant": "sway", "major": 0, "minor": 5, "patch": 0,
    "sway_original_version": "1.10",
    "loaded_config_file_name": ""}"#;

const APP_OPACITY: &str = "app_rule.opacity";

/// The apps in the list of apps with an opacity of their own, in order.
fn apps(list: &gtk::Box) -> Vec<String> {
    rows(list.upcast_ref())
        .iter()
        .map(|row| row.device().unwrap_or_default())
        .collect()
}

/// The row of the app `id` in the list.
fn app_row(list: &gtk::Box, id: &str) -> Result<SettingRow, String> {
    rows(list.upcast_ref())
        .into_iter()
        .find(|row| row.device().as_deref() == Some(id))
        .ok_or_else(|| format!("  no row of {id}"))
}

/// An app at the default has no reset button; the reset button of foot, at 0.8, sets it opaque
/// and keeps it in the list.
fn check_app_reset(fixture: &Fixture, list: &gtk::Box) -> Outcome {
    ensure(
        app_row(list, "org.gnome.Nautilus")?
            .reset_button()
            .is_none(),
        "  an app at the default has a reset button",
    )?;
    app_row(list, "foot")?
        .reset_button()
        .ok_or("  no reset button of a changed app")?
        .emit_clicked();
    wait_for_model(&fixture.model)?;
    let state = fixture.model.state().ok_or("  no state")?;
    ensure(
        state.get(APP_OPACITY, Some("foot")) == Some(&Value::Decimal(1.0)),
        "  the reset app isn't opaque",
    )?;
    ensure(
        apps(list) == ["foot", "org.gnome.Nautilus"],
        &format!("  the list shows {:?} after a reset", apps(list)),
    )?;
    ensure(
        app_row(list, "foot")?.reset_button().is_none(),
        "  the reset app still has a reset button",
    )
}

/// While blur is on and nothing is see-through, a note below the switch leads to the opacity; an
/// opacity for all windows takes it away, and an app added then starts at it.
pub(crate) fn check_blur_note() -> Outcome {
    let sway = obedient_with_inputs(SWAYFX_0_5, "[]");
    let fixture = live_fixture(&sway, "version = 1\n\n[effects]\nblur = true\n")?;
    let window = open(&fixture, Page::Windows)?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let button = all::<gtk::Button>(&content)
        .into_iter()
        .find(|button| button.label().as_deref() == Some("Set Opacity…"))
        .ok_or("  no button that leads to the opacity")?;
    // Not whether it is on screen: a narrow window may show the sidebar alone.
    let note = button
        .ancestor(gtk::Box::static_type())
        .and_then(|line| line.parent())
        .filter(|note| note.has_css_class("st-notes"))
        .ok_or("  the button isn't in a note")?;
    ensure(
        note.is_visible(),
        "  the note doesn't show while all is opaque",
    )?;
    button.emit_clicked();
    fixture
        .model
        .set("windows.opacity", None, Value::Decimal(0.9));
    wait_for_model(&fixture.model)?;
    ensure(
        !note.is_visible(),
        "  the note still shows with see-through windows",
    )?;
    let entry = all::<gtk::Entry>(&content)
        .into_iter()
        .find(|entry| {
            entry
                .placeholder_text()
                .is_some_and(|text| text.contains("app_id"))
        })
        .ok_or("  no field for an app_id or class")?;
    entry.set_text("foot");
    entry.emit_activate();
    wait_for_model(&fixture.model)?;
    let state = fixture.model.state().ok_or("  no state")?;
    ensure(
        state.get(APP_OPACITY, Some("foot")) == Some(&Value::Decimal(0.9)),
        "  an added app doesn't start at the opacity of all windows",
    )?;
    window.destroy();
    Ok(())
}

/// A stored app has its row; one typed into the picker starts opaque and reaches its open
/// windows; the reset button of an app sets it opaque and keeps it listed; a removed one gets the
/// opacity of all windows again.
pub(crate) fn check_app_opacity() -> Outcome {
    let sway = obedient_with_inputs(SWAY_1_10, "[]");
    let stored = "version = 1\n\n[app_rule.foot]\nopacity = 0.8\n";
    let fixture = live_fixture(&sway, stored)?;
    let window = open(&fixture, Page::Windows)?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let list = all::<gtk::Box>(&content)
        .into_iter()
        .find(|widget| widget.has_css_class("st-app-opacity"))
        .ok_or_else(|| "  no list of apps with an opacity of their own".to_owned())?;
    ensure(
        apps(&list) == ["foot"],
        &format!("  the list shows {:?}", apps(&list)),
    )?;
    let entry = all::<gtk::Entry>(list.upcast_ref())
        .into_iter()
        .find(|entry| {
            entry
                .placeholder_text()
                .is_some_and(|text| text.contains("app_id"))
        })
        .ok_or_else(|| "  no field for an app_id or class".to_owned())?;

    // A backslash can't be part of a rule's criteria.
    entry.set_text("a\\b");
    entry.emit_activate();
    wait_for_model(&fixture.model)?;
    ensure(
        sway.commands().is_empty(),
        &format!("  an invalid app was added: {:?}", sway.commands()),
    )?;

    entry.set_text("org.gnome.Nautilus");
    entry.emit_activate();
    wait_for_model(&fixture.model)?;
    let state = fixture.model.state().ok_or("  no state")?;
    ensure(
        state.get(APP_OPACITY, Some("org.gnome.Nautilus")) == Some(&Value::Decimal(1.0)),
        "  the added app doesn't start opaque",
    )?;
    ensure(
        sway.commands()
            .iter()
            .any(|command| command == r#"[app_id="^org\x{2e}gnome\x{2e}Nautilus\z"] opacity 1"#),
        &format!("  sway got {:?}", sway.commands()),
    )?;
    ensure(
        apps(&list) == ["foot", "org.gnome.Nautilus"],
        &format!("  the list shows {:?} after adding", apps(&list)),
    )?;
    check_app_reset(&fixture, &list)?;
    let before = sway.commands().len();

    let remove = all::<gtk::Button>(list.upcast_ref())
        .into_iter()
        .find(|button| {
            button.icon_name().as_deref() == Some("window-close-symbolic")
                && button
                    .tooltip_text()
                    .is_some_and(|tip| tip.contains("opacity of all windows"))
        })
        .ok_or_else(|| "  no remove button".to_owned())?;
    remove.emit_clicked();
    wait_for_model(&fixture.model)?;
    let state = fixture.model.state().ok_or("  no state")?;
    ensure(
        state.get(APP_OPACITY, Some("foot")).is_none(),
        "  the removed app keeps its opacity",
    )?;
    ensure(
        sway.commands()[before..]
            .iter()
            .any(|command| command == r#"[app_id="^foot\z"] opacity 1"#),
        &format!(
            "  the removed app's windows stay see-through: {:?}",
            sway.commands()
        ),
    )?;
    ensure(
        apps(&list) == ["org.gnome.Nautilus"],
        &format!("  the list shows {:?} after removing", apps(&list)),
    )?;
    window.destroy();
    Ok(())
}

const FOCUSED_CHILD_BORDER: &str = "windows.focused.child_border";
const TAB_TITLE_TEXT: &str = "windows.focused_tab_title.text";

/// Whether the preset button whose tooltip names `home` is the one in use.
fn preset_checked(presets: &gtk::Box, home: &str) -> Result<bool, String> {
    all::<gtk::Button>(presets.upcast_ref())
        .into_iter()
        .find(|button| button.tooltip_text().is_some_and(|tip| tip.contains(home)))
        .map(|button| button.has_css_class("st-current"))
        .ok_or_else(|| format!("  no preset of {home}"))
}

/// A preset sets every color of the windows and is marked in use; a single color changed
/// afterwards unmarks it; _Undo_ puts the colors from before it back.
pub(crate) fn check_color_presets() -> Outcome {
    let sway = obedient_with_inputs(SWAY_1_10, "[]");
    let fixture = live_fixture(&sway, "version = 1\n")?;
    let window = open(&fixture, Page::Windows)?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let presets = all::<gtk::Box>(&content)
        .into_iter()
        .find(|widget| widget.has_css_class("st-window-presets"))
        .ok_or_else(|| "  no color presets".to_owned())?;
    ensure(
        !preset_checked(&presets, "nordtheme")?,
        "  a preset is in use with sway's colors",
    )?;
    all::<gtk::Button>(presets.upcast_ref())
        .into_iter()
        .find(|button| {
            button
                .tooltip_text()
                .is_some_and(|tip| tip.contains("nordtheme"))
        })
        .ok_or("  no Nord preset")?
        .emit_clicked();
    wait_for_model(&fixture.model)?;
    let state = fixture.model.state().ok_or("  no state")?;
    let nord = sway_things_core::command::Color::rgb(0x88, 0xc0, 0xd0);
    ensure(
        state.get(FOCUSED_CHILD_BORDER, None) == Some(&Value::Color(nord)),
        "  the preset didn't set the focused border",
    )?;
    ensure(
        state.get(TAB_TITLE_TEXT, None).is_some(),
        "  the preset didn't set the focused tab title",
    )?;
    ensure(
        preset_checked(&presets, "nordtheme")?,
        "  the applied preset isn't marked in use",
    )?;
    ensure(
        sway.commands()
            .iter()
            .any(|command| command.starts_with("client.focused ") && command.contains("#88c0d0")),
        &format!("  sway got {:?}", sway.commands()),
    )?;

    fixture.model.set(
        TAB_TITLE_TEXT,
        None,
        Value::Color(sway_things_core::command::Color::rgb(0, 0, 0)),
    );
    wait_for_model(&fixture.model)?;
    ensure(
        !preset_checked(&presets, "nordtheme")?,
        "  a preset stays in use after one color changed",
    )?;
    fixture.model.set(
        TAB_TITLE_TEXT,
        None,
        Value::Color(sway_things_core::command::Color::rgb(0xec, 0xef, 0xf4)),
    );
    wait_for_model(&fixture.model)?;

    all::<gtk::Button>(presets.upcast_ref())
        .into_iter()
        .find(|button| button.label().as_deref() == Some("Undo"))
        .ok_or("  no Undo")?
        .emit_clicked();
    wait_for_model(&fixture.model)?;
    let state = fixture.model.state().ok_or("  no state")?;
    ensure(
        state.get(FOCUSED_CHILD_BORDER, None).is_none()
            && state.get(TAB_TITLE_TEXT, None).is_none(),
        "  Undo didn't put the colors from before back",
    )?;
    window.destroy();
    Ok(())
}

/// _Create Your Own…_ colors the windows and the apps. The colors stay as the first preset, and a
/// click on it brings them back after another one. Saves the page to `screenshots`.
pub(crate) fn check_own_preset(screenshots: Option<&Path>) -> Outcome {
    let sway = obedient_with_inputs(SWAY_1_10, "[]");
    let fixture = live_fixture(&sway, "version = 1\n")?;
    let window = open(&fixture, Page::Windows)?;
    let content = window.content().ok_or("  no content pane")?;
    let own = || {
        all::<gtk::Button>(&content)
            .into_iter()
            .find(|button| button.has_css_class("st-own-preset"))
            .ok_or("  no button for the own colors")
    };
    let border = || {
        fixture
            .model
            .state()
            .and_then(|state| state.get(FOCUSED_CHILD_BORDER, None).cloned())
    };
    // Whether its place in the grid shows: in a narrow window, the whole page may be hidden.
    let shown = || own().map(|button| button.parent().is_some_and(|place| place.is_visible()));
    ensure(!shown()?, "  own colors before any were made")?;
    button_labeled(&content, "Create Your Own…")
        .ok_or("  no button to create colors")?
        .emit_clicked();
    run_until(Duration::from_secs(5), || super::look::creator().is_some());
    let dialog = super::look::creator().ok_or("  no dialog to create colors")?;
    let colors = all::<gtk::ColorDialogButton>(dialog.upcast_ref());
    let main = colors.first().ok_or("  no main color")?;
    main.set_rgba(&gtk::gdk::RGBA::new(0.0, 0.5, 0.5, 1.0));
    button_labeled(dialog.upcast_ref(), "Use Theme")
        .ok_or("  no Use Theme")?
        .emit_clicked();
    wait_for_model(&fixture.model)?;
    let teal = Some(Value::Color(sway_things_core::command::Color::rgb(
        0x00, 0x80, 0x80,
    )));
    let state = fixture.model.state().ok_or("  no state")?;
    ensure(
        border() == teal && state.get("look.theme.accent", None).cloned() == teal,
        "  the windows and the apps don't have the new color",
    )?;
    settle(&window)?;
    wait_for_paint(&window)?;
    ensure(shown()?, "  the own colors aren't a preset")?;
    ensure(
        own()?.has_css_class("st-current"),
        "  the own colors aren't in use",
    )?;
    let file = screenshots.map(|dir| dir.join("windows--own-preset.png"));
    let problems = check_screen(&window, file)?;
    ensure(problems.is_empty(), &problems)?;

    all::<gtk::Button>(&content)
        .into_iter()
        .find(|button| {
            button
                .tooltip_text()
                .is_some_and(|tip| tip.contains("nordtheme"))
        })
        .ok_or("  no Nord preset")?
        .emit_clicked();
    wait_for_model(&fixture.model)?;
    ensure(
        border() != teal && !own()?.has_css_class("st-current"),
        "  the own colors stay in use after Nord",
    )?;
    own()?.emit_clicked();
    wait_for_model(&fixture.model)?;
    ensure(
        border() == teal && own()?.has_css_class("st-current"),
        "  a click on the own colors doesn't bring them back",
    )?;
    window.destroy();
    Ok(())
}
