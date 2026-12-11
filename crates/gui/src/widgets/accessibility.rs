// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Accessibility page's own part, which [`PageView`](super::PageView) adds above the rows
//! built from the registry: a note when its settings can't reach apps. GTK 4.22 and later read
//! them only from a Settings portal, so the note also shows while none runs.

use crate::i18n::{msg, tr};

/// The note above the page's rows: that GSettings lacks the schema or keeps nothing, or else
/// that no Settings portal passes the settings on (hidden unless so).
pub fn note() -> gtk::Widget {
    super::look::note_with(tr(msg!(
        "Newer GTK apps don't see these settings, because no desktop portal passes them on. \
         Install xdg-desktop-portal-gtk, then log in again."
    )))
}
