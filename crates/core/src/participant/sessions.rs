// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The stateful parts of the features: what a feature keeps between changes and the async work
//! it does around persisting, which the stateless [`Participant`](super::Participant)s can't.
//! [`Sessions`] holds one part per such feature, typed, so the applier calls each through the
//! same hooks without naming the feature; each part works on a [`Live`] the applier lends it.

use crate::i18n::Text;
use crate::include::WriteAccess;
use crate::live::Live;
use crate::registry::Setting;
use crate::sway_config::SwayConfig;
use crate::{bar, notifications};

/// The stateful parts of the features, one each.
#[derive(Debug, Default)]
pub struct Sessions {
    daemon: notifications::Session,
    bar: bar::Session,
}

impl Sessions {
    /// The parts for this user's session, with their files in their usual places.
    pub(crate) async fn open() -> Self {
        Self {
            daemon: notifications::Session::open().await,
            bar: bar::Session::for_user(),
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

    /// Follows the user's sway config.
    pub(crate) fn follow(&mut self, config: &SwayConfig) {
        self.bar.follow(config.clone());
    }

    /// What the parts do before the generated files are written: the notification daemon's
    /// files.
    pub(crate) async fn before_write(&mut self, live: &mut Live<'_>) {
        self.daemon.keep_files(live).await;
    }

    /// What the parts do after the generated files and the files of other programs were
    /// written: the bar is set up.
    pub(crate) async fn after_write(&mut self, live: &mut Live<'_>, access: &WriteAccess) {
        self.bar.keep(live, access).await;
    }

    /// What went wrong in the parts since last asked, each told once.
    pub fn problems(&mut self) -> Vec<Text> {
        [self.daemon.take_problem(), self.bar.take_problem()]
            .into_iter()
            .flatten()
            .collect()
    }

    /// The notification daemon's part.
    pub fn daemon(&self) -> &notifications::Session {
        &self.daemon
    }
}

/// The parts with what they may use of the applier, for the front ends' operations
/// (`applier.sessions_mut()`).
#[derive(Debug)]
pub struct SessionsMut<'a> {
    sessions: &'a mut Sessions,
    live: Live<'a>,
}

impl<'a> SessionsMut<'a> {
    /// The parts `sessions` on `live`.
    pub(crate) fn new(sessions: &'a mut Sessions, live: Live<'a>) -> Self {
        Self { sessions, live }
    }

    /// The notification daemon's part, to change.
    pub fn daemon(&mut self) -> &mut notifications::Session {
        &mut self.sessions.daemon
    }

    /// The bar's part, with its operations.
    pub fn bar(&mut self) -> bar::Bar<'_> {
        bar::Bar::new(&mut self.sessions.bar, self.live.reborrow())
    }
}
