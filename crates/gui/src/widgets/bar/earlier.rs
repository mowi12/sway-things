// SPDX-FileCopyrightText: 2027 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! _Earlier Bars…_: the bars of the history ([`sway_things_core::bar::earlier`]) in a
//! dialog, each with _Restore_. It sets the bar up with the program that showed it, as the dialog of
//! the bar program does ([`setup::set_up`]), so it waits to be kept and Ctrl+Z takes it back.
//!
//! The history is read off the main loop.

use std::rc::{Rc, Weak};

use gtk::prelude::*;
use gtk::{gio, glib};
use sway_things_core::bar::Backend;
use sway_things_core::bar::earlier::{Earlier, earlier};
use sway_things_core::bar::preview::UserCss;
use sway_things_core::bar::style::extra_css_active;
use sway_things_core::home::tilde;
use sway_things_core::registry::{Value, bar as keys};
use sway_things_core::state::{State, StateError, local_time};
use sway_things_ui::{Busy, Empty, PictureRow};

use super::preview::value_in;
use super::setup::{self, Program};
use super::{Ctx, picker};
use crate::i18n::{Msg, MsgPlural, msg, msg_plural, ntrf, tr, trf};
use crate::widgets::{list, placeholder, text};

/// When a bar was last in use.
const UNTIL: Msg = msg!("Until {time}");
/// A bar of Waybar's, with how many items it shows.
const WAYBAR: MsgPlural = msg_plural!("Waybar, {count} item", "Waybar, {count} items");
/// A bar whose program is missing.
const NO_WAYBAR: Msg = msg!("{bar}. Install Waybar to use this bar again.");
/// A bar whose stylesheet of the user's is gone.
const NO_STYLESHEET: Msg = msg!("{bar}. Your stylesheet {file} can’t be read.");

/// An earlier bar with what its picture is made of.
struct Entry {
    bar: Earlier,
    /// The settings with this bar set up, at the top.
    state: State,
    /// Its stylesheet of the user's, if that is on.
    user_css: Option<UserCss>,
}

/// Reads the earlier bars of `state`.
///
/// # Blocking
///
/// Reads the history and the stylesheets of the user's that the bars name.
fn read(state: &State) -> Result<Vec<Entry>, StateError> {
    let bars = earlier(state)?;
    Ok(bars
        .into_iter()
        .map(|bar| {
            let state = bar.setup.on_card(state);
            let user_css = extra_css_active(&state).and_then(|_| UserCss::read(&state));
            Entry {
                bar,
                state,
                user_css,
            }
        })
        .collect())
}

/// Opens the dialog over the window of `anchor`, the button of the page.
pub fn open(ctx: &Rc<Ctx>, anchor: &gtk::Widget) {
    let Some(state) = ctx.model().state() else {
        return;
    };
    let window = super::dialog::window(anchor, tr(msg!("Earlier Bars")), 640, 600);
    window.add_css_class("st-earlier-bars");
    window.set_titlebar(Some(&gtk::HeaderBar::new()));
    let content = gtk::Box::new(gtk::Orientation::Vertical, 14);
    content.add_css_class("st-bar-dialog-content");
    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&content)
        .vexpand(true)
        .build();
    window.set_child(Some(&scroller));
    let busy = Busy::default();
    busy.set_halign(gtk::Align::Center);
    content.append(&busy);
    window.present();
    let (ctx, anchor) = (Rc::downgrade(ctx), anchor.clone());
    glib::spawn_future_local(glib::clone!(
        #[weak]
        window,
        #[weak]
        content,
        async move {
            let found = gio::spawn_blocking(move || read(&state)).await;
            content.remove(&busy);
            match found {
                Ok(Ok(entries)) if entries.is_empty() => content.append(&none_yet()),
                Ok(Ok(entries)) => fill(&ctx, &anchor, &window, &content, entries),
                Ok(Err(error)) => content.append(&failed(&error.text().translated())),
                Err(_) => content.append(&failed("")),
            }
        }
    ));
}

/// Shown while there is no bar to go back to.
fn none_yet() -> Empty {
    placeholder::new(
        "document-open-recent-symbolic",
        tr(msg!("No earlier bars yet")),
        tr(msg!(
            "A bar is listed here once you used it for 10 minutes or replaced it with another one"
        )),
    )
}

/// Shown where the history can't be read, which `why` explains.
fn failed(why: &str) -> Empty {
    placeholder::failed(tr(msg!("Couldn’t read the earlier bars")), why)
}

/// Lists `entries` in `content`.
fn fill(
    ctx: &Weak<Ctx>,
    anchor: &gtk::Widget,
    window: &gtk::Window,
    content: &gtk::Box,
    entries: Vec<Entry>,
) {
    let Some(strong) = ctx.upgrade() else { return };
    content.append(&text::dim(tr(msg!(
        "The last bars you used for a while or replaced"
    ))));
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
    list::card(&rows, list::Card::Regular);
    rows.add_css_class("st-earlier-bars-list");
    let installed = strong.model().bar().installed();
    for entry in entries {
        let usable = entry.bar.program != Backend::Waybar || installed;
        let restore = gtk::Button::with_label(tr(msg!("Restore")));
        let row = PictureRow::new(
            &trf(UNTIL, &[("time", &local_time(entry.bar.until))]),
            &described(&entry, usable),
            &restore,
        );
        row.set_sensitive(usable);
        rows.append(&row);
        let bar = Rc::new(entry.bar.clone());
        let (ctx, anchor) = (Weak::clone(ctx), anchor.clone());
        restore.connect_clicked(glib::clone!(
            #[weak]
            window,
            #[weak]
            rows,
            move |_| {
                let (ctx, anchor, bar) = (Weak::clone(&ctx), anchor.clone(), Rc::clone(&bar));
                // One at a time.
                rows.set_sensitive(false);
                glib::spawn_future_local(async move {
                    if restore_bar(&ctx, &anchor, &window, &bar).await {
                        window.close();
                    } else {
                        rows.set_sensitive(true);
                    }
                });
            }
        ));
    }
    content.append(&rows);
}

/// What `entry` is in words: its program and, for Waybar, its items, and why it isn't `usable` or
/// looks otherwise now.
fn described(entry: &Entry, usable: bool) -> String {
    let bar = if entry.bar.program == Backend::Swaybar {
        tr(msg!("swaybar")).to_owned()
    } else {
        let count = lanes(&entry.state).iter().map(Vec::len).sum::<usize>();
        ntrf(WAYBAR, count, &[("count", &count)])
    };
    if !usable {
        return trf(NO_WAYBAR, &[("bar", &bar)]);
    }
    match &entry.user_css {
        Some(css) if !css.is_read() && entry.bar.program == Backend::Waybar => trf(
            NO_STYLESHEET,
            &[("bar", &bar), ("file", &tilde(css.path()))],
        ),
        _ => bar,
    }
}

/// The items of the bar `state` sets up: at the start, in the center and at the end.
fn lanes(state: &State) -> [Vec<String>; 3] {
    [
        keys::MODULES_LEFT,
        keys::MODULES_CENTER,
        keys::MODULES_RIGHT,
    ]
    .map(|key| match value_in(state, key) {
        Some(Value::List(items)) => items,
        _ => Vec::new(),
    })
}

/// Sets `bar` up, with the scripts its items run back in their place; whether it did. What went
/// wrong is said in a dialog over the window of `anchor`, which stays.
async fn restore_bar(
    ctx: &Weak<Ctx>,
    anchor: &gtk::Widget,
    window: &gtk::Window,
    bar: &Earlier,
) -> bool {
    let Some(ctx) = ctx.upgrade() else {
        return false;
    };
    for template in &bar.setup.templates {
        if picker::install(&ctx, anchor, template).await.is_none() {
            return false;
        }
    }
    // Closed meanwhile: the user changed their mind.
    if !window.is_visible() || ctx.model().bar().trial().is_some() {
        return false;
    }
    let program = match bar.program {
        Backend::Waybar => Program::Waybar,
        Backend::Swaybar => Program::Swaybar,
        Backend::None => return false,
    };
    setup::set_up(&ctx, program, Some(bar.setup.clone()));
    true
}

#[cfg(test)]
mod tests {
    use std::time::UNIX_EPOCH;

    use sway_things_core::bar::Modules;
    use sway_things_core::bar::fresh::Setup;
    use sway_things_core::paths::Paths;
    use sway_things_core::registry::Registry;

    use super::*;

    /// A bar of `program` with `values`, as the dialog lists it.
    fn entry(program: Backend, values: Vec<(&'static str, Value)>) -> Entry {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path(), &dir.path().join("state"), "laptop").unwrap();
        let setup = Setup::of(values, Modules::default());
        let state = setup.on_card(&State::load(Registry::builtin(), paths));
        let user_css = extra_css_active(&state).and_then(|_| UserCss::read(&state));
        let bar = Earlier {
            until: UNIX_EPOCH,
            program,
            setup,
        };
        Entry {
            bar,
            state,
            user_css,
        }
    }

    #[test]
    fn a_bar_says_what_it_is_and_why_it_cannot_be_used() {
        let items = |names: &[&str]| Value::List(names.iter().map(ToString::to_string).collect());
        let lanes = vec![
            (keys::MODULES_LEFT, items(&["sway/workspaces"])),
            (keys::MODULES_CENTER, items(&[])),
            (keys::MODULES_RIGHT, items(&["clock", "tray"])),
        ];
        let waybar = entry(Backend::Waybar, lanes.clone());
        assert_eq!(described(&waybar, true), "Waybar, 3 items");
        assert_eq!(
            described(&waybar, false),
            "Waybar, 3 items. Install Waybar to use this bar again."
        );
        assert_eq!(
            described(&entry(Backend::Swaybar, lanes.clone()), true),
            "swaybar"
        );
        // Its stylesheet is gone; one that is off doesn't matter.
        let css = (keys::EXTRA_CSS, Value::Text("/nowhere/mine.css".to_owned()));
        let gone = [lanes.clone(), vec![css.clone()]].concat();
        assert_eq!(
            described(&entry(Backend::Waybar, gone.clone()), true),
            "Waybar, 3 items. Your stylesheet /nowhere/mine.css can’t be read."
        );
        let off = [gone, vec![(keys::EXTRA_CSS_ON, Value::Bool(false))]].concat();
        assert_eq!(
            described(&entry(Backend::Waybar, off), true),
            "Waybar, 3 items"
        );
    }

    #[test]
    fn a_picture_shows_the_bar_at_the_top() {
        let left = (keys::POSITION, Value::Choice("left".to_owned()));
        let bar = entry(Backend::Waybar, vec![left]);
        assert_eq!(
            value_in(&bar.state, keys::POSITION),
            Some(Value::Choice("top".to_owned()))
        );
    }
}
