// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! `hook idle`: starts or ends swayidle as the Lock Screen page says, through
//! [`sway_things_core::power::idle`], and, with an action, does what swayidle asks: lock the
//! screen, turn the screens off or on, suspend on one power source.

use std::path::Path;
use std::time::Duration;

use clap::{Subcommand, ValueEnum};
use sway_things_core::capture::notify::{Notification, Notifier};
use sway_things_core::command::{IdleAction, PowerSource};
use sway_things_core::generate::Validate;
use sway_things_core::i18n::{tr, trf};
use sway_things_core::msg;
use sway_things_core::power::Bus;
use sway_things_core::power::idle::{self, Synced};
use sway_things_core::power::lock_screen;

use super::{Exit, Io, Session, fail_with};
use crate::Stream;

/// What `hook idle` does for swayidle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Subcommand)]
pub enum IdleCommand {
    /// Lock the screen with swaylock and the look of the Lock Screen page, unless it is locked;
    /// returns once it is
    Lock,
    /// Turn every screen off
    ScreensOff,
    /// Turn every screen on again
    ScreensOn,
    /// Suspend the computer through logind, if it runs on the power source given
    Suspend {
        /// The power source the timeout is for
        #[arg(long = "on", value_enum, value_name = "SOURCE")]
        on: SourceArg,
    },
}

/// A power source, as swayidle's timeouts name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SourceArg {
    /// On battery
    Battery,
    /// Plugged in, or without a battery
    Ac,
}

impl IdleCommand {
    /// The core's action this one is: the line swayidle runs it by.
    pub fn action(self) -> IdleAction {
        match self {
            Self::Lock => IdleAction::Lock,
            Self::ScreensOff => IdleAction::ScreensOff,
            Self::ScreensOn => IdleAction::ScreensOn,
            Self::Suspend { on } => IdleAction::Suspend(match on {
                SourceArg::Battery => PowerSource::Battery,
                SourceArg::Ac => PowerSource::Ac,
            }),
        }
    }
}

/// Whether the user's config of `session` starts swayidle itself.
fn starts_its_own<V>(session: &Session<V>) -> bool {
    !idle::own_lines(session.status.config()).is_empty()
}

/// `hook idle`: has swayidle follow the settings of `session` ([`idle::sync`]) and says on
/// stderr why it runs none. [`Exit::Failure`] if it couldn't look, or swayidle can't run as set.
pub(super) fn hook_idle<V: Validate>(session: &Session<V>, io: &mut Io<'_, '_, '_>) -> Exit {
    let external = starts_its_own(session);
    // Read again once no other process changes it: that one may have saved newer settings.
    let mut state = session.applier.state().clone();
    let settings = move || {
        state.reload();
        idle::Settings::of(&state)
    };
    match idle::sync_with(settings, external) {
        Ok(synced) => {
            report(&synced, external, io.err);
            if synced.problem.is_some() {
                Exit::Failure
            } else {
                Exit::Ok
            }
        }
        Err(error) => fail_with(io.err, &error.text()),
    }
}

/// Says on `err` why swayidle doesn't run, if it doesn't.
pub(super) fn report(synced: &Synced, external: bool, err: &mut Stream<'_>) {
    if let Some(foreign) = &synced.foreign {
        writeln!(
            err,
            "{}",
            trf(
                msg!("Your own swayidle already runs as process {pid}, so Sway Things starts none"),
                &[("pid", &foreign.pid)],
            )
        );
    } else if external {
        writeln!(
            err,
            "{}",
            tr(msg!(
                "Your sway config starts swayidle itself, so Sway Things starts none"
            ))
        );
    }
    if let Some(problem) = &synced.problem {
        writeln!(err, "{}", super::error_line(&problem.text().translated()));
    }
}

/// Shows a notification that the screen isn't locked, for `reason`: nobody reads swayidle's
/// output. The computer may be about to sleep, so it doesn't wait long for the server.
async fn tell_unlocked(reason: &str) {
    let notification = Notification {
        summary: tr(msg!("The screen isn't locked")).to_owned(),
        body: reason.to_owned(),
        timeout: 0,
        ..Notification::default()
    };
    let show = async {
        if let Ok(notifier) = Notifier::connect().await {
            // Without a server there is only the output, which has it too.
            drop(notifier.show(&notification).await);
        }
    };
    futures_lite::future::or(show, async {
        async_io::Timer::after(Duration::from_secs(1)).await;
    })
    .await;
}

/// `hook idle <action>`: what swayidle runs. Each reads only what it needs, so the lock before
/// sleep doesn't wait for the settings to load.
pub(super) async fn hook_idle_action(command: IdleCommand, err: &mut Stream<'_>) -> Exit {
    match command.action() {
        IdleAction::Lock => {
            let (locked, problem) = lock_screen::lock_as_set().await;
            if let Some(problem) = problem {
                writeln!(err, "{}", super::error_line(&problem.text().translated()));
            }
            match locked {
                Ok(_) => Exit::Ok,
                Err(error) => {
                    tell_unlocked(&error.text().translated()).await;
                    fail_with(err, &error.text())
                }
            }
        }
        IdleAction::ScreensOff | IdleAction::ScreensOn => {
            let on = command.action() == IdleAction::ScreensOn;
            match idle::screens(on).await {
                Ok(()) => Exit::Ok,
                Err(error) => fail_with(err, &error.text()),
            }
        }
        IdleAction::Suspend(source) => {
            let supplies = Path::new("/sys/class/power_supply");
            match idle::suspend_on(source, &Bus::System, supplies).await {
                Ok(_) => Exit::Ok,
                Err(error) => fail_with(err, &error.text()),
            }
        }
    }
}
