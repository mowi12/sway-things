// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a stateful part of a feature may use of the applier for one call ([`Live`]), and the
//! changes that wait for sway to read its config again ([`Waiting`]).
//!
//! The parts (`participant::Sessions`) never see `Applier`: it lends them a [`Live`] made of its
//! own fields for each call, so its fields stay private and a part can be tested on a `Live`
//! of its own.

mod reloads;
mod waiting;

pub use reloads::ReloadWatch;
pub use waiting::{Until, Waiting, WaitingChange};

use std::path::Path;

use crate::ipc::Client;
use crate::registry::{Setting, SwayMapping, Value};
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
    /// The setting of the risky change that waits to be kept or reverted, if one does.
    pub pending: Option<&'static str>,
    /// The directory of the generated sway files, which the user's config includes.
    pub generated: &'a Path,
}

impl Live<'_> {
    /// Notes a change of `setting` for `device` that takes effect when sway reloads, with `was`
    /// its stored value before, then drops the waiting changes that are undone. Without a
    /// session, sway reads the generated files when it starts, so nothing waits.
    pub fn wait_for_reload(
        &mut self,
        setting: &'static Setting,
        device: Option<&str>,
        was: Option<Value>,
    ) {
        if self.client.is_none() {
            return;
        }
        let file = setting.sway().map(SwayMapping::file);
        self.waiting
            .note(setting.key(), device, Until::Reload, file, was);
        self.waiting.settle(self.state);
    }

    /// The same borrows for a shorter call, so one `Live` serves several.
    pub fn reborrow(&mut self) -> Live<'_> {
        Live {
            client: self.client.as_deref_mut(),
            state: self.state,
            waiting: self.waiting,
            pending: self.pending,
            generated: self.generated,
        }
    }
}
