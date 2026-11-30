// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! About & Maintenance: the system details and the project's links.

use super::*;
/// The texts About & Maintenance shows besides the versions: the labels of the system details,
/// their value for what doesn't run in tests (no bus, no sound server) and the project's links.
pub(crate) const ABOUT_TEXTS: [&str; 23] = [
    "Sway Things",
    "Compositor",
    "GTK",
    "Distribution",
    "NetworkManager",
    "Not running",
    "Sound server",
    "Kernel",
    "nm-connection-editor",
    "blueman-manager",
    "pwvucontrol",
    "pavucontrol",
    "grim",
    "slurp",
    "wl-copy",
    "cliphist",
    "swappy",
    "satty",
    "wf-recorder",
    "wl-screenrec",
    "Website",
    "Source Code (GitHub)",
    "Report a Bug",
];

/// About & Maintenance starts with the system details, a button that copies them, and the
/// project's links.
pub(crate) fn check_about() -> Outcome {
    let fixture = fixture(SWAYFX, STORED, USERS, true)?;
    let window = open(&fixture, Page::About)?;
    let content = window
        .content()
        .ok_or_else(|| "  About & Maintenance has no content".to_owned())?;
    let copy = all::<gtk::Button>(&content)
        .into_iter()
        .find(|button| button.label().as_deref() == Some("Copy System Details"))
        .ok_or_else(|| "  no Copy System Details button".to_owned())?;
    ensure(
        run_until(Duration::from_secs(5), || copy.is_sensitive()),
        "  the system details weren't read within 5 s",
    )?;
    let texts: Vec<String> = all::<gtk::Label>(&content)
        .iter()
        .map(|label| label.label().to_string())
        .collect();
    let gtk_version = sway_things_gui::widgets::gtk_version();
    let dynamic = [
        env!("CARGO_PKG_VERSION").to_owned(),
        SWAYFX.to_string(),
        gtk_version.clone(),
    ];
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
    // The copied block has the same lines, in the order of the bug form.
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
    ensure(
        run_until(Duration::from_secs(5), || {
            copy.label().as_deref() == Some("Copy System Details")
        }),
        "  the button doesn't go back to Copy System Details",
    )?;
    let copied = copied.borrow().clone().flatten().unwrap_or_default();
    let start = format!(
        "Sway Things: {}\nCompositor: {SWAYFX}\nGTK: {gtk_version}\nDistribution: ",
        env!("CARGO_PKG_VERSION")
    );
    ensure(
        copied.starts_with(&start)
            && copied.contains("\nNetworkManager: not running\nSound server: not running\n")
            && copied.contains("\nSound server: not running\nUPower: not running\nCUPS: not running\ncups-pk-helper: ")
            && copied.contains("installed\nKernel: ")
            && copied.contains("\nnm-connection-editor: ")
            && copied.ends_with("installed\n"),
        &format!("  Copy System Details copied {copied:?}"),
    )?;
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
        copied.starts_with("System\n  Sway Things: ")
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
