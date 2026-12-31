// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Lock and Turn Off section of Lock Screen: the switch and the steps of the idle handling,
//! rows built from the registry, with the notes below the switch:
//!
//! - without swayidle, the command that installs it, the section locked; without swaylock, the
//!   same below _Lock the screen_, and the rows that lock are locked;
//! - while the user's config starts swayidle, or one of the user's own runs, what it does
//!   (read-only, from the line or the process, and the swayidle config it reads) and how to hand
//!   over, with _Open in Editor_, the rows locked;
//! - while the computer is kept awake, that nothing happens on its own, and a button to end it;
//! - else whether swayidle runs, or why not.
//!
//! swayidle follows the settings through the model once they stood still for a moment
//! ([`Model::connect_followed`]); the notes show why it didn't start.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::participant::Done;
use sway_things_core::power::idle::handover::{self, Event};
use sway_things_core::power::idle::{self, ENABLED, KEYS, Problem, Settings, awake};
use sway_things_core::registry::{Registry, Setting};

use crate::i18n::{Msg, Rich, msg, tr, tr_rich, trf, trf_rich};
use crate::model::Model;
use crate::style;
use crate::widgets::SettingRow;
use crate::widgets::list::{heading, list_row, section};
use crate::widgets::live::on_screen;
use crate::widgets::message;
use crate::widgets::missing;
use crate::widgets::setting_row::tilde;
use sway_things_ui::Message;

// Messages used inside closures, which xgettext can't look into: they are marked out here.
/// That swayidle runs.
const RUNS: Msg = msg!("Runs with swayidle");
/// That swayidle doesn't run yet.
const STARTS: Msg = msg!("Starts once you stop changing the settings");

/// A line of the user's config that starts swayidle.
#[derive(Clone, PartialEq, Eq)]
struct StartLine {
    file: std::path::PathBuf,
    number: usize,
    text: String,
    /// swayidle's arguments in it.
    args: Vec<String>,
}

/// What the notes show, to rebuild them only when it changes.
#[derive(Clone, PartialEq, Eq)]
enum Shown {
    External(StartLine),
    Foreign(idle::Foreign),
    Awake,
    Runs,
    Problem(String),
    Starts,
    Nothing,
}

/// What the section learns from the system: which tools are installed and which swayidle runs.
/// Reading it takes a pass over `/proc` and searches of `PATH`, so it is read off the main
/// context ([`Inner::probe`]).
#[derive(Clone)]
struct Probed {
    swayidle: bool,
    swaylock: bool,
    /// A swayidle of the user's own.
    foreign: Option<idle::Foreign>,
    ours: Ours,
}

/// What the idle handling of Sway Things does right now.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ours {
    /// Nothing on its own, as the computer is kept awake.
    KeptAwake,
    /// Its swayidle runs.
    Runs,
    /// Its swayidle doesn't run.
    Off,
}

impl Probed {
    /// Reads it now.
    ///
    /// # Blocking
    ///
    /// Reads `/proc` and searches `PATH`.
    fn now() -> Self {
        Self {
            swayidle: idle::has_swayidle(),
            swaylock: idle::has_swaylock(),
            foreign: idle::foreign(),
            ours: if awake::is_on() {
                Ours::KeptAwake
            } else if idle::running() {
                Ours::Runs
            } else {
                Ours::Off
            },
        }
    }
}

/// The Lock and Turn Off section.
#[derive(Clone)]
pub struct IdleSection {
    inner: Rc<Inner>,
}

struct Inner {
    model: glib::WeakRef<Model>,
    /// The rows of the settings, with the list rows they are in.
    rows: Vec<(gtk::ListBoxRow, SettingRow)>,
    /// The notes below the switch, and the list row they are in.
    notes: gtk::Box,
    notes_row: gtk::ListBoxRow,
    shown: RefCell<Option<Shown>>,
    /// Why swayidle didn't start when it last followed the settings, with the settings it
    /// followed.
    problem: RefCell<Option<(Settings, Problem)>>,
    /// What was last read from the system; nothing until the first read ends.
    probed: RefCell<Option<Probed>>,
    /// Whether a read runs, and whether another was asked for meanwhile.
    probing: Cell<bool>,
    again: Cell<bool>,
}

/// The settings of the idle handling the model shows.
pub(super) fn settings_of(model: &Model) -> Settings {
    Settings::read(|key| {
        Registry::builtin()
            .get(key)
            .and_then(|setting| model.view(setting, None))
            .map(|view| view.value)
    })
}

impl IdleSection {
    /// The section, appended to `content` as its first section, with the rows of `model`.
    pub fn new(content: &gtk::Box, model: &Model) -> Self {
        let title = tr(msg!("Lock and Turn Off"));
        content.append(&heading(title, true));
        let list = gtk::ListBox::new();
        section(&list, title);
        let notes = crate::widgets::message::notes();
        let notes_row = list_row(&notes);
        notes_row.set_visible(false);
        let mut rows = Vec::new();
        for key in KEYS {
            let Some(row) = Registry::builtin()
                .get(key)
                .and_then(|setting| SettingRow::new(model, setting, None))
            else {
                continue;
            };
            let item = list_row(&row);
            list.append(&item);
            if key == ENABLED {
                list.append(&notes_row);
            }
            rows.push((item, row));
        }
        let own = rows.iter().map(|(_, row): &(_, SettingRow)| row.clone());
        content.append(&missing::above(model, &own.collect::<Vec<_>>(), None));
        content.append(&list);
        let inner = Rc::new(Inner {
            model: model.downgrade(),
            rows,
            notes,
            notes_row,
            shown: RefCell::new(None),
            problem: RefCell::new(None),
            probed: RefCell::new(None),
            probing: Cell::new(false),
            again: Cell::new(false),
        });
        // A change of a setting changes what the notes say, not what runs: that follows below.
        let weak = Rc::downgrade(&inner);
        model.connect_changed(move |_| {
            if let Some(inner) = weak.upgrade() {
                inner.refresh();
            }
        });
        let weak = Rc::downgrade(&inner);
        model.connect_followed(move |model, done| {
            let (Some(inner), Done::Idle { result, .. }) = (weak.upgrade(), done) else {
                return;
            };
            // Without a session or while the hook holds the lock, the hook does it at the next
            // start of sway.
            let problem = result
                .as_ref()
                .ok()
                .and_then(|synced| synced.problem.clone());
            inner
                .problem
                .replace(problem.map(|problem| (settings_of(model), problem)));
            inner.shown.replace(None);
            inner.probe();
        });
        // A swayidle started or ended elsewhere shows while the page is on screen.
        let weak: Weak<Inner> = Rc::downgrade(&inner);
        glib::timeout_add_seconds_local(3, move || {
            let Some(inner) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if inner.rows.first().is_some_and(|(item, _)| on_screen(item)) {
                inner.probe();
            }
            glib::ControlFlow::Continue
        });
        inner.probe();
        Self { inner }
    }

    /// The rows of the settings, for search and deep links.
    pub fn rows(&self) -> Vec<SettingRow> {
        self.inner.rows.iter().map(|(_, row)| row.clone()).collect()
    }

    /// The texts of the notes below the switch, for tests.
    pub fn notes(&self) -> Vec<String> {
        crate::widgets::list::labels_in(self.inner.notes.upcast_ref())
    }
}

impl Inner {
    /// Reads what runs and what is installed off the main context, then refreshes. A read asked
    /// for while one runs follows it.
    fn probe(self: &Rc<Self>) {
        if self.probing.replace(true) {
            self.again.set(true);
            return;
        }
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            loop {
                let probed = gtk::gio::spawn_blocking(Probed::now).await;
                let Some(inner) = weak.upgrade() else {
                    return;
                };
                if let Ok(probed) = probed {
                    inner.probed.replace(Some(probed));
                    inner.refresh();
                }
                if !inner.again.replace(false) {
                    inner.probing.set(false);
                    return;
                }
            }
        });
    }

    /// Locks the rows while swayidle can't run here, and rebuilds the notes if what they say
    /// changed, from what was last read ([`Inner::probe`]).
    fn refresh(self: &Rc<Self>) {
        let Some(model) = self.model.upgrade() else {
            return;
        };
        let Some(probed) = self.probed.borrow().clone() else {
            return;
        };
        let settings = settings_of(&model);
        let Probed {
            swayidle,
            swaylock,
            foreign,
            ours,
        } = probed;
        let external = model.status().and_then(|status| {
            idle::own_lines(status.config())
                .first()
                .map(|directive| StartLine {
                    file: directive.file.to_path_buf(),
                    number: directive.line,
                    text: directive.text.clone(),
                    args: handover::line_args(directive),
                })
        });
        let managed = external.is_some() || foreign.is_some();
        for (item, row) in &self.rows {
            let Some(key) = row.setting().map(Setting::key) else {
                continue;
            };
            // The switch stays usable while it is on, so the idle handling can be switched off.
            let usable = !managed || (key == ENABLED && settings.on);
            item.set_sensitive(usable);
        }
        let shown = if !swayidle {
            Shown::Nothing
        } else if let Some(line) = external {
            Shown::External(line)
        } else if let Some(foreign) = foreign {
            Shown::Foreign(foreign)
        } else if !settings.on {
            Shown::Nothing
        } else if ours == Ours::KeptAwake {
            Shown::Awake
        } else if ours == Ours::Runs {
            Shown::Runs
        } else if let Some(problem) = self.problem(&settings, swaylock) {
            Shown::Problem(problem)
        } else {
            Shown::Starts
        };
        if self.shown.borrow().as_ref() == Some(&shown) {
            return;
        }
        while let Some(child) = self.notes.first_child() {
            self.notes.remove(&child);
        }
        let note = match &shown {
            Shown::Awake => Some(self.awake_note().upcast()),
            _ => note_for(&model, &shown),
        };
        if let Some(widget) = note {
            self.notes.append(&widget);
        }
        self.notes_row
            .set_visible(self.notes.first_child().is_some());
        self.shown.replace(Some(shown));
    }

    /// The note that the computer is kept awake, with a button that ends it.
    fn awake_note(self: &Rc<Self>) -> Message {
        let end = gtk::Button::with_label(tr(msg!("Stop Keeping It Awake")));
        end.set_valign(gtk::Align::Center);
        let weak = Rc::downgrade(self);
        end.connect_clicked(move |end| {
            let Some(model) = weak.upgrade().and_then(|inner| inner.model.upgrade()) else {
                return;
            };
            end.set_sensitive(false);
            let settings = settings_of(&model);
            let (weak, end) = (weak.clone(), end.clone());
            glib::spawn_future_local(async move {
                let ended = gtk::gio::spawn_blocking(move || awake::set(false, || settings)).await;
                if let Ok(Err(error)) = ended {
                    model.emit_problem(&error.text().translated());
                }
                end.set_sensitive(true);
                if let Some(inner) = weak.upgrade() {
                    inner.probe();
                }
            });
        });
        message::line(
            message::Kind::Info,
            tr(msg!(
                "The computer is kept awake. Until you log out, it doesn't lock or turn off the \
                 screen on its own."
            )),
            &[&end],
        )
    }

    /// Why the idle handling that is on can't run: the settings as they are, else what the last
    /// start said.
    fn problem(&self, settings: &Settings, swaylock: bool) -> Option<String> {
        if idle::plan(settings, swaylock).is_none() {
            return Some(Problem::NothingToDo.text().translated());
        }
        // Settings changed since then still wait for swayidle to follow them.
        self.problem
            .borrow()
            .as_ref()
            .filter(|(followed, _)| followed == settings)
            .map(|(_, problem)| problem.text().translated())
    }
}

/// The note for what the notes show.
fn note_for(model: &Model, shown: &Shown) -> Option<gtk::Widget> {
    Some(match shown {
        Shown::External(line) => external_notice(model, line).upcast(),
        Shown::Foreign(foreign) => {
            let content = message::blocks(&[
                crate::widgets::text::wrapped(trf_rich(
                    msg!(
                        "swayidle already runs as process {pid}, started by a systemd unit or by hand. \
                     A second one would lock and turn off twice, so the settings here wait until \
                     it ends. Then turn them on here. It does this:"
                    ),
                    &[("pid", &foreign.pid)],
                ))
                .upcast_ref(),
                events_of(foreign.args.clone()).upcast_ref(),
            ]);
            message::framed(message::Kind::Warning, &content, &[]).upcast()
        }
        Shown::Runs => crate::widgets::text::dim(tr(RUNS)).upcast(),
        Shown::Problem(problem) => message::new(message::Kind::Error, problem).upcast(),
        Shown::Starts => crate::widgets::text::dim(tr(STARTS)).upcast(),
        // Its button needs the section.
        Shown::Awake | Shown::Nothing => return None,
    })
}

/// `seconds` in minutes where they are whole minutes, else in seconds.
fn time(seconds: u64) -> String {
    if seconds.is_multiple_of(60) {
        // TRANSLATORS: A time without input, such as "5 min".
        trf(msg!("{minutes} min"), &[("minutes", &(seconds / 60))])
    } else {
        // TRANSLATORS: A time without input, such as "90 s".
        trf(msg!("{seconds} s"), &[("seconds", &seconds)])
    }
}

/// What `event` does, in words; the commands are the user's, shown as written.
fn event_text(event: &Event) -> Rich {
    match event {
        Event::Timeout {
            seconds,
            command,
            resume: None,
        } => trf_rich(
            msg!("After {time} without input: {command}"),
            &[("time", &time(*seconds)), ("command", command)],
        ),
        Event::Timeout {
            seconds,
            command,
            resume: Some(resume),
        } => trf_rich(
            msg!("After {time} without input: {command}. At the next input: {resume_command}"),
            &[
                ("time", &time(*seconds)),
                ("command", command),
                ("resume_command", resume),
            ],
        ),
        Event::BeforeSleep(command) => {
            trf_rich(msg!("Before sleep: {command}"), &[("command", command)])
        }
        Event::AfterResume(command) => {
            trf_rich(msg!("After waking up: {command}"), &[("command", command)])
        }
        Event::Lock(command) => trf_rich(
            msg!("When the session is locked: {command}"),
            &[("command", command)],
        ),
        Event::Unlock(command) => trf_rich(
            msg!("When the session is unlocked: {command}"),
            &[("command", command)],
        ),
        Event::IdleHint(seconds) => trf_rich(
            msg!("Tells logind it is idle after {time}"),
            &[("time", &time(*seconds))],
        ),
    }
}

/// The events of a swayidle with the arguments `args`, read-only: a line each, and the config
/// it reads. They are read off the main loop (the config is a file).
fn events_of(args: Vec<String>) -> gtk::Box {
    let list = message::lines(&[]);
    let weak = list.downgrade();
    glib::spawn_future_local(async move {
        let Ok(plan) = gtk::gio::spawn_blocking(move || handover::plan_of(&args)).await else {
            return;
        };
        let Some(list) = weak.upgrade() else {
            return;
        };
        if plan.events.is_empty() {
            list.append(&crate::widgets::text::dim(tr(msg!("It names no events"))));
        }
        for event in &plan.events {
            let label = crate::widgets::text::wrapped(event_text(event));
            label.add_css_class(style::DIM);
            list.append(&label);
        }
        if let Some(config) = &plan.config {
            list.append(&crate::widgets::text::dim(trf_rich(
                msg!("It reads {file} too"),
                &[("file", &tilde(config))],
            )));
        }
    });
    list
}

/// The notice about a line of the user's config that starts swayidle: what it does, read-only,
/// and how to hand over, with a button that opens the line in the editor.
fn external_notice(model: &Model, line: &StartLine) -> Message {
    let place = format!("{}:{}", tilde(&line.file), line.number);
    let text = crate::widgets::text::wrapped(trf_rich(
        // TRANSLATORS: {place} is a file and line such as ~/.config/sway/config:12.
        msg!(
            "Your sway config starts its own swayidle at {place}. A second one would lock and turn \
             off twice, so the settings here are off. It does this:"
        ),
        &[("place", &place)],
    ));
    let open = crate::editor::button(model, &line.file, Some(line.number));
    let steps = message::steps(&[
        message::step(
            message::Marker::Number(1),
            &[crate::widgets::text::wrapped(trf_rich(
                msg!("Open {place}, your sway config, at the line."),
                &[("place", &place)],
            ))
            .upcast_ref()],
            Some(open.upcast_ref()),
        ),
        message::step(
            message::Marker::Number(2),
            &[
                crate::widgets::text::wrapped(tr(msg!(
                    "Remove that line, or put # in front of it:"
                )))
                .upcast_ref(),
                crate::widgets::CopyBlock::line(&line.text)
                    .widget()
                    .upcast_ref(),
            ],
            None,
        ),
        message::step(
            message::Marker::Number(3),
            &[crate::widgets::text::wrapped(tr(msg!(
                "Save the file, then log out and back in, because a reload of sway leaves the \
                 swayidle that runs. Then turn on “Lock and turn off automatically” here."
            )))
            .upcast_ref()],
            None,
        ),
    ]);
    let content = message::blocks(&[
        text.upcast_ref(),
        events_of(line.args.clone()).upcast_ref(),
        crate::widgets::text::wrapped(tr_rich(msg!("To set it up here, edit a line of that file")))
            .upcast_ref(),
        steps.upcast_ref(),
    ]);
    message::framed(message::Kind::Warning, &content, &[])
}
