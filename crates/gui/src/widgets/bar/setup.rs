// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The one place a bar is set up in: _Set Up a Bar…_ (or _Change…_) of the card asks for the
//! program and, for Waybar, what to start with: the bar set up here before, a new one
//! ([`sway_things_core::bar::fresh`]), or the user's own Waybar config, which is only read
//! ([`sway_things_core::bar::import`]). While a bar is set up here, the user's own bar is a choice
//! too.
//!
//! What it does with the bars there are is said below the choices. Where the user's sway config
//! starts a bar of theirs that ours can show in place of, it does. Another bar waits to be kept
//! ([`crate::model::BarTrial`]) if it shows right away; going back to the user's own never asks. Switching the program drops nothing: every setting stays saved.

use std::rc::Rc;

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use sway_things_core::bar::fresh::{self, Setup, fresh};
use sway_things_core::bar::{Modules, import, process};
use sway_things_core::home::tilde;
use sway_things_core::i18n::Text;
use sway_things_core::registry::{Value, bar as keys};
use sway_things_ui::Radio;

use super::preview::item_title;
use super::{Ctx, picker};
use crate::i18n::{Msg, msg, msg_plural, ntrf, tr, trf};
use crate::model::{BarBefore, BarChange};
use crate::widgets::dialog::tell;
use crate::widgets::{install, list, message, text};

/// The version of Waybar that is installed.
const INSTALLED: Msg = msg!("Installed: Waybar {version}");
/// What swaybar won't show.
const SWAYBAR_DROPS: Msg = msg!(
    "Not shown by swaybar: {items}, islands, transparency, rounded corners and the space around \
     the bar. They stay saved for when you switch back."
);

/// A bar program, or the user's own bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Program {
    /// Waybar with the files of Sway Things.
    Waybar,
    /// sway's own bar.
    Swaybar,
    /// Whatever the user's sway config starts.
    Own,
}

impl Program {
    /// The program set up now.
    pub fn current(ctx: &Ctx) -> Self {
        match ctx.value(keys::BACKEND) {
            Some(Value::Choice(id)) if id == "waybar" => Self::Waybar,
            Some(Value::Choice(id)) if id == "swaybar" => Self::Swaybar,
            _ => Self::Own,
        }
    }

    /// The value of [`keys::BACKEND`] for it.
    fn id(self) -> &'static str {
        match self {
            Self::Waybar => "waybar",
            Self::Swaybar => "swaybar",
            Self::Own => "none",
        }
    }

    /// What it is called.
    pub fn title(self) -> &'static str {
        tr(match self {
            Self::Waybar => msg!("Waybar"),
            Self::Swaybar => msg!("swaybar"),
            Self::Own => msg!("Your own bar"),
        })
    }

    fn description(self) -> &'static str {
        tr(match self {
            Self::Waybar => {
                msg!("Many items, icons, tooltips, click actions and full styling")
            }
            Self::Swaybar => msg!(
                "Built into sway and very light. Text only: the workspaces, the binding mode and \
                 the text of a status program, with little styling."
            ),
            Self::Own => msg!("Whatever bar your sway config starts, just as it sets it up"),
        })
    }
}

/// What Waybar starts with.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Start {
    /// The bar set up here before.
    Kept,
    /// A new one.
    Fresh,
    /// The user's own Waybar config.
    Import(import::Found),
}

impl Start {
    /// What there is to start with, the one to suggest first.
    fn all(ctx: &Ctx) -> Vec<Self> {
        let bar = ctx.model().bar();
        let modules = bar.modules().and_then(Result::ok);
        let is_set_up = Program::current(ctx) == Program::Waybar
            || ctx
                .model()
                .state()
                .is_some_and(|state| fresh::is_set_up(&state, modules.as_ref()));
        let mut all = Vec::new();
        if is_set_up {
            all.push(Self::Kept);
        }
        all.push(Self::Fresh);
        all.extend(bar.own_config().map(Self::Import));
        all
    }

    fn title(&self) -> &'static str {
        tr(match self {
            Self::Kept => msg!("The bar set up here"),
            Self::Fresh => msg!("A new bar"),
            Self::Import(_) => msg!("Your Waybar config"),
        })
    }

    fn description(&self) -> String {
        match self {
            Self::Kept => tr(msg!("As you left it on this page")).to_owned(),
            Self::Fresh => tr(msg!(
                "Workspaces, the date and time, volume, network, battery and tray in one simple bar"
            ))
            .to_owned(),
            Self::Import(found) => trf(
                msg!("A copy of the items, options and style in {file}. The file stays as it is."),
                &[("file", &tilde(&found.config))],
            ),
        }
    }
}

/// Whether Sway Things' waybar would show in place of a bar of the user's that shows now.
pub fn replaces_own(ctx: &Ctx) -> bool {
    !ctx.model().bar().takeable().is_empty()
        && (Program::current(ctx) != Program::Waybar || ctx.list(keys::TAKE_OVER).is_empty())
}

/// A row of radio buttons with a title and a description each, which a click anywhere on it picks.
struct Choices<T> {
    list: gtk::ListBox,
    choices: Vec<(T, Radio)>,
}

impl<T: Clone + 'static> Choices<T> {
    /// No choices yet, called `name` for screen readers.
    fn new(name: &str) -> Self {
        let list = list::section_list(name);
        list.set_accessible_role(gtk::AccessibleRole::RadioGroup);
        Self {
            list,
            choices: Vec::new(),
        }
    }

    /// Adds `value` with `title` and `description`; returns the box of its texts.
    fn add(&mut self, value: T, title: &str, description: &str, active: bool) -> gtk::Box {
        let radio = Radio::new("", self.choices.first().map(|(_, radio)| radio));
        radio.set_active(active);
        radio.set_valign(gtk::Align::Start);
        radio.update_property(&[
            gtk::accessible::Property::Label(title),
            gtk::accessible::Property::Description(description),
        ]);
        let texts = gtk::Box::new(gtk::Orientation::Vertical, 2);
        texts.set_hexpand(true);
        let heading = gtk::Label::new(Some(title));
        heading.set_xalign(0.0);
        heading.add_css_class("heading");
        texts.append(&heading);
        texts.append(&text::dim(description));
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        line.add_css_class("st-bar-choice");
        line.append(&radio);
        line.append(&texts);
        let click = gtk::GestureClick::new();
        let picked = radio.downgrade();
        click.connect_released(move |_, _, _, _| {
            if let Some(radio) = picked.upgrade() {
                radio.set_active(true);
            }
        });
        line.add_controller(click);
        self.list.append(&list::list_row(&line));
        self.choices.push((value, radio));
        texts
    }

    /// The one picked.
    fn picked(&self) -> Option<T> {
        self.choices
            .iter()
            .find(|(_, radio)| radio.is_active())
            .map(|(value, _)| value.clone())
    }

    /// Calls `picked` whenever another one is.
    fn connect(&self, picked: &Rc<dyn Fn()>) {
        // The only one is no choice, just what is picked.
        if let [(_, only)] = self.choices.as_slice() {
            only.set_visible(false);
        }
        for (_, radio) in &self.choices {
            let picked = Rc::clone(picked);
            radio.connect_toggled(move |radio| {
                if radio.is_active() {
                    picked();
                }
            });
        }
    }
}

/// The dialog's parts that follow the choices.
struct Dialog {
    ctx: std::rc::Weak<Ctx>,
    window: glib::WeakRef<gtk::Window>,
    programs: Choices<Program>,
    starts: Choices<Start>,
    /// What to start with, shown for Waybar.
    start: gtk::Box,
    summary: gtk::Label,
    confirm: gtk::Button,
}

/// Opens the dialog over the window of `anchor`.
pub fn open(ctx: &Rc<Ctx>, anchor: &gtk::Widget) {
    let window = super::dialog::window(anchor, tr(msg!("Set Up a Bar")), 560, -1);
    window.set_resizable(false);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 14);
    content.add_css_class("st-bar-dialog-content");
    let heading = gtk::Label::new(Some(tr(msg!("Which bar should show?"))));
    heading.add_css_class("title-2");
    text::wrap(&heading);
    heading.set_accessible_role(gtk::AccessibleRole::Heading);
    content.append(&heading);

    let now = Program::current(ctx);
    let installed = ctx.model().bar().installed();
    let mut programs = Choices::new(tr(msg!("Bar Program")));
    for program in [Program::Waybar, Program::Swaybar, Program::Own] {
        // Without a bar set up here, theirs is what shows already.
        if program == Program::Own && now == Program::Own {
            continue;
        }
        let suggested = if now == Program::Own {
            Program::Waybar
        } else {
            now
        };
        let texts = programs.add(
            program,
            program.title(),
            program.description(),
            program == suggested,
        );
        if program == Program::Waybar {
            texts.append(&version(installed));
            if !installed {
                for part in install::parts("waybar") {
                    texts.append(&part);
                }
            }
        }
    }
    content.append(&programs.list);

    let start = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let label = gtk::Label::new(Some(tr(msg!("Start with"))));
    label.set_xalign(0.0);
    label.add_css_class("heading");
    start.append(&label);
    let mut starts = Choices::new(tr(msg!("Start with")));
    for (index, choice) in Start::all(ctx).into_iter().enumerate() {
        let (title, description) = (choice.title(), choice.description());
        starts.add(choice, title, &description, index == 0);
    }
    start.append(&starts.list);
    content.append(&start);

    let summary = text::wrapped("");
    content.append(&message::framed(message::Kind::Info, &summary, &[]));
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label(tr(msg!("Cancel")));
    let closing = window.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(window) = closing.upgrade() {
            window.close();
        }
    });
    let confirm = gtk::Button::new();
    confirm.add_css_class("suggested-action");
    buttons.append(&cancel);
    buttons.append(&confirm);
    content.append(&buttons);
    window.set_child(Some(&content));
    window.set_default_widget(Some(&confirm));

    let dialog = Rc::new(Dialog {
        ctx: Rc::downgrade(ctx),
        window: window.downgrade(),
        programs,
        starts,
        start,
        summary,
        confirm: confirm.clone(),
    });
    let update: Rc<dyn Fn()> = {
        let dialog = Rc::downgrade(&dialog);
        Rc::new(move || {
            if let Some(dialog) = dialog.upgrade() {
                dialog.update();
            }
        })
    };
    update();
    dialog.programs.connect(&update);
    dialog.starts.connect(&update);
    if let Some((_, radio)) = dialog
        .programs
        .choices
        .iter()
        .find(|(_, radio)| radio.is_active())
    {
        GtkWindowExt::set_focus(&window, Some(radio));
    }
    confirm.connect_clicked(move |_| dialog.confirm());
    window.present();
}

/// Whether Waybar is `installed`, with its version once that is known.
fn version(installed: bool) -> gtk::Label {
    let label = text::wrapped(tr(if installed {
        msg!("Installed")
    } else {
        msg!("Not installed")
    }));
    label.add_css_class("st-row-detail");
    if installed {
        let shown = label.downgrade();
        glib::spawn_future_local(async move {
            if let Ok(Some(found)) = gio::spawn_blocking(process::version).await
                && let Some(label) = shown.upgrade()
            {
                label.set_text(&trf(INSTALLED, &[("version", &found)]));
            }
        });
    }
    label
}

impl Dialog {
    /// The program picked and, for Waybar, what to start with.
    fn picked(&self) -> (Program, Start) {
        (
            self.programs.picked().unwrap_or(Program::Own),
            self.starts.picked().unwrap_or(Start::Fresh),
        )
    }

    /// Follows the choices: what Waybar starts with, what happens, and the button.
    fn update(&self) {
        let Some(ctx) = self.ctx.upgrade() else {
            return;
        };
        let (program, start) = self.picked();
        self.start.set_visible(program == Program::Waybar);
        self.summary.set_text(&what_happens(&ctx, program, &start));
        self.confirm.set_label(tr(if is_now(&ctx, program, &start) {
            msg!("Keep")
        } else {
            match program {
                Program::Waybar => msg!("Use Waybar"),
                Program::Swaybar => msg!("Use swaybar"),
                Program::Own => msg!("Use My Own Bar"),
            }
        }));
        // Nothing could show in place of the user's bar yet.
        self.confirm.set_sensitive(
            program != Program::Waybar || ctx.model().bar().installed() || !replaces_own(&ctx),
        );
    }

    /// Sets up what is picked and closes the dialog, or says why it can't.
    fn confirm(self: &Rc<Self>) {
        let (Some(ctx), Some(window)) = (self.ctx.upgrade(), self.window.upgrade()) else {
            return;
        };
        let (program, start) = self.picked();
        if is_now(&ctx, program, &start) {
            window.close();
            return;
        }
        if program != Program::Waybar || start == Start::Kept {
            set_up(&ctx, program, None);
            window.close();
            return;
        }
        self.confirm.set_sensitive(false);
        let dialog = Rc::clone(self);
        glib::spawn_future_local(async move {
            match dialog.bar_of(&ctx, start).await {
                Ok(Some((setup, notes))) => {
                    set_up(&ctx, Program::Waybar, Some(setup));
                    ctx.model().bar().set_import_notes(notes);
                    window.close();
                }
                // Said already.
                Ok(None) => dialog.update(),
                Err(error) => {
                    tell(Some(&window), &error.translated(), "");
                    dialog.update();
                }
            }
        });
    }

    /// The bar of `start`, with what couldn't be taken over; its files are in place. `None` if
    /// they couldn't be written, which is said.
    async fn bar_of(
        &self,
        ctx: &Rc<Ctx>,
        start: Start,
    ) -> Result<Option<(Setup, Vec<String>)>, Text> {
        let bar = ctx.model().bar();
        // Definitions that can't be read aren't written over.
        let modules = match bar.modules() {
            Some(modules) => modules.map_err(|error| error.text())?,
            None => Modules::default(),
        };
        if let Start::Import(found) = start {
            let read = gio::spawn_blocking(move || import::read_on_disk(&found)).await;
            let imported = match read {
                Ok(read) => read.map_err(|error| error.text())?,
                Err(_) => return Ok(None),
            };
            let notes = imported.notes.iter().map(Text::translated).collect();
            return Ok(Some((Setup::of(imported.values, imported.modules), notes)));
        }
        let Some(files) = bar.waybar_files() else {
            return Ok(None);
        };
        let setup = fresh(&ctx.present(), ctx.daemon(), &modules, &files);
        for template in &setup.templates {
            if picker::install(ctx, self.confirm.upcast_ref(), template)
                .await
                .is_none()
            {
                return Ok(None);
            }
        }
        Ok(Some((setup, Vec::new())))
    }
}

/// Whether `program` with `start` is what shows now.
fn is_now(ctx: &Ctx, program: Program, start: &Start) -> bool {
    program == Program::current(ctx)
        && (program != Program::Waybar || (*start == Start::Kept && !replaces_own(ctx)))
}

/// What comes back unless the bar of `program` is kept; `None` where nothing asks.
fn asks(ctx: &Ctx, program: Program) -> Option<BarBefore> {
    let replaces = program == Program::Waybar && replaces_own(ctx);
    let bar = ctx.model().bar();
    if program == Program::Own || !(replaces || bar.shows_at_once(program == Program::Swaybar)) {
        None
    } else if replaces {
        Some(BarBefore::Own)
    } else if Program::current(ctx) == Program::Own {
        Some(BarBefore::Nothing)
    } else {
        Some(BarBefore::Here)
    }
}

/// Has `program` show the bar, `setup` where another one than the bar set up here. It waits to be
/// kept where it can show right away.
pub(super) fn set_up(ctx: &Ctx, program: Program, setup: Option<Setup>) {
    let bar = ctx.model().bar();
    let asks = asks(ctx, program);
    let mut change = BarChange::default();
    if let Some(setup) = setup {
        change.values = setup.values;
        change.modules = Some(setup.modules);
    }
    let replaces = program == Program::Waybar && replaces_own(ctx);
    if replaces {
        change
            .values
            .push((keys::TAKE_OVER, Some(Value::List(bar.takeable()))));
    } else if program != Program::Waybar && !ctx.list(keys::TAKE_OVER).is_empty() {
        // Theirs shows again.
        change.values.push((keys::TAKE_OVER, None));
    }
    change
        .values
        .push((keys::BACKEND, Some(Value::Choice(program.id().to_owned()))));
    let names: Vec<&'static str> = change.values.iter().map(|(key, _)| *key).collect();
    let before = BarChange {
        values: ctx.snapshot(&names),
        modules: change
            .modules
            .is_some()
            .then(|| bar.modules().and_then(Result::ok))
            .flatten(),
    };
    if asks.is_some() {
        // The page remembers what was before once the new one is kept.
        bar.try_out(change, before);
    } else {
        ctx.remember_with(before.values, before.modules);
        bar.replace(change);
    }
}

/// What setting up `program` with `start` does with the bars there are, in words.
fn what_happens(ctx: &Ctx, program: Program, start: &Start) -> String {
    if is_now(ctx, program, start) {
        return tr(msg!("This bar is set up now")).to_owned();
    }
    let mut said = Vec::new();
    match program {
        Program::Swaybar => {
            said.push(
                tr(msg!(
                    "Kept: the position (top or bottom), height, font and colors, and the \
                     workspaces."
                ))
                .to_owned(),
            );
            said.push(trf(SWAYBAR_DROPS, &[("items", &dropped(ctx))]));
        }
        Program::Own => said.push(
            tr(msg!(
                "Your own bar shows again, exactly as your sway config sets it up. The bar set up \
                 here stays saved."
            ))
            .to_owned(),
        ),
        Program::Waybar => {
            if replaces_own(ctx) {
                said.push(
                    tr(msg!(
                        "It shows in place of your own bar. Your sway config and your own Waybar \
                         config stay as they are."
                    ))
                    .to_owned(),
                );
            } else if !ctx.model().bar().installed() {
                said.push(tr(msg!("The bar starts once Waybar is installed.")).to_owned());
            } else if Program::current(ctx) != Program::Waybar {
                said.push(tr(msg!("Sway Things starts Waybar with files of its own.")).to_owned());
            }
            let kept = Start::all(ctx).contains(&Start::Kept);
            if *start != Start::Kept && kept {
                said.push(tr(msg!("It replaces the bar set up here before.")).to_owned());
            }
        }
    }
    if let Some(before) = asks(ctx, program) {
        said.push(trf(
            match before {
                BarBefore::Own => msg!(
                    "If you don't choose “Keep” within {seconds} seconds, your own bar comes back."
                ),
                BarBefore::Here => msg!(
                    "If you don't choose “Keep” within {seconds} seconds, the bar from before \
                     comes back."
                ),
                BarBefore::Nothing => {
                    msg!("If you don't choose “Keep” within {seconds} seconds, it goes away again.")
                }
            },
            &[("seconds", &ctx.model().bar().keeps_for().as_secs())],
        ));
    }
    said.join(" ")
}

/// The items of the bar swaybar can't show, the first few by name.
fn dropped(ctx: &Ctx) -> String {
    let modules = ctx
        .model()
        .bar()
        .modules()
        .and_then(Result::ok)
        .unwrap_or_default();
    let items: Vec<String> = super::lanes::LANES
        .iter()
        .flat_map(|(lane, _)| ctx.list(lane))
        .filter(|name| !matches!(name.as_str(), "sway/workspaces" | "sway/mode"))
        .map(|name| item_title(&modules, &name))
        .collect();
    if items.is_empty() {
        tr(msg!("no items")).to_owned()
    } else if items.len() > 4 {
        ntrf(
            msg_plural!(
                "{first} and {count} more item",
                "{first} and {count} more items"
            ),
            items.len() - 3,
            &[
                ("first", &items[..3].join(", ")),
                ("count", &(items.len() - 3)),
            ],
        )
    } else {
        items.join(", ")
    }
}
