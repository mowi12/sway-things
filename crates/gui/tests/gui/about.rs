// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! About & Maintenance: the system details and the project's links.

use super::*;
/// The texts About & Maintenance shows besides the versions: the labels of its rows and the
/// project's links.
pub(crate) const ABOUT_TEXTS: [&str; 7] = [
    "Sway Things",
    "Compositor",
    "Distribution",
    "Graphics",
    "Website",
    "Source Code (GitHub)",
    "Report a Bug",
];

/// The labels the System Details dialog shows besides the values: its groups (upper case, as
/// headings), the rows of what doesn't run in tests (no bus, no sound server, no session) and the
/// tools.
const DETAILS_TEXTS: [&str; 18] = [
    "SOFTWARE",
    "SERVICES",
    "HARDWARE",
    "TOOLS",
    "GTK",
    "Kernel",
    "NetworkManager",
    "Not running",
    "Sound server",
    "Displays",
    "No sway session",
    "nm-connection-editor",
    "blueman-manager",
    "pwvucontrol",
    "grim",
    "wl-copy",
    "wf-recorder",
    "Records the screen",
];

/// About & Maintenance starts with four rows, _System Details…_ and the project's links; the
/// dialog shows every line by group and copies them.
pub(crate) fn check_about() -> Outcome {
    let fixture = fixture(SWAYFX, STORED, USERS, true)?;
    let window = open(&fixture, Page::About)?;
    let content = window
        .content()
        .ok_or_else(|| "  About & Maintenance has no content".to_owned())?;
    let dynamic = [env!("CARGO_PKG_VERSION").to_owned(), SWAYFX.to_string()];
    let labels = |widget: &gtk::Widget| -> Vec<String> {
        all::<gtk::Label>(widget)
            .iter()
            .map(|label| label.label().to_string())
            .collect()
    };
    ensure(
        run_until(Duration::from_secs(5), || {
            labels(&content).contains(&SWAYFX.to_string())
        }),
        "  the rows weren't read within 5 s",
    )?;
    let texts = labels(&content);
    for expected in ABOUT_TEXTS
        .iter()
        .copied()
        .chain(dynamic.iter().map(String::as_str))
    {
        ensure(
            texts.iter().any(|text| text == expected),
            &format!("  no {expected:?} among {texts:?}"),
        )?;
    }
    for hidden in ["GTK", "Kernel", "nm-connection-editor"] {
        ensure(
            !texts.iter().any(|text| text == hidden),
            &format!("  {hidden:?} is on the page, not only in the dialog"),
        )?;
    }
    let links: Vec<String> = all::<gtk::Button>(&content)
        .iter()
        .filter_map(|button| button.tooltip_text().map(|text| text.to_string()))
        .collect();
    let theme = gtk::IconTheme::for_display(&WidgetExt::display(&window));
    for icon in [
        sway_things_gui::icons::WEBSITE,
        sway_things_gui::icons::SOURCE_CODE,
        sway_things_gui::icons::BUG,
    ] {
        ensure(
            theme.has_icon(icon),
            &format!("  the icon theme has no {icon}"),
        )?;
    }
    let repository = env!("CARGO_PKG_REPOSITORY");
    for uri in [
        env!("CARGO_PKG_HOMEPAGE").to_owned(),
        repository.to_owned(),
        format!("{repository}/issues"),
    ] {
        ensure(
            links.contains(&uri),
            &format!("  no link to {uri} among {links:?}"),
        )?;
    }
    window.destroy();
    Ok(())
}

/// _System Details…_ opens a modal dialog with every line by group, and its header bar copies
/// them.
pub(crate) fn check_system_details() -> Outcome {
    let fixture = fixture(SWAYFX, STORED, USERS, true)?;
    let window = open(&fixture, Page::About)?;
    let content = window
        .content()
        .ok_or_else(|| "  About & Maintenance has no content".to_owned())?;
    let labels = |widget: &gtk::Widget| -> Vec<String> {
        all::<gtk::Label>(widget)
            .iter()
            .map(|label| label.label().to_string())
            .collect()
    };
    let more = button_labeled(&content, "System Details…")
        .ok_or_else(|| "  no System Details… button".to_owned())?;
    let before: Vec<gtk::Window> = gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Window>().ok())
        .collect();
    more.emit_clicked();
    let mut dialog = None;
    run_until(Duration::from_secs(5), || {
        dialog = gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|widget| widget.downcast::<gtk::Window>().ok())
            .find(|window| !before.contains(window) && window.is_visible());
        dialog.is_some()
    });
    let dialog = dialog.ok_or_else(|| "  System Details… opened no dialog".to_owned())?;
    ensure(dialog.is_modal(), "  the System Details dialog isn't modal")?;
    let titlebar = dialog
        .titlebar()
        .ok_or_else(|| "  the dialog has no header bar".to_owned())?;
    let copy = button_labeled(&titlebar, "Copy System Details")
        .ok_or_else(|| "  no Copy System Details in the dialog's header bar".to_owned())?;
    ensure(
        run_until(Duration::from_secs(5), || copy.is_sensitive()),
        "  the system details weren't read within 5 s",
    )?;
    let body = dialog
        .child()
        .ok_or_else(|| "  the dialog has no content".to_owned())?;
    let texts = labels(&body);
    for expected in DETAILS_TEXTS {
        ensure(
            texts.iter().any(|text| text == expected),
            &format!("  no {expected:?} in the dialog among {texts:?}"),
        )?;
    }
    copy.emit_clicked();
    let copied = std::rc::Rc::new(std::cell::RefCell::new(None));
    copy.clipboard()
        .read_text_async(gtk::gio::Cancellable::NONE, {
            let copied = copied.clone();
            move |text| {
                copied.replace(Some(text.ok().flatten().map(|text| text.to_string())));
            }
        });
    run_until(Duration::from_secs(5), || copied.borrow().is_some());
    ensure(
        copy.label().as_deref() == Some("Copied"),
        &format!("  after a click the button says {:?}", copy.label()),
    )?;
    let copied = copied.borrow().clone().flatten().unwrap_or_default();
    let start = format!(
        "Software\n  Sway Things: {}\n  Compositor: {SWAYFX}\n  GTK: ",
        env!("CARGO_PKG_VERSION")
    );
    ensure(
        copied.starts_with(&start)
            && copied.contains("\nServices\n  NetworkManager: not running\n  Sound server: not running\n")
            && copied.contains("\nHardware\n  Graphics: ")
            && copied.contains("\n  Displays: no sway session\n  Input devices: no sway session\nTools\n  nm-connection-editor: "),
        &format!("  Copy System Details copied {copied:?}"),
    )?;
    dialog.close();
    window.destroy();
    Ok(())
}

/// The Checkup runs when About & Maintenance shows: a generated file that is missing gets
/// _Regenerate_, which writes it and checks again; the ok findings wait behind _Show all checks_,
/// and _Copy Report_ copies what `sway-things doctor` prints.
pub(crate) fn check_checkup() -> Outcome {
    let writable = fixture(SWAYFX, STORED, USERS, true)?;
    let window = open(&writable, Page::About)?;
    let content = window
        .content()
        .ok_or_else(|| "  About & Maintenance has no content".to_owned())?;
    let copy = button_labeled(&content, "Copy Report")
        .ok_or_else(|| "  no Copy Report button".to_owned())?;
    ensure(
        run_until(Duration::from_secs(10), || copy.is_sensitive()),
        "  the checkup didn't finish within 10 s",
    )?;
    ensure(
        button_labeled(&content, "Check Again").is_some_and(|again| again.is_sensitive()),
        "  Check Again can't be pressed after the checkup",
    )?;
    ensure(
        !all::<gtk::Expander>(&content).is_empty(),
        "  the ok findings have no Show all checks",
    )?;
    // The fixture never saves, so the generated files are missing.
    let regenerate = button_labeled(&content, "Regenerate")
        .ok_or_else(|| "  a missing generated file has no Regenerate".to_owned())?;
    ensure(regenerate.is_sensitive(), "  Regenerate can't be pressed")?;
    regenerate.emit_clicked();
    ensure(
        run_until(Duration::from_secs(10), || {
            copy.is_sensitive() && button_labeled(&content, "Regenerate").is_none()
        }),
        "  Regenerate didn't write the files, or the checkup didn't run again",
    )?;
    ensure(
        writable.locations.path(ConfigFile::ALL[0]).exists(),
        "  Regenerate wrote no generated file",
    )?;
    copy.emit_clicked();
    let copied = std::rc::Rc::new(std::cell::RefCell::new(None));
    copy.clipboard()
        .read_text_async(gtk::gio::Cancellable::NONE, {
            let copied = copied.clone();
            move |text| {
                copied.replace(Some(text.ok().flatten().map(|text| text.to_string())));
            }
        });
    run_until(Duration::from_secs(5), || copied.borrow().is_some());
    let copied = copied.borrow().clone().flatten().unwrap_or_default();
    ensure(
        copied.starts_with("System\n  Software\n    Sway Things: ")
            && copied.contains("\nGenerated files\n")
            && (copied.contains(" problem") || copied.contains("Everything is fine.")),
        &format!("  Copy Report copied {copied:?}"),
    )?;
    window.destroy();

    // Read-only: nothing can be written, and the instructions are a click away.
    let read_only = fixture(SWAYFX, STORED, USERS, false)?;
    let window = open(&read_only, Page::About)?;
    let content = window
        .content()
        .ok_or_else(|| "  About & Maintenance has no content".to_owned())?;
    let copy = button_labeled(&content, "Copy Report")
        .ok_or_else(|| "  no Copy Report button while read-only".to_owned())?;
    ensure(
        run_until(Duration::from_secs(10), || copy.is_sensitive()),
        "  the read-only checkup didn't finish within 10 s",
    )?;
    if let Some(regenerate) = button_labeled(&content, "Regenerate") {
        ensure(
            !regenerate.is_sensitive(),
            "  Regenerate can be pressed while read-only",
        )?;
    }
    let instructions = button_labeled(&content, "Show Instructions")
        .ok_or_else(|| "  the missing include line has no Show Instructions".to_owned())?;
    instructions.emit_clicked();
    ensure(
        run_until(Duration::from_secs(5), || window.is_welcome_shown()),
        "  Show Instructions didn't bring the welcome screen back",
    )?;
    window.destroy();
    Ok(())
}

/// Backup & Restore: the history after a save, its dialog, a restore behind the safety net that
/// a revert undoes, and the export.
pub(crate) fn check_backup() -> Outcome {
    let sway = laptop();
    let fixture = live_fixture(&sway, "version = 1\n\n[windows.gaps]\ninner = 4\n")?;
    let window = open(&fixture, Page::About)?;
    let content = window
        .content()
        .ok_or_else(|| "  About & Maintenance has no content".to_owned())?;
    for label in ["Show…", "Export…", "Import…"] {
        ensure(
            button_labeled(&content, label).is_some(),
            &format!("  Backup & Restore has no {label}"),
        )?;
    }
    // A save takes a snapshot of the settings before it.
    let model = &fixture.model;
    model.set("windows.gaps.inner", None, Value::Integer(8));
    wait_for_model(model)?;
    model.regenerate();
    wait_for_model(model)?;
    let state = model.state().ok_or_else(|| "  no settings".to_owned())?;
    let snapshots = state.snapshots().map_err(|error| error.to_string())?;
    ensure(
        snapshots.len() == 1,
        &format!("  {} snapshots after one save", snapshots.len()),
    )?;

    // Generated config has a Show… too: the history's is the one in the row titled History.
    let show = all::<gtk::Button>(&content)
        .into_iter()
        .find(|button| {
            button.label().as_deref() == Some("Show…")
                && button.parent().is_some_and(|row| {
                    all::<gtk::Label>(&row)
                        .iter()
                        .any(|label| label.label() == "History")
                })
        })
        .ok_or_else(|| "  the History row has no Show…".to_owned())?;
    let dialog = opened_by(&show).ok_or_else(|| "  Show… opened no dialog".to_owned())?;
    let body = dialog
        .child()
        .ok_or_else(|| "  the history dialog has no content".to_owned())?;
    ensure(
        run_until(Duration::from_secs(5), || {
            !all::<gtk::Expander>(&body).is_empty()
        }),
        "  the history lists no snapshot",
    )?;
    let restore = button_labeled(&body, "Restore…")
        .ok_or_else(|| "  a snapshot has no Restore…".to_owned())?;
    ensure(restore.is_sensitive(), "  Restore… can't be pressed")?;
    // A collapsed expander keeps its child out of the tree: expanded, it shows what differs.
    for expander in all::<gtk::Expander>(&body) {
        expander.set_expanded(true);
    }
    let lines: Vec<String> = all::<gtk::Label>(&body)
        .iter()
        .map(|label| label.label().to_string())
        .collect();
    ensure(
        lines.iter().any(|line| line.ends_with(": 8 → 4")),
        &format!("  the snapshot doesn't say what differs: {lines:?}"),
    )?;
    dialog.close();

    // The restore waits behind the safety net; Revert puts the settings back.
    model.try_restore(snapshots[0].id());
    wait_for_model(model)?;
    ensure(
        run_until(Duration::from_secs(5), || {
            window
                .safety_banner()
                .is_some_and(|text| text.starts_with("Keep the restored settings?"))
        }),
        &format!("  the banner says {:?}", window.safety_banner()),
    )?;
    let restored = model
        .state()
        .and_then(|state| state.get("windows.gaps.inner", None).cloned());
    ensure(
        restored == Some(Value::Integer(4)),
        &format!("  while it waits, the gaps are {restored:?}"),
    )?;
    model.revert();
    wait_for_model(model)?;
    let reverted = model
        .state()
        .and_then(|state| state.get("windows.gaps.inner", None).cloned());
    ensure(
        reverted == Some(Value::Integer(8)),
        &format!("  after Revert the gaps are {reverted:?}"),
    )?;
    ensure(
        window.safety_banner().is_none(),
        "  the banner stays after Revert",
    )?;

    // The export holds the settings, ready for an import.
    let exported = state.export("2026-11-30 14:23");
    ensure(
        exported.contains("[shared.windows.gaps]\ninner = 8\n"),
        &format!("  the export is {exported:?}"),
    )?;
    window.destroy();
    Ok(())
}

/// Clicks `button` and returns the window it opened, once it shows (within 5 s).
fn opened_by(button: &gtk::Button) -> Option<gtk::Window> {
    let windows = || {
        gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|widget| widget.downcast::<gtk::Window>().ok())
    };
    let before: Vec<gtk::Window> = windows().collect();
    button.emit_clicked();
    let mut opened = None;
    run_until(Duration::from_secs(5), || {
        opened = windows().find(|window| !before.contains(window) && window.is_visible());
        opened.is_some()
    });
    opened
}
