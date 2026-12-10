// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The checks of the laptop's lid ([`crate::outputs::lid`]): while its switch is on, the user's
//! config binds the lid too, or logind does something else than nothing when the lid closes with
//! another display on.

use super::{Checkup, Code, Finding, Severity, place};
use crate::generate::Validate;
use crate::i18n::Text;
use crate::msg;
use crate::outputs::lid;
use crate::power::logind::Action;

impl<V: Validate> Checkup<'_, V> {
    /// The lid's switch is on while a line of the user's config binds the lid, which sway runs
    /// instead of ours, or while logind acts on the lid when another display is on.
    pub(super) fn lid(&self, findings: &mut Vec<Finding>) {
        let key = lid::ENABLED;
        if !lid::is_on(self.state) {
            return;
        }
        if let Some(line) = lid::own_lines(self.status.config()).first() {
            findings.push(
                Finding::new(
                    Code::LidBoundTwice,
                    Severity::Warning,
                    Text::new(msg!(
                        "{key} is on, but your config binds the lid itself at {place}, and sway \
                         runs that binding instead."
                    ))
                    .arg("key", key)
                    .arg("place", place(&line.file, line.line)),
                )
                .with_hint(msg!(
                    "Remove that line to have Sway Things turn the built-in display off with the \
                     lid, or turn the setting off."
                ))
                .at(&line.file, line.line)
                .for_setting(key, None),
            );
        }
        if let Some(action) = self
            .lid_docked
            .as_ref()
            .filter(|action| **action != Action::Ignore)
        {
            findings.push(
                Finding::new(
                    Code::LidDocked,
                    Severity::Warning,
                    Text::new(msg!(
                        "{key} is on, but logind also acts when the lid closes with another \
                         display on: {action}."
                    ))
                    .arg("key", key)
                    .text("action", action.text()),
                )
                .with_hint(msg!(
                    "Set HandleLidSwitchDocked=ignore. “Change…” under “Lid and Power Button” on \
                     the Power & Battery page shows the command."
                ))
                .for_setting(key, None),
            );
        }
    }
}
