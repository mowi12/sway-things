// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a binding does, as the dialogs of keys and gestures pick it: a drop-down of kinds of action
//! (an app, a command, focus or move a window, a workspace, close, fullscreen, floating, lock the
//! screen, the notification panel, Do Not Disturb, or a sway command) and below it the part the
//! kind needs.

use std::rc::Rc;

use gtk::prelude::*;
use sway_things_core::sway_config::bindings::{Action, BindCommand, Direction, MAX_WORKSPACE};

use super::parts;
use crate::i18n::{Msg, msg, tr};

/// The kinds of action, in the order of the drop-down.
const ACTIONS: [Msg; 13] = [
    msg!("Open an app"),
    msg!("Run a command"),
    msg!("Focus a window"),
    msg!("Move the window"),
    msg!("Go to a workspace"),
    msg!("Move the window to a workspace"),
    msg!("Close the window"),
    msg!("Toggle fullscreen"),
    msg!("Toggle floating"),
    msg!("Lock the screen"),
    msg!("Open or close the notification panel"),
    msg!("Switch Do Not Disturb"),
    msg!("Sway command"),
];

/// The index of _Run a command_ in the drop-down.
const RUN: u32 = 1;
/// The index of _Sway command_ in the drop-down.
const SWAY: u32 = 12;

/// The directions, in the order of their drop-down.
const DIRECTIONS: [Msg; 4] = [msg!("Left"), msg!("Right"), msg!("Up"), msg!("Down")];

/// The drop-down of kinds of action and the part each needs.
#[derive(Debug, Clone)]
pub struct ActionPicker {
    kind: gtk::DropDown,
    stack: gtk::Stack,
    command: gtk::Entry,
    sway: gtk::Entry,
    direction: gtk::DropDown,
    workspace: gtk::SpinButton,
    app: gtk::DropDown,
    /// What an action without options does or needs.
    note: gtk::Label,
    /// The command lines of the apps of the drop-down.
    apps: Rc<Vec<String>>,
}

impl ActionPicker {
    /// A picker set to _Run a command_.
    pub fn new() -> Self {
        let (app, apps) = parts::apps();
        let picker = Self {
            kind: crate::widgets::fields::drop_down(&ACTIONS.map(tr)),
            stack: gtk::Stack::new(),
            command: gtk::Entry::new(),
            sway: gtk::Entry::new(),
            direction: crate::widgets::fields::drop_down(&DIRECTIONS.map(tr)),
            workspace: gtk::SpinButton::with_range(1.0, f64::from(MAX_WORKSPACE), 1.0),
            app,
            note: gtk::Label::new(None),
            apps: Rc::new(apps),
        };
        picker.command.set_placeholder_text(Some("foot -e htop"));
        picker.command.set_activates_default(true);
        picker
            .sway
            .set_placeholder_text(Some("layout toggle split"));
        picker.sway.add_css_class("monospace");
        picker.sway.set_activates_default(true);
        picker.stack.add_named(&picker.app, Some("app"));
        picker.stack.add_named(
            &crate::widgets::fields::framed(&picker.command),
            Some("command"),
        );
        picker.stack.add_named(&picker.direction, Some("direction"));
        picker.stack.add_named(
            &crate::widgets::fields::boxed(&picker.workspace),
            Some("workspace"),
        );
        picker
            .stack
            .add_named(&gtk::Box::new(gtk::Orientation::Vertical, 0), Some("none"));
        crate::widgets::text::wrap(&picker.note);
        picker.note.add_css_class(crate::style::DIM);
        picker.stack.add_named(&picker.note, Some("note"));
        picker
            .stack
            .add_named(&crate::widgets::fields::framed(&picker.sway), Some("sway"));
        picker.stack.set_vhomogeneous(false);
        picker.stack.set_hhomogeneous(false);
        picker.kind.set_selected(RUN);
        picker.show_part();
        let shown = picker.clone();
        picker
            .kind
            .connect_selected_notify(move |_| shown.show_part());
        picker
    }

    /// The drop-down of kinds, to put under its caption.
    pub fn kind(&self) -> &gtk::DropDown {
        &self.kind
    }

    /// The part the kind needs, to put below the drop-down.
    pub fn part(&self) -> &gtk::Stack {
        &self.stack
    }

    /// Calls `changed` whenever what the picker says changes.
    pub fn connect_changed(&self, changed: impl Fn() + 'static) {
        let changed = Rc::new(changed);
        for dropdown in [&self.kind, &self.direction, &self.app] {
            let changed = changed.clone();
            dropdown.connect_selected_notify(move |_| changed());
        }
        for entry in [&self.command, &self.sway] {
            let changed = changed.clone();
            entry.connect_changed(move |_| changed());
        }
        self.workspace.connect_value_changed(move |_| changed());
    }

    /// Sets the picker to run `command` (_Run a command_).
    pub fn set_run(&self, command: &str) {
        self.kind.set_selected(RUN);
        self.command.set_text(command);
    }

    /// Sets the picker to the sway command `command`.
    pub fn set_sway(&self, command: &str) {
        self.kind.set_selected(SWAY);
        self.sway.set_text(command);
    }

    /// Whether the picker waits for text: a command or sway command with nothing typed.
    pub fn is_empty(&self) -> bool {
        match self.kind.selected() {
            RUN => self.command.text().trim().is_empty(),
            SWAY => self.sway.text().trim().is_empty(),
            _ => false,
        }
    }

    /// Shows what the binding command `command` does.
    pub fn show(&self, command: &str) {
        let action = BindCommand::new(command).map_or_else(
            |_| Action::Sway(command.to_owned()),
            |command| Action::of(&command),
        );
        let direction = |direction: Direction| {
            Direction::ALL
                .iter()
                .position(|known| *known == direction)
                .and_then(|index| u32::try_from(index).ok())
                .unwrap_or(0)
        };
        let selected = match action {
            Action::Run(line) => {
                let app = self.apps.iter().position(|app| *app == line);
                if let Some(app) = app.and_then(|app| u32::try_from(app).ok()) {
                    self.app.set_selected(app);
                    0
                } else {
                    self.command.set_text(&line);
                    RUN
                }
            }
            Action::Focus(to) => {
                self.direction.set_selected(direction(to));
                2
            }
            Action::Move(to) => {
                self.direction.set_selected(direction(to));
                3
            }
            Action::Workspace(number) => {
                self.workspace.set_value(f64::from(number));
                4
            }
            Action::MoveToWorkspace(number) => {
                self.workspace.set_value(f64::from(number));
                5
            }
            Action::Close => 6,
            Action::Fullscreen => 7,
            Action::Floating => 8,
            Action::Lock => 9,
            Action::NotificationPanel => 10,
            Action::DoNotDisturb => 11,
            Action::Sway(text) => {
                self.sway.set_text(&text);
                SWAY
            }
        };
        self.kind.set_selected(selected);
    }

    /// The action the picker says; `None` while _Open an app_ has no app.
    pub fn action(&self) -> Option<Action> {
        let direction = Direction::ALL
            .get(usize::try_from(self.direction.selected()).unwrap_or(0))
            .copied()
            .unwrap_or(Direction::Left);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the spin button holds whole numbers from 1 to MAX_WORKSPACE"
        )]
        let workspace = self.workspace.value() as u32;
        Some(match self.kind.selected() {
            0 => {
                let index = usize::try_from(self.app.selected()).ok()?;
                Action::Run(self.apps.get(index)?.clone())
            }
            RUN => Action::Run(self.command.text().to_string()),
            2 => Action::Focus(direction),
            3 => Action::Move(direction),
            4 => Action::Workspace(workspace),
            5 => Action::MoveToWorkspace(workspace),
            6 => Action::Close,
            7 => Action::Fullscreen,
            8 => Action::Floating,
            9 => Action::Lock,
            10 => Action::NotificationPanel,
            11 => Action::DoNotDisturb,
            _ => Action::Sway(self.sway.text().to_string()),
        })
    }

    /// Shows the part of the kind picked.
    fn show_part(&self) {
        let page = match self.kind.selected() {
            0 => "app",
            RUN => "command",
            2 | 3 => "direction",
            4 | 5 => "workspace",
            6..=8 => "none",
            9..=11 => "note",
            _ => "sway",
        };
        self.note.set_text(match self.kind.selected() {
            9 => tr(msg!("Locks with the look of the Lock Screen page")),
            10 => tr(msg!(
                "Works while SwayNotificationCenter shows the notifications"
            )),
            _ => tr(msg!("Works with mako, SwayNotificationCenter and dunst")),
        });
        self.stack.set_visible_child_name(page);
    }
}
