// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The setting of the laptop's lid on the Displays page: whether the built-in panel turns off
//! when the lid closes while another display is on.
//!
//! It has no sway directive: while it is on, `80-hooks.conf` binds the lid's switch to
//! `sway-things hook lid` ([`crate::outputs::lid`]). The key is defined here and re-exported by
//! [`crate::outputs::lid`], so the registry stays the bottom layer.

use super::{Page, Setting};
use crate::msg;

/// The key of the switch.
pub const ENABLED: &str = "lid.panel_off";

pub(super) fn settings() -> Vec<Setting> {
    vec![
        Setting::toggle(ENABLED, Page::Displays, false)
            .section(msg!("Laptop Lid"))
            .title(msg!("Turn off the built-in display when the lid closes"))
            .subtitle(msg!(
                "While another display is on, its workspaces move there and come back when the lid \
                 opens. With no other display on, the system decides what closing the lid does."
            ))
            .keywords(&[
                msg!("lid"),
                msg!("laptop"),
                msg!("clamshell"),
                msg!("docked"),
                msg!("built-in display"),
                msg!("bindswitch"),
            ])
            .build(),
    ]
}
