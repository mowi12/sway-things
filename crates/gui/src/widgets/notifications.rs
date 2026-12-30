// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Notifications page's own parts, which [`PageView`](super::PageView) adds to the rows
//! built from the registry:
//!
//! - **Do Not Disturb** at the top: the switch, the daemon that shows notifications and what
//!   starts it, _Send Test Notification_, the shortcuts that switch it and, for swaync, open its
//!   panel, and what keeps the page's settings from reaching the
//!   daemon, each with what to do and a copy button: no daemon (with an offer to start one),
//!   two daemons started, mako's config without our include, swaync without our files. It reads
//!   the daemon again on each change it reports, while the page is on screen every three
//!   seconds, and after every change of the settings.
//! - Below the rows of swaync's widgets and buttons, a list to switch each on or off and move it
//!   up or down.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::notifications::files::{Files, Inclusion};
use sway_things_core::notifications::handover::{self, Handover};
use sway_things_core::notifications::starts::{self, Origin, PanelLine, StartLine};
use sway_things_core::notifications::{Daemon, Notifications, Server, mako, swaync};
use sway_things_core::packages;
use sway_things_core::push;
use sway_things_core::registry::notifications::{self as keys, swaync as swaync_keys};
use sway_things_core::registry::{Setting, Value};
use sway_things_core::sway_config::bindings::Action;
use sway_things_ui::Checklist;

use super::list::{list_row, section_list};
use super::live::follow_changes;
use super::problem::Trouble;
use super::rows::plain_row;
use super::shortcuts::ActionRow;
use super::system_switch::{Answer, SystemSwitch};
use super::{SettingRow, notification_panel};
use crate::i18n::{msg, tr, trf, trf_rich};
use crate::model::Model;
use crate::widgets::{CopyBlock, message};

/// How often the page reads the daemon while it is on screen: for changes that send no signal
/// (mako 1.9's modes) and a daemon that was started or ended meanwhile.
const LOOK_AGAIN: Duration = Duration::from_secs(3);
/// The changes the daemon reports within this time are read together.
const THROTTLE: Duration = Duration::from_millis(100);

/// What the import button says once it imported.
const IMPORTED: crate::i18n::Msg = msg!("Imported");

/// What the panel last saw.
#[derive(Debug, Clone, Default, PartialEq)]
struct Seen {
    server: Option<Server>,
    dnd: Option<bool>,
    /// The config the running daemon was given with `-c`.
    config: Option<std::path::PathBuf>,
    /// How to hand swaync over to our files, while it runs without them.
    way: Option<Handover>,
}

/// The Do Not Disturb section's content.
struct Panel {
    model: Model,
    root: gtk::Box,
    dnd: SystemSwitch,
    dnd_subtitle: gtk::Label,
    daemon: gtk::Label,
    test: gtk::Button,
    notes: gtk::Box,
    seen: RefCell<Seen>,
    /// Whether systemd has swaync's unit, once asked.
    swaync_unit: Cell<Option<bool>>,
    /// What the notes shown were made from.
    noted: RefCell<String>,
    /// While on screen: the timer that looks again and the task that follows the bus.
    watching: RefCell<Option<(glib::SourceId, glib::JoinHandle<()>)>>,
    /// The window the page is in, and our handler of its `suspended`, while mapped.
    window: RefCell<Option<(gtk::Window, glib::SignalHandlerId)>>,
    /// Set while the daemon is read, so that reads don't overlap.
    reading: Cell<bool>,
    /// Set when a read was asked for during one: another follows it.
    again: Cell<bool>,
    on_daemon: Box<dyn Fn(Option<Daemon>)>,
    /// The row of the panel's shortcut, only for swaync: the others have no panel.
    shortcut_row: gtk::ListBoxRow,
}

/// The Do Not Disturb section's content; `on_daemon` is told which daemon the page is about
/// whenever that may have changed: the one that runs, else the one chosen to start, else
/// `None`.
pub fn panel(model: &Model, on_daemon: impl Fn(Option<Daemon>) + 'static) -> gtk::Widget {
    let dnd = SystemSwitch::default();
    dnd.widget()
        .update_property(&[gtk::accessible::Property::Label(tr(msg!("Do Not Disturb")))]);
    let dnd_row = plain_row(
        tr(msg!("Do Not Disturb")),
        Some(tr(msg!(
            "Notifications wait silently until you turn it off"
        ))),
        dnd.widget(),
    );
    let dnd_subtitle = dnd_row.hint().clone();
    let dnd_row = dnd.row(&dnd_row);
    let test = gtk::Button::with_label(tr(msg!("Send Test Notification")));
    let daemon_row = plain_row(tr(msg!("Notification daemon")), None, &test);
    let daemon = daemon_row.hint().clone();
    let list = section_list(tr(msg!("Do Not Disturb")));
    list.append(&list_row(&dnd_row));
    list.append(&list_row(&daemon_row));
    let shortcut = |title, action| list_row(ActionRow::new(model, title, action).widget());
    list.append(&shortcut(
        msg!("Shortcut for Do Not Disturb"),
        Action::DoNotDisturb,
    ));
    let shortcut_row = shortcut(
        msg!("Shortcut for the notification panel"),
        Action::NotificationPanel,
    );
    shortcut_row.set_visible(false);
    list.append(&shortcut_row);
    let notes = gtk::Box::new(gtk::Orientation::Vertical, 12);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 12);
    root.append(&list);
    root.append(&notes);
    let panel = Rc::new(Panel {
        model: model.clone(),
        root: root.clone(),
        dnd,
        dnd_subtitle,
        daemon,
        test,
        notes,
        seen: RefCell::default(),
        swaync_unit: Cell::default(),
        noted: RefCell::default(),
        watching: RefCell::default(),
        window: RefCell::default(),
        reading: Cell::new(false),
        again: Cell::new(false),
        on_daemon: Box::new(on_daemon),
        shortcut_row,
    });
    connect(&panel);
    // The widget keeps the panel: the signals only hold it weakly.
    let keep = RefCell::new(Some(Rc::clone(&panel)));
    root.connect_destroy(move |_| {
        keep.take();
    });
    root.upcast()
}

/// Wires the switch, the button, the model, the bus and the timer to the panel.
fn connect(panel: &Rc<Panel>) {
    let changes = Rc::downgrade(panel);
    let done = Rc::downgrade(panel);
    panel.dnd.connect(
        move |on| switch_dnd(changes.clone(), on),
        || {},
        move || {
            if let Some(panel) = done.upgrade() {
                glib::spawn_future_local(refresh(panel));
            }
        },
    );
    panel.test.connect_clicked(glib::clone!(
        #[weak]
        panel,
        move |_| {
            glib::spawn_future_local(send_test(panel));
        }
    ));
    let weak = Rc::downgrade(panel);
    panel.model.connect_changed(move |_| {
        if let Some(panel) = weak.upgrade() {
            glib::spawn_future_local(refresh(panel));
        }
    });
    // While on screen: the daemon's own signals, and a look every few seconds. A window on a
    // hidden workspace stays mapped, but is suspended.
    let weak = Rc::downgrade(panel);
    panel.root.connect_map(move |root| {
        let Some(panel) = weak.upgrade() else {
            return;
        };
        if let Some(window) = root.root().and_downcast::<gtk::Window>() {
            let weak = Rc::downgrade(&panel);
            let handler = window.connect_suspended_notify(move |_| {
                if let Some(panel) = weak.upgrade() {
                    update_watch(&panel);
                }
            });
            if let Some((old, handler)) = panel.window.replace(Some((window, handler))) {
                old.disconnect(handler);
            }
        }
        update_watch(&panel);
    });
    let weak = Rc::downgrade(panel);
    panel.root.connect_unmap(move |_| {
        let Some(panel) = weak.upgrade() else {
            return;
        };
        if let Some((window, handler)) = panel.window.take() {
            window.disconnect(handler);
        }
        update_watch(&panel);
    });
    glib::spawn_future_local(refresh(Rc::clone(panel)));
}

/// Follows the daemon while the page is on screen: mapped, in a window that isn't suspended on
/// a hidden workspace. Coming on screen, it reads the daemon at once.
fn update_watch(panel: &Rc<Panel>) {
    let shown = panel.root.is_mapped()
        && panel
            .root
            .root()
            .and_downcast::<gtk::Window>()
            .is_none_or(|window| !window.is_suspended());
    if shown == panel.watching.borrow().is_some() {
        return;
    }
    if let Some((timer, watch)) = panel.watching.take() {
        timer.remove();
        watch.abort();
        return;
    }
    glib::spawn_future_local(refresh(Rc::clone(panel)));
    let weak = Rc::downgrade(panel);
    let timer = glib::timeout_add_local(LOOK_AGAIN, move || {
        let Some(panel) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        glib::spawn_future_local(refresh(panel));
        glib::ControlFlow::Continue
    });
    let watch = glib::spawn_future_local(follow_bus(Rc::downgrade(panel)));
    panel.watching.replace(Some((timer, watch)));
}

/// Reads the daemon again on each change it reports, at most every [`THROTTLE`].
async fn follow_bus(panel: std::rc::Weak<Panel>) {
    let Some(bus) = panel.upgrade().and_then(|panel| panel.model.daemon_bus()) else {
        return;
    };
    let Ok(changes) = bus.changes().await else {
        return;
    };
    follow_changes(changes, THROTTLE, || {
        let panel = panel.upgrade();
        async move {
            let Some(panel) = panel else {
                return false;
            };
            refresh(panel).await;
            true
        }
    })
    .await;
}

/// Switches Do Not Disturb as the user asked.
async fn switch_dnd(panel: std::rc::Weak<Panel>, on: bool) -> Answer {
    let Some(bus) = panel.upgrade().and_then(|panel| panel.model.daemon_bus()) else {
        return Err(no_daemon());
    };
    // Asked again: the daemon may have restarted with another owner since the last look.
    let Some(server) = bus.server().await.ok().flatten() else {
        return Err(no_daemon());
    };
    match bus.set_dnd(&server, on).await {
        Ok(_) => Ok(()),
        Err(error) => Err(error.text().translated().into()),
    }
}

/// The daemon went away before it could switch.
fn no_daemon() -> Trouble {
    tr(msg!("No notification daemon is running"))
        .to_owned()
        .into()
}

/// Sends the test notification.
async fn send_test(panel: Rc<Panel>) {
    let server = panel.seen.borrow().server.clone();
    if let (Some(bus), Some(server)) = (panel.model.daemon_bus(), server) {
        let sent = bus
            .notify(
                &server,
                tr(msg!("This is how notifications look")),
                tr(msg!("Change them on the Notifications page of Sway Things")),
            )
            .await;
        if let Err(error) = sent {
            panel.daemon.set_text(&error.text().translated());
        }
    }
}

/// Reads the daemon and Do Not Disturb, and shows them with the notes that apply.
/// Reads the daemon and shows what it says. One read at a time: asked during one, it reads
/// once more when that ends, so the last answer shown is never older than the last ask.
async fn refresh(panel: Rc<Panel>) {
    if panel.reading.replace(true) {
        panel.again.set(true);
        return;
    }
    // Cleared however the read ends, also when the task that follows the bus is aborted in it.
    let _reading = Reading(Rc::clone(&panel));
    loop {
        panel.again.set(false);
        read_and_show(&panel).await;
        if !panel.again.get() {
            break;
        }
    }
}

/// Clears [`Panel::reading`] when dropped.
struct Reading(Rc<Panel>);

impl Drop for Reading {
    fn drop(&mut self) {
        self.0.reading.set(false);
    }
}

async fn read_and_show(panel: &Rc<Panel>) {
    let (server, dnd) = match panel.model.daemon_bus() {
        Some(bus) => read(&bus).await,
        None => (None, None),
    };
    let chosen = chosen(&panel.model);
    let lines = start_lines(&panel.model, chosen);
    let config = server
        .as_ref()
        .and_then(|server| server.pid)
        .and_then(starts::config_arg);
    let mut seen = Seen {
        server,
        dnd,
        config,
        way: None,
    };
    seen.way = handover_of(panel, &seen, &lines).await;
    show(panel, &seen, &lines, chosen);
    let about = seen.server.as_ref().map(|server| server.daemon).or(chosen);
    panel.seen.replace(seen);
    panel
        .shortcut_row
        .set_visible(about == Some(Daemon::Swaync));
    (panel.on_daemon)(about);
}

/// How to hand the swaync that runs over to our files, if it runs without them.
async fn handover_of(panel: &Panel, seen: &Seen, lines: &[StartLine]) -> Option<Handover> {
    let server = seen.server.as_ref()?;
    let files = panel.model.daemon_files()?;
    if server.daemon != Daemon::Swaync || swaync_uses_ours(seen, &files) {
        return None;
    }
    let has_unit = match panel.swaync_unit.get() {
        Some(known) => known,
        None => handover::has_unit().await,
    };
    panel.swaync_unit.set(Some(has_unit));
    Some(Handover::of(&files, server.pid, lines, has_unit))
}

async fn read(bus: &Notifications) -> (Option<Server>, Option<bool>) {
    let Ok(Some(server)) = bus.server().await else {
        return (None, None);
    };
    let dnd = bus.dnd(&server).await.ok();
    (Some(server), dnd)
}

/// The lines of the user's sway config (and ours) that start a daemon.
fn start_lines(model: &Model, chosen: Option<Daemon>) -> Vec<StartLine> {
    match (model.status(), model.locations()) {
        (Some(status), Some(locations)) => {
            starts::start_lines(status.config(), locations.directory(), chosen)
        }
        _ => Vec::new(),
    }
}

/// The daemon chosen to start with sway.
pub(super) fn chosen(model: &Model) -> Option<Daemon> {
    let setting = sway_things_core::registry::Registry::builtin().get(keys::START)?;
    match model.view(setting, None)?.value {
        Value::Choice(program) => Daemon::from_program(&program),
        _ => None,
    }
}

/// Shows `seen` in the switch, the daemon row and the notes.
fn show(panel: &Panel, seen: &Seen, lines: &[StartLine], chosen: Option<Daemon>) {
    panel.dnd.show(seen.dnd == Some(true));
    panel.dnd.widget().set_sensitive(seen.dnd.is_some());
    panel.test.set_sensitive(seen.server.is_some());
    let files = panel
        .model
        .daemon_files()
        .map(|files| mako_files(files, seen));
    panel
        .dnd_subtitle
        .set_text(&dnd_subtitle(seen, files.as_ref()));
    panel.daemon.set_text(&daemon_text(seen, lines));
    // The page looks every few seconds: the same notes stay, with the focus and what is selected.
    let noted = noted(&panel.model, seen, lines, chosen, files.as_ref());
    if panel.noted.replace(noted.clone()) == noted {
        return;
    }
    while let Some(child) = panel.notes.first_child() {
        panel.notes.remove(&child);
    }
    for note in notes(&panel.model, seen, lines, chosen, files.as_ref()) {
        panel.notes.append(&note);
    }
}

/// Everything the [`notes`] depend on.
fn noted(
    model: &Model,
    seen: &Seen,
    lines: &[StartLine],
    chosen: Option<Daemon>,
    files: Option<&Files>,
) -> String {
    let installed = seen
        .server
        .is_none()
        .then(|| Daemon::KNOWN.map(Daemon::installed));
    let files = files.map(|files| {
        (
            files,
            files.mako_inclusion(),
            files.may_create_mako_config(),
            files.mako_ours_target(),
            files.swaync_user_config.is_file(),
        )
    });
    let (server, config, way) = (&seen.server, &seen.config, &seen.way);
    let stores = stores_swaync(model);
    let panel_lines = panel_lines(model);
    format!(
        "{server:?} {config:?} {way:?} {lines:?} {chosen:?} {installed:?} {files:?} {stores} {panel_lines:?}"
    )
}

fn dnd_subtitle(seen: &Seen, files: Option<&Files>) -> String {
    match &seen.server {
        None => tr(msg!("No notification daemon runs")).to_owned(),
        Some(server) if seen.dnd.is_none() => trf(
            msg!("{daemon} has no Do Not Disturb that Sway Things can turn on"),
            &[("daemon", &server.name)],
        ),
        Some(server) if server.daemon == Daemon::Mako && !mako_hides(files) => tr(msg!(
            "mako only hides notifications with the include line below, or a \
             [mode=do-not-disturb] section of your own"
        ))
        .to_owned(),
        Some(_) => tr(msg!("Notifications wait silently until you turn it off")).to_owned(),
    }
}

/// `files` with the config the running mako was given with `-c`, which it reads instead.
fn mako_files(files: Files, seen: &Seen) -> Files {
    match (&seen.server, &seen.config) {
        (Some(server), Some(config)) if server.daemon == Daemon::Mako => {
            files.with_mako_config(config.clone())
        }
        _ => files,
    }
}

/// Whether mako hides notifications in the mode do-not-disturb: through our file, or a section
/// of the user's own.
fn mako_hides(files: Option<&Files>) -> bool {
    files.is_none_or(|files| {
        matches!(
            files.mako_inclusion(),
            Inclusion::Included | Inclusion::NoConfig
        ) || std::fs::read_to_string(&files.mako_config)
            .is_ok_and(|text| mako::has_dnd_section(&text))
    })
}

fn daemon_text(seen: &Seen, lines: &[StartLine]) -> String {
    let Some(server) = &seen.server else {
        return tr(msg!("None runs")).to_owned();
    };
    let name = match server.daemon {
        Daemon::Other => server.name.clone(),
        daemon => daemon.title().to_owned(),
    };
    let origin = match starts::origin(server.daemon, server.pid, lines) {
        Origin::Line(line) if line.ours => tr(msg!("started by Sway Things")).to_owned(),
        Origin::Line(line) => trf(
            msg!("started by {file}:{line}"),
            &[("file", &line.file.display()), ("line", &line.line)],
        ),
        Origin::Unit(unit) => trf(
            msg!("started as the systemd unit {unit}"),
            &[("unit", &unit)],
        ),
        Origin::Elsewhere => tr(msg!("started by D-Bus activation or a program")).to_owned(),
    };
    trf(
        msg!("{daemon}, {origin}"),
        &[("daemon", &name), ("origin", &origin)],
    )
}

/// What keeps the page's settings from reaching the daemon, each as a note.
fn notes(
    model: &Model,
    seen: &Seen,
    lines: &[StartLine],
    chosen: Option<Daemon>,
    files: Option<&Files>,
) -> Vec<gtk::Widget> {
    let mut notes = Vec::new();
    let user_lines: Vec<&StartLine> = lines.iter().filter(|line| !line.ours).collect();
    if seen.server.is_none() && user_lines.is_empty() && chosen.is_none() {
        notes.push(offer(model));
    }
    let mut started: Vec<Daemon> = user_lines.iter().map(|line| line.daemon).collect();
    started.extend(chosen);
    started.sort_by_key(|daemon| daemon.program());
    started.dedup();
    if started.len() > 1 {
        let names: Vec<&str> = started.iter().map(|daemon| daemon.title()).collect();
        let mut text = trf(
            msg!(
                "{daemons} are all started, but only the first to start shows notifications. Remove the lines of all but one:"
            ),
            &[("daemons", &names.join(", "))],
        );
        for line in &user_lines {
            push!(
                text,
                "
{}:{}: {}",
                line.file.display(),
                line.line,
                line.text
            );
        }
        if chosen.is_some() {
            push!(text, "\n{}", tr(msg!("Start with sway, below")));
        }
        notes.push(note(message::Kind::Warning, &text, &[], &[]));
    }
    let Some(files) = files else {
        return notes;
    };
    let running = seen.server.as_ref().map(|server| server.daemon);
    let about = running.or(chosen);
    if about == Some(Daemon::Mako) {
        notes.extend(mako_note(files));
    }
    if let Some(way) = &seen.way {
        notes.push(handover_note(model, files, way));
    }
    if about == Some(Daemon::Swaync) {
        notes.extend(panel_lines_note(model, files));
    }
    if (about == Some(Daemon::Swaync) || chosen == Some(Daemon::Swaync))
        && files.swaync_user_config.is_file()
        && !stores_swaync(model)
    {
        notes.push(import_note(model, files));
    }
    if let Some(server) = seen.server.as_ref().filter(|server| {
        server.daemon == Daemon::Swaync
            && swaync::Gtk::of_version(&server.version) == swaync::Gtk::Three
    }) {
        notes.push(note(
            message::Kind::Warning,
            trf(
                msg!(
                    "swaync {version} is built with GTK 3, so only the colors reach it. “Frosted \
                      glass”, “Rounded corners” and “Slides in and out” need swaync 0.12 or newer."
                ),
                &[("version", &server.version)],
            ),
            &[],
            &[],
        ));
    }
    notes
}

/// That swaync runs with its own config, with what to do about it, step by step.
fn handover_note(model: &Model, files: &Files, way: &Handover) -> gtk::Widget {
    let restart = CopyBlock::command(&way.restart);
    if way.unit.is_none() && way.lines.is_empty() {
        return note(
            message::Kind::Warning,
            tr(msg!(
                "swaync runs with its own config, so these settings don't reach it. This command \
                 restarts it with them:"
            )),
            &[restart.widget().upcast_ref()],
            &[],
        );
    }
    let mut steps = Vec::new();
    let mut step = |text: crate::i18n::Rich, copy: &CopyBlock, button: Option<&gtk::Widget>| {
        steps.push(message::step(
            message::Marker::Number(steps.len() + 1),
            &[
                crate::widgets::text::wrapped(text).upcast_ref(),
                copy.widget().upcast_ref(),
            ],
            button,
        ));
    };
    if let Some(unit) = &way.unit {
        step(
            tr(msg!(
                "systemd starts swaync whenever a program asks for it. Open a drop-in for its \
                 service with this command:"
            ))
            .into(),
            &CopyBlock::command(&unit.edit),
            None,
        );
        step(
            tr(msg!("Write these lines into it, then save it:")).into(),
            &CopyBlock::line(&unit.lines),
            None,
        );
    }
    for (line, instead) in &way.lines {
        let place = format!("{}:{}", files.shown(&line.file), line.line);
        let open = crate::editor::button(model, &line.file, Some(line.line));
        step(
            trf_rich(
                msg!("{place} starts swaync too. Write this there instead:"),
                &[("place", &place)],
            ),
            &CopyBlock::line(instead),
            Some(open.upcast_ref()),
        );
    }
    step(
        tr(msg!("Restart swaync with this command:")).into(),
        &restart,
        None,
    );
    note(
        message::Kind::Warning,
        tr(msg!(
            "swaync runs with its own config, so these settings don't reach it. To change that:"
        )),
        &[message::steps(&steps).upcast_ref()],
        &[],
    )
}

/// The bindings of the user's that open the panel past our hook, while it slides: then it is gone at
/// once, and a click beside it doesn't close it.
fn panel_lines(model: &Model) -> Vec<PanelLine> {
    let registry = sway_things_core::registry::Registry::builtin();
    let slides = registry
        .get(swaync_keys::SLIDE)
        .and_then(|setting| model.view(setting, None))
        .is_some_and(|view| view.value == Value::Bool(true));
    match (model.status(), model.locations()) {
        (Some(status), Some(locations)) if slides => {
            starts::panel_lines(status.config(), locations.directory())
        }
        _ => Vec::new(),
    }
}

/// The lines to write in place of [`panel_lines`], each with a button that opens the editor there.
fn panel_lines_note(model: &Model, files: &Files) -> Option<gtk::Widget> {
    let lines = panel_lines(model);
    if lines.is_empty() {
        return None;
    }
    let steps: Vec<_> = lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let place = format!("{}:{}", files.shown(&line.file), line.line);
            let text = trf_rich(msg!("Write this in {place} instead:"), &[("place", &place)]);
            message::step(
                message::Marker::Number(index + 1),
                &[
                    crate::widgets::text::wrapped(text).upcast_ref(),
                    CopyBlock::line(&line.instead).widget().upcast_ref(),
                ],
                Some(crate::editor::button(model, &line.file, Some(line.line)).upcast_ref()),
            )
        })
        .collect();
    Some(note(
        message::Kind::Info,
        tr(msg!(
            "Your sway config opens the panel with swaync-client. It then doesn't slide out, and a \
             click beside it doesn't close it."
        )),
        &[message::steps(&steps).upcast_ref()],
        &[],
    ))
}

/// Whether anything of swaync's own settings is stored: then the user started from their
/// config or set it up here.
fn stores_swaync(model: &Model) -> bool {
    sway_things_core::registry::Registry::builtin()
        .iter()
        .filter(|setting| setting.key().starts_with("notifications.swaync."))
        .any(|setting| model.stored_in(setting, None).is_some())
}

/// What keeps mako from reading our file: the include line missing, after a section or written
/// as mako refuses it, or no config that may be created. Says where our file lands behind a
/// symbolic link.
fn mako_note(files: &Files) -> Option<gtk::Widget> {
    let inclusion = files.mako_inclusion();
    let shown = files.shown(&files.mako_config);
    let mut text = match inclusion {
        Inclusion::Included => return None,
        Inclusion::NoConfig if files.may_create_mako_config() => return None,
        Inclusion::NoConfig => trf(
            msg!(
                "mako reads {file}, which doesn't exist, and Sway Things doesn't create it while mako runs with a config of its own or a system-wide one exists. For these settings and Do Not Disturb to reach mako, create it with this line:"
            ),
            &[("file", &shown)],
        ),
        Inclusion::Malformed => trf(
            msg!(
                "{file} names the file of Sway Things in a way mako refuses, and with it the whole config. Write the line like this, after your own options and before the first [section]:"
            ),
            &[("file", &shown)],
        ),
        Inclusion::Missing | Inclusion::InSection => trf(
            msg!(
                "For these settings and Do Not Disturb to reach mako, add this line to {file}, after your own options and before the first [section]:"
            ),
            &[("file", &shown)],
        ),
    };
    if let Some(target) = files.mako_ours_target() {
        push!(
            text,
            "\n{}",
            trf(
                msg!(
                    "The file of Sway Things lands in {target}, where the folder of mako's config \
                     points"
                ),
                &[("target", &target.display())],
            )
        );
    }
    Some(note(
        message::Kind::Warning,
        &text,
        &[
            CopyBlock::line(&files.mako_include_line())
                .widget()
                .upcast_ref(),
            crate::widgets::text::wrapped(tr(msg!("Then have mako read it with this command:")))
                .upcast_ref(),
            CopyBlock::command(mako::RELOAD).widget().upcast_ref(),
        ],
        &[],
    ))
}

/// Whether the swaync that runs was given our config with `-c`, as its command line says.
fn swaync_uses_ours(seen: &Seen, files: &Files) -> bool {
    let canonical = |path: &std::path::Path| std::fs::canonicalize(path).ok();
    seen.config.as_deref().is_some_and(|config| {
        config == files.swaync_config
            || canonical(config)
                .is_some_and(|config| canonical(&files.swaync_config) == Some(config))
    })
}

/// The offer to start a daemon with sway: mako if it is installed, else swaync, else dunst.
fn offer(model: &Model) -> gtk::Widget {
    let installed = Daemon::KNOWN.into_iter().find(|daemon| daemon.installed());
    let Some(daemon) = installed else {
        return message::install(
            message::Kind::Warning,
            tr(msg!(
                "No notification daemon runs, and none is installed. Install one, such as mako, \
                 then start it here:"
            )),
            &[&packages::MAKO],
        )
        .upcast();
    };
    let text = tr(msg!(
        "No notification daemon runs, and your sway config starts none"
    ));
    let button = gtk::Button::with_label(&trf(
        msg!("Start {daemon} with Sway"),
        &[("daemon", &daemon.title())],
    ));
    button.add_css_class("suggested-action");
    button.connect_clicked(glib::clone!(
        #[weak]
        model,
        move |_| model.set(
            keys::START,
            None,
            Value::Choice(daemon.program().to_owned())
        )
    ));
    note(message::Kind::Warning, text, &[], &[&button])
}

/// _Import My swaync Config_: the user's config as a starting point.
fn import_note(model: &Model, files: &Files) -> gtk::Widget {
    let text = trf_rich(
        msg!(
            "Start from your own swaync config. The options of {file} that the page has go to its \
             settings, and the others are kept as they are. Your file stays as it is."
        ),
        &[("file", &files.shown(&files.swaync_user_config))],
    );
    let button = gtk::Button::with_label(tr(msg!("Import My swaync Config")));
    let path = files.swaync_user_config.clone();
    button.connect_clicked(glib::clone!(
        #[weak]
        model,
        move |button| {
            let imported = std::fs::read_to_string(&path)
                .map_err(|error| error.to_string())
                .and_then(|text| {
                    swaync::import(&text, &swaync::default_config())
                        .map_err(|error| error.to_string())
                });
            match imported {
                Ok(imported) => {
                    for (key, value) in imported.values {
                        model.set(key, None, value);
                    }
                    model.set(swaync_keys::OTHER, None, Value::Text(imported.other));
                    if let Some((key, value)) = swaync::style_beside(&path) {
                        model.set(key, None, value);
                    }
                    button.set_label(tr(IMPORTED));
                }
                Err(error) => button.set_label(&error),
            }
        }
    ));
    note(message::Kind::Info, &text, &[], &[&button])
}

/// A note of `kind` about the page: `text`, what is `below` it, and `buttons`.
fn note(
    kind: message::Kind,
    text: impl Into<crate::i18n::Rich>,
    below: &[&gtk::Widget],
    buttons: &[&gtk::Button],
) -> gtk::Widget {
    let label = crate::widgets::text::wrapped(text);
    label.set_selectable(true);
    let mut parts: Vec<&gtk::Widget> = vec![label.upcast_ref()];
    parts.extend(below);
    message::framed(kind, &message::blocks(&parts), buttons).upcast()
}

/// The widgets the page shows below `row`: for swaync's widgets and buttons, a list to pick
/// some and order them.
pub fn below(model: &Model, row: &SettingRow) -> Vec<gtk::Widget> {
    let Some(setting) = row.setting() else {
        return Vec::new();
    };
    match setting.key() {
        swaync_keys::WIDGETS => vec![checklist(model, row, keys::WIDGETS)],
        swaync_keys::BUTTONS => vec![notification_panel::buttons(model, row)],
        _ => Vec::new(),
    }
}

/// The widgets the page shows above `row`: above the first of swaync's panel, a picture of it.
pub fn above(model: &Model, row: &SettingRow) -> Vec<gtk::Widget> {
    match row.setting().map(Setting::key) {
        Some(swaync_keys::SLIDE) => notification_panel::preview(model),
        _ => Vec::new(),
    }
}

/// Whether the page shows setting `key` in a way of its own instead of its row: the buttons that
/// fold out are in the list below the others.
pub fn is_hidden(key: &str) -> bool {
    key == swaync_keys::MORE_BUTTONS
}

/// The widgets among `rows` that stand for the rows the page doesn't show, by key.
pub fn anchors(rows: &[SettingRow]) -> Vec<(&'static str, gtk::Widget)> {
    let buttons = rows
        .iter()
        .find(|row| row.setting().map(Setting::key) == Some(swaync_keys::BUTTONS));
    buttons
        .map(|row| (swaync_keys::MORE_BUTTONS, row.clone().upcast()))
        .into_iter()
        .collect()
}

/// A list of the items `offered`, of which those of the row's value are picked, in its order. It
/// follows the model.
fn checklist(model: &Model, row: &SettingRow, offered: &'static [&'static str]) -> gtk::Widget {
    let named = |item: &str| (item.to_owned(), item_label(item));
    let list = Checklist::new(&offered.iter().map(|item| named(item)).collect::<Vec<_>>());
    list.connect_changed(glib::clone!(
        #[weak]
        row,
        move |picked| row.change(Value::List(picked))
    ));
    let show = glib::clone!(
        #[weak]
        row,
        #[weak]
        list,
        move || {
            if let Some(Value::List(items)) = row.value() {
                list.show(&items.iter().map(|item| named(item)).collect::<Vec<_>>());
            } else {
                list.show(&[]);
            }
        }
    );
    show();
    model.connect_changed(move |_| show());
    list.upcast()
}

/// The name to show for a widget of swaync's panel.
fn item_label(item: &str) -> String {
    let (kind, id) = item.split_once('#').unwrap_or((item, ""));
    let name = match kind {
        "title" => tr(msg!("Title and Clear All")),
        "dnd" => tr(msg!("Do Not Disturb")),
        "notifications" => tr(msg!("Notifications")),
        "mpris" => tr(msg!("Media player")),
        "volume" => tr(msg!("Volume")),
        "backlight" => tr(msg!("Brightness")),
        "buttons-grid" => tr(msg!("Buttons")),
        "inhibitors" => tr(msg!("Apps that hold notifications back")),
        other => other,
    };
    if id.is_empty() {
        name.to_owned()
    } else {
        format!("{name} ({id})")
    }
}
