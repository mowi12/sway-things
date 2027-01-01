// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The indicators of a row: the badges, the reset button and machine toggle, the conflict with
//! the user's config and its popover, and the note under the row.
use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use sway_things_core::conflict::{Report, UserLine};
use sway_things_core::helpers::Lack;
use sway_things_core::outputs;
use sway_things_core::paths::Layer;
use sway_things_core::registry::{Apply, Scope};
use sway_things_core::view::{Locked, SettingView, Source};

use super::super::device_selector::all_of_type;
use super::SettingRow;
use crate::i18n::{Rich, msg, tr, tr_rich, trf, trf_rich};
use crate::model::Model;
use crate::style;
use crate::widgets::{install, values};
use sway_things_core::registry::Setting;
use sway_things_core::state::State;
use sway_things_ui::badge::{self, Look};

/// The note under the line: where the value comes from, or why it can't be changed. For one
/// `device` without a value of its own, that it is the value of all devices of the type.
pub(super) fn note(view: &SettingView, setting: &Setting, device: Option<&str>) -> Rich {
    let mut parts = Vec::new();
    match (&view.source, setting.scope(), device) {
        (Source::Config { file, line }, _, _) => {
            parts.push(trf_rich(
                msg!("From {file}:{line}"),
                &[("file", &tilde(file)), ("line", line)],
            ));
        }
        (
            Source::Stored { for_type: true, .. } | Source::Default,
            Scope::PerDevice(kind),
            Some(_),
        ) => {
            parts.push(trf_rich(
                msg!("Same as {devices}"),
                &[("devices", &all_of_type(kind))],
            ));
        }
        (Source::Stored { for_type: true, .. }, Scope::PerOutput, Some(_)) => {
            parts.push(tr_rich(msg!("Same as all displays")));
        }
        // Where sway picks a value itself: the mode, the place and the scale of an output.
        (Source::Session, _, _)
            if matches!(
                setting.key(),
                outputs::MODE | outputs::POSITION | outputs::SCALE
            ) =>
        {
            parts.push(tr_rich(msg!("Chosen by sway")));
        }
        _ => {}
    }
    // The setting this one needs (Turn on “Blur” first). What the compositor lacks is a badge,
    // and the include line is explained once for the whole window, not on every row.
    if let Some(Locked::Needs(text)) = &view.locked {
        parts.push(text.rich());
    }
    if let Some(other) = &view.changed_elsewhere {
        parts.push(trf_rich(
            msg!(
                "Apps use {value} now, set by another tool. Sway Things sets its own again when \
                 sway starts or reloads."
            ),
            &[("value", &values::value_text(setting, other))],
        ));
    }
    join(parts)
}

/// `parts` one after the other, with " · " between them.
pub(super) fn join(parts: impl IntoIterator<Item = Rich>) -> Rich {
    let mut joined = Rich::default();
    for (index, part) in parts.into_iter().enumerate() {
        if index > 0 {
            joined.push(" \u{b7} ", false);
        }
        joined.append(&part, false);
    }
    joined
}

/// How a line of the user's config conflicts with the stored value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Conflict {
    /// It comes after the generated files and decides.
    Wins,
    /// It is for one input device and decides for it again at login.
    BackAtLogin,
    /// It comes before them and is no longer in effect.
    Overridden,
}

/// The line of the user's config that conflicts with a stored value in `report`: the one that
/// wins over it, else the last one that comes back at login, else the last one it made dead.
pub(super) fn conflict_line<'a>(
    report: &'a Report,
    state: &State,
) -> Option<(Conflict, &'a UserLine)> {
    report
        .overriding()
        .map(|line| (Conflict::Wins, line))
        .or_else(|| {
            report
                .back_at_login(state)
                .last()
                .map(|line| (Conflict::BackAtLogin, line))
        })
        .or_else(|| {
            report
                .overridden()
                .last()
                .map(|line| (Conflict::Overridden, line))
        })
}

/// A badge under the line: an icon and a text. One that needs attention is marked as such, with
/// the warning sign unless it has an icon of its own.
pub(super) fn badge(icon: Option<&str>, text: &str, attention: bool) -> gtk::Box {
    let look = if attention {
        Look::Attention
    } else {
        Look::Outline
    };
    let badge = badge::badge(text, icon, look);
    badge.set_margin_top(2);
    badge
}

/// `path` with the home directory written as `~`.
pub(crate) fn tilde(path: &std::path::Path) -> String {
    let home = glib::home_dir();
    match path.strip_prefix(&home) {
        Ok(rest) if !home.as_os_str().is_empty() => format!("~/{}", rest.display()),
        _ => path.display().to_string(),
    }
}

impl SettingRow {
    /// Gives the focus to the control if it is on a button that goes away. GTK would look for the
    /// next place to put it, and the page would scroll there, also in a window that isn't active.
    fn keep_focus(&self, resets: bool, stored: bool) {
        let imp = self.imp();
        let goes = [
            (imp.reset.upcast_ref::<gtk::Widget>(), !resets),
            (imp.machine.upcast_ref(), !stored),
        ];
        if goes.iter().any(|(button, goes)| *goes && button.is_focus()) {
            self.focus_control();
        }
    }

    /// Shows the reset button, the toggle, the badges and the ⋮ menu as `view` and the stored
    /// value ask.
    pub(super) fn refresh_indicators(
        &self,
        setting: &'static Setting,
        device: Option<&str>,
        view: &SettingView,
    ) {
        let imp = self.imp();
        let Some(model) = imp.model.get() else { return };
        // While kanshi sets up the displays, each of their values is remembered for the
        // combination as it is: there is no value of all displays to go back to, and nothing
        // only for this machine.
        let layer = model
            .stored_in(setting, device)
            .filter(|_| !model.kanshi_sets_up(setting));
        let read_only = matches!(view.locked, Some(Locked::ReadOnly(_)));
        let resets = layer.is_some()
            && super::reset_in_place(model, setting, device)
                .is_none_or(|value| view.value != value);
        self.keep_focus(resets, layer.is_some());
        imp.reset.set_there(resets);
        imp.reset.set_sensitive(!read_only);
        let to_config = layer.is_some() && model.resets_to_config(setting, device);
        imp.reset
            .set_tooltip_text(Some(&match (setting.scope(), device) {
                _ if to_config => tr(msg!("Use your config's value")).to_owned(),
                (Scope::PerDevice(kind), Some(_)) => trf(
                    msg!("Use the value of {devices}"),
                    &[("devices", &all_of_type(kind))],
                ),
                (Scope::PerOutput, Some(_)) => tr(msg!("Use the value of all displays")).to_owned(),
                (Scope::PerWorkspace, Some(_)) if setting.overrides().is_some() => {
                    tr(msg!("Use the value of every workspace")).to_owned()
                }
                (Scope::PerApp, Some(_)) if setting.overrides().is_some() => {
                    tr(msg!("Use the value of all windows")).to_owned()
                }
                _ => tr(msg!("Reset to default")).to_owned(),
            }));
        imp.machine.set_visible(layer.is_some());
        imp.machine.set_sensitive(!read_only);
        imp.updating.set(true);
        imp.machine.set_active(layer == Some(Layer::Host));
        imp.updating.set(false);

        let before = self.badges();
        let mut badges = Vec::new();
        let users = model.report(setting, device);
        let conflict = users.as_ref().and_then(|report| {
            let found = model.with_state(|state| conflict_line(report, state));
            found.flatten()
        });
        // Room for the ⋮ menu wherever it could appear once a value is stored.
        imp.conflict.set_visible(conflict.is_some());
        let found = conflict.filter(|_| layer.is_some());
        if let Some((conflict, line)) = found {
            badges.push(self.show_conflict_as(conflict, line));
        }
        if let Some(locked @ Locked::Unsupported(_)) = &view.locked {
            badges.push(badge(
                Some("changes-prevent-symbolic"),
                &locked.text().translated(),
                false,
            ));
        }
        match setting.apply() {
            Apply::Reload => badges.push(badge(
                Some("view-refresh-symbolic"),
                tr(msg!("Applies after reload")),
                false,
            )),
            Apply::Relogin => badges.push(badge(
                Some("system-log-out-symbolic"),
                tr(msg!("Applies after re-login")),
                false,
            )),
            Apply::Live | Apply::ToolReload | Apply::Risky => {}
        }
        let link = self.show_lack(view.locked.as_ref(), &mut badges);
        imp.conflict.set_visible(found.is_some());
        imp.conflict.set_sensitive(!read_only);
        // The user's config can't win over a setting that can lock the user out: the safety
        // net only resets it.
        imp.let_config_win
            .set_visible(setting.apply() != Apply::Risky);
        imp.report
            .replace(found.is_some().then(|| users.clone()).flatten());
        self.show_badges(&badges, link, &before);
    }

    /// Fills the ⋮ menu for `line`, which conflicts with the value as `conflict` says, and gives
    /// its badge.
    fn show_conflict_as(&self, conflict: Conflict, line: &UserLine) -> gtk::Box {
        let imp = self.imp();
        let (badge, title, text) = match conflict {
            Conflict::Wins => (
                badge(None, tr(msg!("Your config wins")), true),
                msg!("Your config wins"),
                msg!("This line comes after the include line, so it decides after a reload"),
            ),
            Conflict::BackAtLogin => (
                badge(None, tr(msg!("Your config wins at login")), true),
                msg!("Your config wins at login"),
                msg!(
                    "This line is for one device, so it decides for it again at the next login. \
                     Set the value for that device to keep it."
                ),
            ),
            Conflict::Overridden => (
                badge(
                    Some("action-unavailable-symbolic"),
                    tr(msg!("Overridden")),
                    false,
                ),
                msg!("Overridden in your config"),
                msg!(
                    "Sway Things’ value comes later and wins, so this line is no longer in effect"
                ),
            ),
        };
        imp.conflict_title.set_text(tr(title));
        imp.conflict_text.set_text(tr(text));
        self.show_conflict(line);
        badge
    }

    /// Shows which programs the setting lacks, as far as the page doesn't say so above the row: a
    /// badge in `badges` with a link to Helper Programs, and below the texts what installs them.
    fn show_lack(&self, locked: Option<&Locked>, badges: &mut Vec<gtk::Box>) -> Option<gtk::Label> {
        let imp = self.imp();
        let lack = match locked {
            Some(Locked::Missing(lack)) => lack.without(&imp.said_above.borrow()),
            _ => Lack::default(),
        };
        let look = imp.model.get().and_then(Model::helpers).unwrap_or_default();
        let needed = lack.to_install(look.installer);
        if !lack.is_empty() {
            let badge = badge(
                Some("changes-prevent-symbolic"),
                &lack.text().translated(),
                false,
            );
            badges.push(badge);
        }
        let link = needed.first().map(|helper| install::link(helper));
        let untold = if imp.said_before.get() {
            Lack::default()
        } else {
            lack
        };
        // Unchanged it stays, with the tick of its copy button.
        if *imp.to_install.borrow() != untold {
            let needed = untold.to_install(look.installer);
            imp.row
                .set_below(&install::commands(&needed, look.installer));
            imp.to_install.replace(untold);
        }
        link
    }

    /// Shows `badges`, which are all made anew each time, and `link` after them. Those that weren't
    /// there `before` fade in.
    fn show_badges(&self, badges: &[gtk::Box], link: Option<gtk::Label>, before: &[String]) {
        let badges: Vec<gtk::Widget> = badges
            .iter()
            .map(|badge| badge.clone().upcast())
            .chain(link.map(Cast::upcast))
            .collect();
        self.imp().row.set_badges(&badges);
        if !self.is_mapped() {
            return;
        }
        for (badge, text) in badges.iter().zip(self.badges()) {
            if !before.contains(&text) {
                badge.add_css_class("st-fades-in");
            }
        }
    }

    pub(super) fn show_conflict(&self, line: &UserLine) {
        let imp = self.imp();
        imp.conflict_place
            .set_text(&format!("{}:{}", tilde(line.file()), line.line()));
        imp.conflict_line.set_text(line.text());
    }
}

impl SettingRow {
    /// The reset button, the "This machine only" toggle and the ⋮ menu of a conflict, beside the
    /// title.
    pub(super) fn build_indicators(&self, title: &str) {
        let imp = self.imp();
        imp.reset.set_takes_back();
        imp.reset
            .update_property(&[gtk::accessible::Property::Label(&format!("Reset {title}"))]);
        imp.reset.connect_clicked(glib::clone!(
            #[weak(rename_to = row)]
            self,
            move |_| row.reset()
        ));
        imp.machine.set_icon_name("computer-symbolic");
        imp.machine
            .set_tooltip_text(Some(tr(msg!("This machine only"))));
        imp.machine.set_name_for_readers(&trf(
            msg!("{title}: this machine only"),
            &[("title", &title)],
        ));
        imp.machine.connect_toggled(glib::clone!(
            #[weak(rename_to = row)]
            self,
            move |toggle| row.move_to(toggle.is_active())
        ));
        imp.conflict.set_icon_name("view-more-symbolic");
        imp.conflict
            .set_tooltip_text(Some(tr(msg!("Your config sets this too"))));
        imp.conflict
            .update_property(&[gtk::accessible::Property::Label(&trf(
                msg!("{title}: your config sets this too"),
                &[("title", &title)],
            ))]);
        imp.conflict.set_popover(Some(&self.conflict_popover()));
        imp.conflict.set_has_frame(false);
        for button in [
            imp.reset.upcast_ref::<gtk::Widget>(),
            imp.machine.upcast_ref(),
            imp.conflict.upcast_ref(),
        ] {
            button.set_visible(false);
            imp.row.add_action(button);
        }
    }

    /// The menu behind ⋮: the line of the user's config, then what to do about it.
    pub(super) fn conflict_popover(&self) -> gtk::Popover {
        let imp = self.imp();
        let details = gtk::Box::new(gtk::Orientation::Vertical, 4);
        details.add_css_class("st-conflict-details");
        imp.conflict_place.add_css_class("monospace");
        imp.conflict_place.add_css_class(style::DIM);
        imp.conflict_line.add_css_class("monospace");
        imp.conflict_line.set_selectable(true);
        for label in [
            &imp.conflict_title,
            &imp.conflict_place,
            &imp.conflict_line,
            &imp.conflict_text,
        ] {
            crate::widgets::text::wrap(label);
            label.set_max_width_chars(48);
            details.append(label);
        }
        let popover = gtk::Popover::new();
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(&details);
        content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        imp.let_config_win.set_label(tr(msg!("Let My Config Win")));
        let open = gtk::Button::with_label(tr(msg!("Open Config in Editor")));
        let copy = gtk::Button::with_label(tr(msg!("Copy Line")));
        for button in [&imp.let_config_win, &open, &copy] {
            button.add_css_class("flat");
            if let Some(label) = button.child().and_downcast::<gtk::Label>() {
                label.set_xalign(0.0);
            }
            content.append(button);
        }
        imp.let_config_win.connect_clicked(glib::clone!(
            #[weak(rename_to = row)]
            self,
            #[weak]
            popover,
            move |_| {
                popover.popdown();
                row.let_config_win();
            }
        ));
        open.connect_clicked(glib::clone!(
            #[weak(rename_to = row)]
            self,
            #[weak]
            popover,
            move |_| {
                popover.popdown();
                row.open_config();
            }
        ));
        copy.connect_clicked(glib::clone!(
            #[weak(rename_to = row)]
            self,
            #[weak]
            popover,
            move |_| {
                popover.popdown();
                let line = row.imp().conflict_line.text();
                row.clipboard().set_text(&line);
            }
        ));
        popover.set_child(Some(&content));
        popover
    }
}
