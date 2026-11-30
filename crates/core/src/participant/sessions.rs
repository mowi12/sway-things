// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The stateful parts of the features: what a feature keeps between changes and the async work
//! it does around persisting, which the stateless [`Participant`](super::Participant)s can't.
//! [`Sessions`] holds one part per such feature, typed: the applier calls them through the same
//! hooks ([`Sessions::touched`], [`Sessions::before_write`], …), which name the parts here, not
//! in `apply`. Each part works on a [`Live`] the applier lends it. [`Sessions`] and
//! [`SessionsMut`] are the front ends' way to the parts and the operations on the session
//! (`applier.sessions()`, `applier.sessions_mut()`).

use crate::i18n::Text;
use crate::include::WriteAccess;
use crate::live::Live;
use crate::registry::Setting;
use crate::state::State;
use crate::sway_config::SwayConfig;
use crate::sway_outputs::Displays;
use crate::{bar, notifications, outputs};

/// The stateful parts of the features, one each.
#[derive(Debug, Default)]
pub struct Sessions {
    displays: outputs::Session,
    daemon: notifications::Session,
    bar: bar::Session,
}

impl Sessions {
    /// The parts for this user's session, with their files in their usual places.
    pub(crate) async fn open(state: &State) -> Self {
        Self {
            displays: outputs::Session::open(state),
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
        self.displays.touched(setting);
        self.daemon.touched(setting);
    }

    /// Who sets up the displays.
    pub(crate) fn displays_setup(&self) -> Displays {
        self.displays.setup()
    }

    /// Has whoever sets up the displays for the user's sway config `status` and our files at
    /// `locations` set them up from now on ([`outputs::detect_displays`]): while kanshi does, no
    /// output lines of ours contradict it.
    pub(crate) fn detect_displays(
        &mut self,
        status: &crate::include::IncludeStatus,
        locations: &crate::paths::Locations,
    ) {
        self.displays
            .set_setup(outputs::detect_displays(status, locations));
    }

    /// Whether kanshi sets up `setting`, so sway's lines and the live commands leave it alone.
    pub(crate) fn kanshi_sets_up(&self, setting: &Setting) -> bool {
        self.displays.kanshi_sets_up(setting)
    }

    /// Whether a setting of the displays changed since they were last remembered.
    pub(crate) fn touched_displays(&self) -> bool {
        self.displays.touched_displays()
    }

    /// After a change of the placement of the workspaces: kanshi's profiles follow and the
    /// workspaces are placed now.
    pub(crate) async fn placement_changed(&mut self, live: &mut Live<'_>) {
        self.displays.placement_changed(live).await;
    }

    /// Forgets what was set here for the displays connected now ([`outputs::Session::forget_displays`]).
    pub(crate) async fn forget_displays(
        &mut self,
        live: &mut Live<'_>,
        access: &WriteAccess,
    ) -> Result<bool, Text> {
        self.displays
            .forget_displays(live, access)
            .await
            .map_err(|error| error.text())
    }

    /// Fixes `workspace` on `display` ([`outputs::Session::fix_placement`]); says whether the
    /// rule still has to become fixed.
    pub(crate) async fn fix_placement(
        &mut self,
        live: &mut Live<'_>,
        workspace: &str,
        display: &str,
    ) -> Result<bool, Text> {
        self.displays
            .fix_placement(live, workspace, display)
            .await
            .map_err(|error| error.text())
    }

    /// Has the stored values of the displays follow the combination connected now
    /// ([`outputs::Session::follow_combination`]); what went wrong is the part's next problem.
    pub(crate) async fn follow_combination(&mut self, live: &mut Live<'_>) {
        if let Err(error) = self.displays.follow_combination(live).await {
            self.displays.note_problem(error.text());
        }
    }

    /// Follows the user's sway config.
    pub(crate) fn follow(&mut self, config: &SwayConfig) {
        self.bar.follow(config.clone());
    }

    /// What the parts do before the generated files are written: the displays are remembered
    /// and kanshi's file kept, then the notification daemon's files.
    pub(crate) async fn before_write(&mut self, live: &mut Live<'_>) {
        self.displays.before_write(live).await;
        self.daemon.keep_files(live).await;
    }

    /// What the parts do after the generated files and the files of other programs were
    /// written: the bar is set up.
    pub(crate) async fn after_write(&mut self, live: &mut Live<'_>, access: &WriteAccess) {
        self.bar.keep(live, access).await;
    }

    /// What went wrong in the parts since last asked, each told once.
    pub fn problems(&mut self) -> Vec<Text> {
        [
            self.displays.take_problem(),
            self.daemon.take_problem(),
            self.bar.take_problem(),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// The displays' part.
    pub fn displays(&self) -> &outputs::Session {
        &self.displays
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

    /// The displays' part, with its operations.
    pub fn displays(&mut self) -> outputs::DisplaySync<'_> {
        outputs::DisplaySync::new(&mut self.sessions.displays, self.live.reborrow())
    }

    /// The wallpaper's operations in the session: the next picture of a collection, the
    /// pictures and timers at login.
    pub fn wallpaper(&mut self) -> crate::wallpaper::Cycle<'_> {
        crate::wallpaper::Cycle::new(self.live.reborrow())
    }

    /// The keyboards' operations in the session: switching the active layout.
    pub fn keyboards(&mut self) -> crate::devices::Keyboards<'_> {
        crate::devices::Keyboards::new(self.live.reborrow())
    }

    /// Starting autostart entries by hand in the session.
    pub fn autostart(&mut self) -> crate::apps::autostart::StartNow<'_> {
        crate::apps::autostart::StartNow::new(self.live.reborrow())
    }

    /// The bar's part, with its operations.
    pub fn bar(&mut self) -> bar::Bar<'_> {
        bar::Bar::new(&mut self.sessions.bar, self.live.reborrow())
    }
}
