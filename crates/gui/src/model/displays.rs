// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The displays' part of the model: what the Displays and Workspaces pages read of the displays
//! besides their settings (the pictures, the placement of the workspaces, what the model saw of
//! kanshi) and the operations of the displays that aren't a change of one setting. The pages
//! reach them through a [`DisplaysController`]; the operations run in the model's queue, in turn
//! with every other change, on the core's displays part (`outputs::Session`).

use std::collections::BTreeMap;

use gtk::subclass::prelude::*;
use sway_things_core::apply::{Applier, ApplyError};
use sway_things_core::include::{ReadOnly, WriteAccess};
use sway_things_core::outputs::mirror::Mirror;
use sway_things_core::outputs::profiles::Profile;
use sway_things_core::outputs::workspaces;
use sway_things_core::registry::Value;
use sway_things_core::sway_outputs::{Displays, Output};

use super::{KanshiLook, Model, Op, SessionOp, explained};
use crate::i18n::{msg, trf};

/// What the model does with the displays, besides changing their settings.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum DisplaysOp {
    /// Has a display show another one, or its own content again.
    SetMirror {
        target: String,
        mirror: Option<Mirror>,
    },
    /// Puts a workspace on a display, by its name in the settings, in the fixed placement for
    /// the displays connected now, and places them.
    FixPlacement { workspace: String, display: String },
    /// While kanshi sets up the displays: has the stored values of the displays follow the
    /// combination connected now ([`outputs::Session::follow_combination`](sway_things_core::outputs::Session::follow_combination)).
    FollowCombination,
    /// Moves other displays along with the trial of a display's new size, to these places.
    MoveAlong(Vec<(String, Value)>),
    /// Starts a picture of the combination connected now again that doesn't run
    /// ([`outputs::Session::heal_mirrors`](sway_things_core::outputs::Session::heal_mirrors)).
    HealMirrors,
}

/// The displays' operations and what the model knows of them besides their settings, for the
/// pages that show the displays. A handle on the model: cheap to make and to clone.
#[derive(Debug, Clone)]
pub struct DisplaysController {
    model: Model,
}

impl Model {
    /// The displays' part of the model.
    pub fn displays(&self) -> DisplaysController {
        DisplaysController {
            model: self.clone(),
        }
    }
}

impl DisplaysController {
    /// Where each workspace goes on the displays connected now, by the Workspaces page's rule,
    /// count and fixed placement, by display name; empty while sway places them. `None` before
    /// the settings are loaded.
    pub fn placement(&self) -> Option<BTreeMap<String, String>> {
        let core = self.model.imp().core.borrow();
        let core = core.as_ref()?;
        let profiles = core.profiles.as_ref();
        let mirrors = workspaces::mirrored(profiles, &core.outputs);
        Some(workspaces::place(
            workspaces::Rule::of(&core.state),
            &core.outputs,
            &mirrors,
            workspaces::count(&core.state),
            &workspaces::fixed(profiles, &core.outputs),
        ))
    }

    /// The display each display of the connected combination mirrors, by name. `None` without
    /// remembered displays.
    pub fn mirrors(&self) -> Option<BTreeMap<String, Mirror>> {
        let core = self.model.imp().core.borrow();
        let core = core.as_ref()?;
        let profiles = core.profiles.as_ref()?;
        let names: Vec<&str> = core
            .outputs
            .iter()
            .filter(|output| output.is_connected())
            .map(Output::identifier)
            .collect();
        Some(
            profiles
                .of(&names)
                .map_or_else(Default::default, |profile| {
                    profile
                        .outputs()
                        .filter_map(|(name, setup)| Some((name.to_owned(), setup.mirror.clone()?)))
                        .collect()
                }),
        )
    }

    /// Whether the displays connected now were set up here: a remembered combination with its
    /// displays, not only a placement of its workspaces. `None` if that isn't known.
    pub fn arranged_here(&self) -> Option<bool> {
        let core = self.model.imp().core.borrow();
        let core = core.as_ref()?;
        let profiles = core.profiles.as_ref()?;
        let names: Vec<&str> = core
            .outputs
            .iter()
            .filter(|output| output.is_connected())
            .map(Output::identifier)
            .collect();
        Some(profiles.arranged(&names).is_some())
    }

    /// Whether the file for kanshi holds copies of the user's own profiles: while Sway Things
    /// places the workspaces, or a combination shows a picture.
    pub fn adopts_profiles(&self) -> bool {
        let core = self.model.imp().core.borrow();
        core.as_ref().is_some_and(|core| {
            workspaces::Placing::of(&core.state).is_some()
                || core
                    .profiles
                    .as_ref()
                    .is_some_and(|profiles| profiles.iter().any(Profile::mirrors))
        })
    }

    /// Who set up the displays when the model last looked.
    pub fn setup(&self) -> Displays {
        self.model.imp().displays.get()
    }

    /// Whether kanshi set up the displays when the model last looked.
    pub fn kanshi_runs(&self) -> bool {
        self.model.kanshi_runs()
    }

    /// What the model saw of kanshi when it last looked.
    pub fn kanshi(&self) -> KanshiLook {
        self.model.imp().kanshi.borrow().clone()
    }

    /// Whether the model looks at the machine for kanshi at all (not one made for tests).
    pub fn looks_for_kanshi(&self) -> bool {
        self.model.imp().looks_for_kanshi.get()
    }

    /// Looks again whether kanshi sets up the displays, at most every two seconds
    /// (`Model::look_for_kanshi`).
    pub fn look_for_kanshi(&self) {
        self.model.look_for_kanshi();
    }

    /// Has the display `target` show `mirror`, or with `None` its own content again.
    pub fn set_mirror(&self, target: &str, mirror: Option<Mirror>) {
        self.model.queue(Op::Displays(DisplaysOp::SetMirror {
            target: target.to_owned(),
            mirror,
        }));
    }

    /// Puts `workspace` on `display` (by its name in the settings) in the fixed placement for
    /// the displays connected now, and places the workspaces.
    pub fn fix_placement(&self, workspace: &str, display: &str) {
        self.model.queue(Op::Displays(DisplaysOp::FixPlacement {
            workspace: workspace.to_owned(),
            display: display.to_owned(),
        }));
    }

    /// Moves other displays along with the trial of a display's new size that waits, to
    /// `places` ("x,y" by display).
    pub fn move_along(&self, places: Vec<(String, Value)>) {
        self.model
            .queue(Op::Displays(DisplaysOp::MoveAlong(places)));
    }
}

impl Model {
    /// Tells `applier` who sets up the displays now: kanshi may have been set up or gone since
    /// the app opened. When that changed, the files are written again (unless `persisting`
    /// already), so the lines for the displays go or come back.
    pub(super) fn follow_displays(&self, applier: &mut Applier, persisting: bool) {
        let before = self.imp().displays.get();
        // Not before every change: a look reads `/proc` and kanshi's config.
        self.look_for_kanshi();
        let displays = self.imp().displays.get();
        applier
            .sessions_mut()
            .displays()
            .session()
            .set_setup(displays);
        if displays != before && persisting {
            // Written with this very change: once is enough.
            self.imp()
                .queue
                .borrow_mut()
                .retain(|op| !matches!(op, Op::Persist));
        }
    }

    /// Runs an operation of the displays that isn't a change of a setting: a mirror, the
    /// workspaces, following the combination kanshi set up.
    pub(super) async fn displays_now(
        &self,
        applier: &mut Applier,
        op: DisplaysOp,
        access: Result<WriteAccess, ReadOnly>,
    ) {
        match op {
            DisplaysOp::SetMirror { target, mirror } => {
                match applier
                    .sessions_mut()
                    .displays()
                    .set_mirror(&target, mirror)
                    .await
                {
                    Ok(()) => {
                        // While a rule places the workspaces, the display takes none now, or
                        // takes them again. sway keeps the displays it was told for each
                        // workspace until it reloads, and a number that still led onto the
                        // picture would hide it: reloaded at once, without asking.
                        if workspaces::Rule::of(applier.state()).places() {
                            self.queue(Op::Session(SessionOp::ReloadSway));
                        }
                    }
                    Err(error) => self.emit_problem(&trf(
                        msg!("The display wasn\u{2019}t mirrored: {error}."),
                        &[("error", &error.text().translated())],
                    )),
                }
            }
            DisplaysOp::MoveAlong(places) => {
                // Nothing waits any more (kept or reverted meanwhile): nothing to move along.
                match applier.move_along(&places).await {
                    Ok(()) | Err(ApplyError::NothingPending) => {}
                    Err(error) => self.emit_problem(&trf(
                        msg!("The other displays weren\u{2019}t moved along: {error}."),
                        &[("error", &error.text().translated())],
                    )),
                }
            }
            // Best effort, quietly: the hooks of kanshi and sway try again.
            DisplaysOp::HealMirrors => {
                sway_things_core::best_effort::repeated_later(
                    applier.sessions_mut().displays().heal_mirrors().await,
                );
            }
            DisplaysOp::FollowCombination => {
                if let Err(error) = applier.sessions_mut().displays().follow_combination().await {
                    self.emit_problem(&trf(
                        msg!("The settings of the displays weren\u{2019}t updated: {error}."),
                        &[("error", &error.text().translated())],
                    ));
                }
            }
            DisplaysOp::FixPlacement { workspace, display } => {
                let placed = match access {
                    Ok(access) => applier
                        .fix_placement(&workspace, &display, &access)
                        .await
                        .map_err(|error| error.text().translated()),
                    Err(read_only) => Err(explained(&read_only)),
                };
                if let Err(error) = placed {
                    self.emit_problem(&trf(
                        msg!("The workspaces weren\u{2019}t placed: {error}."),
                        &[("error", &error)],
                    ));
                }
            }
        }
    }
}
