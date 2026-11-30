// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a stateful part of a feature may use of the applier for one call ([`Live`]), and the
//! changes that wait for sway to read its config again ([`Waiting`]).
//!
//! The parts (`participant::Sessions`) never see `Applier`: it lends them a [`Live`] made of its
//! own fields for each call, so its fields stay private and a part can be tested on a `Live`
//! of its own. Only the core makes one (and the tests, [`Live::for_tests`]): its fields are
//! crate-private, so nothing outside takes the applier's client or state from it.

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
    pub(crate) client: Option<&'a mut Client>,
    /// The settings.
    pub(crate) state: &'a mut State,
    /// The changes that wait for a reload or the next login.
    pub(crate) waiting: &'a mut Waiting,
    /// The setting of the risky change that waits to be kept or reverted, if one does.
    pub(crate) pending: Option<&'static str>,
    /// The directory of the generated sway files, which the user's config includes.
    pub(crate) generated: &'a Path,
}

impl<'a> Live<'a> {
    /// What a part may use, made of `state` and `waiting`, without a session, a risky change or
    /// generated files of sway's: for the tests of a part outside the core.
    #[cfg(feature = "test-support")]
    pub fn for_tests(state: &'a mut State, waiting: &'a mut Waiting) -> Self {
        Self {
            client: None,
            state,
            waiting,
            pending: None,
            generated: Path::new("/nonexistent"),
        }
    }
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
