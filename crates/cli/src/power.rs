// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! `power-profile`: the power profile of the Power & Battery page from the command line, through
//! [`sway_things_core::power`].

use clap::{Subcommand, ValueEnum};
use sway_things_core::i18n::Text;
use sway_things_core::msg;
use sway_things_core::power::{Bus, PowerProfiles, Profile};

use super::{Exit, fail_with};
use crate::Stream;

/// A command of `sway-things power-profile`.
#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum PowerProfileAction {
    /// Print the active profile
    Get,
    /// Switch to a profile
    Set {
        /// The profile
        #[arg(value_enum)]
        profile: ProfileArg,
    },
}

/// A power profile, as `powerprofilesctl` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ProfileArg {
    /// Lower performance and longer battery life
    PowerSaver,
    /// Standard performance and power use
    Balanced,
    /// High performance and power use, where the computer offers it
    Performance,
}

impl From<ProfileArg> for Profile {
    fn from(profile: ProfileArg) -> Self {
        match profile {
            ProfileArg::PowerSaver => Self::PowerSaver,
            ProfileArg::Balanced => Self::Balanced,
            ProfileArg::Performance => Self::Performance,
        }
    }
}

/// `power-profile`: prints or switches the profile of power-profiles-daemon on `bus`.
pub(super) async fn power_profile(
    action: &PowerProfileAction,
    bus: &Bus,
    out: &mut Stream<'_>,
    err: &mut Stream<'_>,
) -> Exit {
    let profiles = match PowerProfiles::connect(bus).await {
        Ok(profiles) => profiles,
        Err(error) => return fail_with(err, &error.text()),
    };
    let read = match profiles.profiles().await {
        Ok(read) => read,
        Err(error) => return fail_with(err, &error.text()),
    };
    match action {
        PowerProfileAction::Get => {
            match read.active {
                Some(profile) => writeln!(out, "{}", profile.id()),
                None => return fail_with(err, &msg!("The active profile is unknown").into()),
            }
            if let Some(degraded) = read.degraded_text() {
                writeln!(err, "{}", degraded.translated());
            }
            Exit::Ok
        }
        PowerProfileAction::Set { profile } => {
            let profile = Profile::from(*profile);
            if !read.available.contains(&profile) {
                let text = Text::new(msg!("This computer doesn't offer the profile {profile}"))
                    .arg("profile", profile.id());
                let _ = fail_with(err, &text);
                return Exit::Usage;
            }
            match profiles.set_profile(profile).await {
                Ok(()) => Exit::Ok,
                Err(error) => fail_with(err, &error.text()),
            }
        }
    }
}
