// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The number field of the UI library with the names of its buttons.

use sway_things_ui::number::{Names, number};

use crate::i18n::{msg, tr};

/// `spin` with its buttons.
pub fn boxed(spin: &gtk::SpinButton) -> gtk::Box {
    number(
        spin,
        Names {
            less: tr(msg!("Less")),
            more: tr(msg!("More")),
        },
    )
}
