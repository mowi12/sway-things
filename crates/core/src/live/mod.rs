// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a stateful part of a feature may use of the applier for one call ([`Live`]), and the
//! changes that wait for sway to read its config again ([`Waiting`]).
//!
//! The parts (`participant::Sessions`) never see `Applier`: it lends them a [`Live`] made of its
//! own fields for each call, so its fields stay private and a part can be tested on a `Live`
//! of its own.

mod waiting;

pub use waiting::{Until, Waiting, WaitingChange};

use std::path::Path;

use crate::ipc::Client;
use crate::state::State;

/// What a part may use of the applier for one call: borrowed, never kept.
#[derive(Debug)]
pub struct Live<'a> {
    /// The connection to sway, if it runs.
    pub client: Option<&'a mut Client>,
    /// The settings.
    pub state: &'a mut State,
    /// The changes that wait for a reload or the next login.
    pub waiting: &'a mut Waiting,
    /// Whether a risky change waits to be kept or reverted.
    pub risky_waits: bool,
    /// The directory of the generated sway files, which the user's config includes.
    pub generated: &'a Path,
}

impl Live<'_> {
    /// The same borrows for a shorter call, so one `Live` serves several.
    pub fn reborrow(&mut self) -> Live<'_> {
        Live {
            client: self.client.as_deref_mut(),
            state: self.state,
            waiting: self.waiting,
            risky_waits: self.risky_waits,
            generated: self.generated,
        }
    }
}
