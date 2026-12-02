// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Windows page: the workspaces with gaps of their own.

use super::*;

/// The checks of the Windows page's own widgets.
pub(crate) fn check_windows() -> Vec<(String, Outcome)> {
    vec![(
        "windows page: workspaces get gaps of their own and lose them".to_owned(),
        check_workspace_gaps(),
    )]
}

const WORKSPACE_GAPS_INNER: &str = "workspace.gaps.inner";
const WORKSPACE_GAPS_OUTER: &str = "workspace.gaps.outer";

/// A stored workspace has its rows; one added by name starts from the gaps of every workspace,
/// and a removed one loses both values.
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
