// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What has to happen once a change is in effect, besides the generated files: a program of the
//! session follows the settings, or a service reads its files again. A participant returns them
//! as data ([`FollowUp`]); the applier runs them ([`FollowUp::run`]), off the executor, and
//! returns what they say ([`Done`]) for the front ends to report.

use crate::capture::clipboard;
use crate::i18n::Text;
use crate::ipc::IpcError;
use crate::look::schedule::{self, Schedule};
use crate::night_light;
use crate::outputs::lid;
use crate::power::idle;
use crate::wallpaper;

/// Something to do after a change.
#[derive(Debug, Clone, PartialEq)]
pub enum FollowUp {
    /// The clipboard history's watcher follows its switch and size
    /// ([`clipboard::follow`]).
    SyncClipboard {
        /// Whether the history is on.
        on: bool,
        /// How many entries it keeps.
        max: u32,
    },
    /// The night light's tool follows its settings ([`night_light::sync_with`]).
    SyncNightLight {
        /// The settings.
        settings: night_light::Settings,
        /// Whether the user's config starts a night light itself.
        external: bool,
    },
    /// The timer of the automatic style follows its settings ([`schedule::follow`]).
    SyncStyle {
        /// The automatic style; `None` stops the timer.
        schedule: Option<Schedule>,
    },
    /// swayidle follows the idle settings ([`idle::sync_with`]).
    SyncIdle {
        /// The settings.
        settings: idle::Settings,
        /// Whether the user's config starts swayidle itself.
        external: bool,
    },
    /// The lid's switch is bound in sway or not, and the lid applied as it is
    /// ([`lid::sync`]).
    SyncLid {
        /// Whether the switch is on (and the user's config doesn't bind the lid).
        on: bool,
    },
    /// The timers of the wallpaper collections start again for `timers`
    /// ([`wallpaper::reschedule`]), if a systemd user manager runs them.
    RescheduleWallpaper {
        /// The timers the collections ask for.
        timers: Vec<wallpaper::Timer>,
    },
    /// The open workspaces get the names stored now, and lose those that are gone
    /// ([`crate::outputs::names::name_open`]).
    NameWorkspaces {
        /// The names, by workspace number.
        names: std::collections::BTreeMap<u32, String>,
    },
    /// The systemd user manager reads environment.d again.
    ReloadUserManager,
    /// The XDG desktop portals that run start again with their configuration (and
    /// xdg-desktop-portal-wlr with them).
    RestartPortals,
    /// xdg-desktop-portal-wlr starts again with its configuration.
    RestartScreencast,
}

/// What a [`FollowUp`] did.
#[derive(Debug)]
pub enum Done {
    /// The clipboard history's watcher.
    Clipboard(Result<clipboard::Synced, clipboard::SyncError>),
    /// The night light's tool; `external` as the follow-up said.
    NightLight {
        /// What the sync did.
        result: Result<night_light::Synced, night_light::SyncError>,
        /// Whether the user's config starts a night light itself.
        external: bool,
    },
    /// The timer of the automatic style.
    Style(Result<(), Text>),
    /// swayidle; `external` as the follow-up said.
    Idle {
        /// What the sync did.
        result: Result<idle::Synced, idle::SyncError>,
        /// Whether the user's config starts swayidle itself.
        external: bool,
    },
    /// The lid's switch in sway, and the panels.
    Lid(Result<(), IpcError>),
    /// The names of the open workspaces.
    Workspaces(Result<(), IpcError>),
    /// The timers of the wallpaper collections.
    Wallpaper(Result<(), wallpaper::CycleError>),
    /// A service; the error `systemctl` reported.
    Service(Result<(), String>),
}

impl FollowUp {
    /// Does it: a program is followed on a thread of the blocking pool (it may wait for a lock),
    /// a service through `systemctl`.
    pub async fn run(self) -> Done {
        match self {
            Self::SyncClipboard { on, max } => Done::Clipboard(
                blocking::unblock(move || clipboard::follow(move || (on, max))).await,
            ),
            Self::SyncNightLight { settings, external } => Done::NightLight {
                result: blocking::unblock(move || night_light::sync_with(|| settings, external))
                    .await,
                external,
            },
            Self::SyncStyle { schedule } => {
                // darkman turns the style while it runs.
                let schedule = match schedule {
                    Some(_) if schedule::darkman_runs().await => None,
                    schedule => schedule,
                };
                let now = schedule::clock();
                Done::Style(
                    schedule::follow(schedule.as_ref(), &crate::systemd::program(), &now).await,
                )
            }
            Self::SyncIdle { settings, external } => Done::Idle {
                result: blocking::unblock(move || idle::sync_with(|| settings, external)).await,
                external,
            },
            Self::SyncLid { on } => {
                let profiles = blocking::unblock(|| {
                    crate::paths::Paths::from_env().ok().and_then(|paths| {
                        crate::outputs::profiles::Profiles::load(paths.displays()).ok()
                    })
                })
                .await;
                let lid_closed = crate::power::logind::lid_closed(&crate::power::Bus::System).await;
                Done::Lid(lid::sync(on, lid_closed, profiles.as_ref()).await)
            }
            Self::RescheduleWallpaper { timers } => {
                // Without a user manager, the pictures change at login only.
                if !wallpaper::has_timers() {
                    return Done::Wallpaper(Ok(()));
                }
                Done::Wallpaper(wallpaper::reschedule(&timers, &wallpaper::program()).await)
            }
            Self::NameWorkspaces { names } => {
                let named = async {
                    let mut client = crate::ipc::Client::connect().await?;
                    crate::outputs::names::name_open_with(&mut client, &names).await
                };
                Done::Workspaces(named.await.map(drop))
            }
            Self::ReloadUserManager => {
                Done::Service(crate::environment::reload_user_manager().await)
            }
            Self::RestartPortals => Done::Service(crate::environment::portals::restart().await),
            Self::RestartScreencast => {
                Done::Service(crate::environment::screencast::restart().await)
            }
        }
    }
}

impl FollowUp {
    /// Whether the session has what it does from its start, for the stored settings: the hook
    /// at login started the timers of the collections, and every change since started them
    /// again. Starting them once more would put the next picture off. The hooks gave the open
    /// workspaces their names and started the timer of the automatic style too. The night light's tool, swayidle and the clipboard history's
    /// watcher follow once more instead, since the hook may have found their lock held.
    pub(crate) fn in_place_at_start(&self) -> bool {
        matches!(
            self,
            Self::RescheduleWallpaper { .. } | Self::NameWorkspaces { .. } | Self::SyncStyle { .. }
        )
    }
}

/// `follow_ups` without the ones another one does already: restarting the portals restarts
/// xdg-desktop-portal-wlr too.
pub fn merged(follow_ups: Vec<FollowUp>) -> Vec<FollowUp> {
    let portals = follow_ups.contains(&FollowUp::RestartPortals);
    let mut kept: Vec<FollowUp> = Vec::with_capacity(follow_ups.len());
    for follow_up in follow_ups {
        let covered = portals && follow_up == FollowUp::RestartScreencast;
        if !covered && !kept.contains(&follow_up) {
            kept.push(follow_up);
        }
    }
    kept
}
