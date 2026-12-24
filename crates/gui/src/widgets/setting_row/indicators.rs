// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The indicators of a row: the badges, the reset button and machine toggle, the conflict with
//! the user's config and its popover, and the note under the row.
use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use sway_things_core::conflict::{Report, UserLine};
use sway_things_core::outputs;
use sway_things_core::paths::Layer;
use sway_things_core::registry::{Apply, Scope};
use sway_things_core::view::{Locked, SettingView, Source};

use super::super::device_selector::all_of_type;
use super::SettingRow;
use crate::i18n::{Rich, msg, tr, tr_rich, trf, trf_rich};
use crate::style;
use crate::widgets::values;
use sway_things_core::registry::Setting;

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
    // The setting this one needs ("Turn on Blur first"). What the compositor lacks is a badge,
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
    /// It comes before them and is no longer in effect.
    Overridden,
}

/// The line of the user's config that conflicts with a stored value in `report`: the one that
/// wins over it, else the last one it made dead.
pub(super) fn conflict_line(report: &Report) -> Option<(Conflict, &UserLine)> {
    report
        .overriding()
        .map(|line| (Conflict::Wins, line))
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
    let badge =
        crate::widgets::badge::badge(text, icon, crate::widgets::badge::Look::Outline, attention);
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
        imp.reset.set_visible(
            layer.is_some()
                && super::reset_in_place(model, setting, device)
                    .is_none_or(|value| view.value != value),
        );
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
        while let Some(badge) = imp.badges.first_child() {
            imp.badges.remove(&badge);
        }
        let users = model.report(setting, device);
        // Room for the ⋮ menu wherever it could appear once a value is stored.
        imp.conflict
            .set_visible(users.as_ref().and_then(conflict_line).is_some());
        let report = users.filter(|_| layer.is_some());
        let found = report.as_ref().and_then(conflict_line);
        match &found {
            Some((Conflict::Wins, line)) => {
                imp.badges
                    .append(&badge(None, tr(msg!("Your config wins")), true));
                imp.conflict_title.set_text(tr(msg!("Your config wins")));
                imp.conflict_text.set_text(tr(msg!(
                    "This line comes after the include line, so it decides after a reload"
                )));
                self.show_conflict(line);
            }
            Some((Conflict::Overridden, line)) => {
                imp.badges.append(&badge(
                    Some("action-unavailable-symbolic"),
                    tr(msg!("Overridden")),
                    false,
                ));
                imp.conflict_title
                    .set_text(tr(msg!("Overridden in your config")));
                imp.conflict_text.set_text(tr(msg!(
                    "Sway Things’ value comes later and wins, so this line is no longer in effect"
                )));
                self.show_conflict(line);
            }
            None => {}
        }
        if let Some(locked @ Locked::Unsupported(_)) = &view.locked {
            imp.badges.append(&badge(
                Some("changes-prevent-symbolic"),
                &locked.text().translated(),
                false,
            ));
        }
        match setting.apply() {
            Apply::Reload => imp.badges.append(&badge(
                Some("view-refresh-symbolic"),
                tr(msg!("Applies after reload")),
                false,
            )),
            Apply::Relogin => imp.badges.append(&badge(
                Some("system-log-out-symbolic"),
                tr(msg!("Applies after re-login")),
                false,
            )),
            Apply::Live | Apply::ToolReload | Apply::Risky => {}
        }
        imp.conflict.set_visible(found.is_some());
        imp.conflict.set_sensitive(!read_only);
        // The user's config can't win over a setting that can lock the user out: the safety
        // net only resets it.
        imp.let_config_win
            .set_visible(setting.apply() != Apply::Risky);
        imp.report
            .replace(found.is_some().then_some(report).flatten());
        imp.badges.set_visible(imp.badges.first_child().is_some());
        self.fade_new_badges(&before);
    }

    /// Fades the badges in that weren't there `before`. They are all made anew each time.
    fn fade_new_badges(&self, before: &[String]) {
        let badges = &self.imp().badges;
        let mut badge = badges.first_child().filter(|_| self.is_mapped());
        for text in self.badges() {
            let Some(shown) = badge else { break };
            if !before.contains(&text) {
                shown.add_css_class("st-fades-in");
            }
            badge = shown.next_sibling();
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
    /// The reset button, the "This machine only" toggle and the ⋮ menu of a conflict, small and
    /// flat on `line`, after the title.
    ///
    /// Beside the title, not the control, they appear without moving the control: a slider being
    /// dragged would otherwise shrink under the pointer once the first change stores a value. The
    /// title's line is as tall as they are, so the row keeps its height too.
    pub(super) fn build_indicators(&self, title: &str, line: &gtk::Box) {
        let imp = self.imp();
        imp.reset.set_icon_name("edit-undo-symbolic");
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
            button.set_valign(gtk::Align::Center);
            button.add_css_class("flat");
            button.add_css_class("st-row-action");
            button.set_visible(false);
            sway_things_ui::fades_in(button);
            line.append(button);
        }
    }

    /// The menu behind ⋮: the line of the user's config, then what to do about it.
    pub(super) fn conflict_popover(&self) -> gtk::Popover {
        let imp = self.imp();
        let details = gtk::Box::new(gtk::Orientation::Vertical, 4);
        details.add_css_class("st-conflict-details");
        imp.conflict_title.add_css_class("st-row-title");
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
        imp.let_config_win.set_label(tr(msg!("Let my config win")));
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
