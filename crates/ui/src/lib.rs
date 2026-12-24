// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! `sway-things-ui`: the components, the look and the motion of the Sway Things app.
//!
//! A component takes plain values and reports what the user did. It knows no setting, no page, no
//! D-Bus and no sway: of the core it uses only the color math ([`sway_things_core::theme`] with its
//! [`Color`](sway_things_core::command::Color)). So every component can be shown
//! in every state without touching the system.
//!
//! - [`motion`]: the only place for durations, and the spring everything that moves uses.
//! - [`tokens`] and [`style`]: the colors and sizes of the look, and its stylesheet.

#![warn(missing_docs)]

pub mod motion;
pub mod style;
pub mod tokens;
