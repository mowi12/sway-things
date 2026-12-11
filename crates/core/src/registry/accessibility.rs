// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Settings of the Accessibility page: the aids GTK and libadwaita apps read from GSettings
//! instead of asking sway. Like those of Apps Look & Feel, none of them has a sway directive:
//! each is copied to its GSettings key ([`crate::gsettings`]), and a row without a stored value
//! shows what GSettings has now. Each switch takes its key as it is, with the schema's default.
//!
//! The page also points to the aids on other pages ([`Page::links`]).

use super::look::INTERFACE;
use super::{Page, Setting};
use crate::msg;

/// The schema of the accessibility keys GTK and libadwaita read: high contrast, status shapes.
pub const A11Y_INTERFACE: &str = "org.gnome.desktop.a11y.interface";

pub(super) fn settings() -> Vec<Setting> {
    vec![
        Setting::toggle("accessibility.high_contrast", Page::Accessibility, false)
            .section(msg!("Seeing"))
            .title(msg!("High contrast"))
            .subtitle(msg!("Stronger colors and borders in apps that follow it"))
            .keywords(&[
                msg!("contrast"),
                msg!("visibility"),
                msg!("low vision"),
                msg!("colors"),
            ])
            .gsettings(A11Y_INTERFACE, "high-contrast")
            .build(),
        Setting::toggle("accessibility.status_shapes", Page::Accessibility, false)
            .section(msg!("Seeing"))
            .title(msg!("Status shapes"))
            .subtitle(msg!(
                "Switches and other controls show a shape as well as a color"
            ))
            .keywords(&[
                msg!("color blindness"),
                msg!("colorblind"),
                msg!("shapes"),
                msg!("switch"),
            ])
            .gsettings(A11Y_INTERFACE, "show-status-shapes")
            .build(),
        Setting::toggle("accessibility.animations", Page::Accessibility, true)
            .section(msg!("Seeing"))
            .title(msg!("Animations"))
            .subtitle(msg!(
                "Motion in apps, such as sliding pages and fading menus"
            ))
            .keywords(&[
                msg!("reduce animations"),
                msg!("reduce motion"),
                msg!("motion sickness"),
                msg!("transitions"),
                msg!("effects"),
            ])
            .gsettings(INTERFACE, "enable-animations")
            .build(),
        Setting::toggle("accessibility.hide_scrollbars", Page::Accessibility, true)
            .section(msg!("Seeing"))
            .title(msg!("Hide scrollbars"))
            .subtitle(msg!(
                "Scrollbars show only while you scroll or point at them"
            ))
            .keywords(&[
                msg!("always show scrollbars"),
                msg!("scrollbars"),
                msg!("overlay scrollbars"),
                msg!("scrolling"),
            ])
            .gsettings(INTERFACE, "overlay-scrolling")
            .build(),
        Setting::toggle("accessibility.cursor_blink", Page::Accessibility, true)
            .section(msg!("Typing"))
            .title(msg!("Blinking text cursor"))
            .subtitle(msg!("The cursor in text fields blinks"))
            .keywords(&[
                msg!("cursor blinking"),
                msg!("caret"),
                msg!("text cursor"),
                msg!("blink"),
            ])
            .gsettings(INTERFACE, "cursor-blink")
            .build(),
    ]
}
