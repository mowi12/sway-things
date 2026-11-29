// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The stateful parts of the features: what a feature keeps between changes and the async work
//! it does around persisting, which the stateless [`Participant`](super::Participant)s can't.
//! [`Sessions`] holds one part per such feature, typed, so the applier calls each through the
//! same hooks without naming the feature; each part works on a [`Live`] the applier lends it.

use crate::i18n::Text;
use crate::live::Live;
use crate::notifications;
use crate::registry::Setting;

/// The stateful parts of the features, one each.
#[derive(Debug, Default)]
pub struct Sessions {
    daemon: notifications::Session,
}

impl Sessions {
    /// The parts for this user's session, with their files in their usual places.
    pub(crate) async fn open() -> Self {
        Self {
            daemon: notifications::Session::open().await,
        }
    }

    /// Parts that write nothing and ask nothing, for an applier made for tests.
    pub(crate) fn for_tests() -> Self {
        Self::default()
    }

    /// Notes that the applier changed `setting`.
    pub(crate) fn touched(&mut self, setting: &Setting) {
        self.daemon.touched(setting);
    }

    /// What the parts do before the generated files are written: the notification daemon's
    /// files.
    pub(crate) async fn before_write(&mut self, live: &mut Live<'_>) {
        self.daemon.keep_files(live).await;
    }

    /// What went wrong in the parts since last asked, each told once.
    pub fn problems(&mut self) -> Vec<Text> {
        self.daemon.take_problem().into_iter().collect()
    }

    /// The notification daemon's part.
    pub fn daemon(&self) -> &notifications::Session {
        &self.daemon
    }

    /// The notification daemon's part, to change.
    pub fn daemon_mut(&mut self) -> &mut notifications::Session {
        &mut self.daemon
    }
}
