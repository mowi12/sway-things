// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! `sway-things-gui`: the GTK4 settings app of Sway Things.
//!
//! The app is plain gtk4-rs. Every building block is a widget in [`widgets`]; the [`window`] puts
//! them together.

#![warn(missing_docs)]

pub mod app;
pub mod apps;
pub mod args;
pub mod cell;
pub mod contrast;
pub mod draw;
pub mod editor;
pub mod i18n;
pub mod icons;
pub mod model;
pub mod names;
pub mod stalls;
pub mod style;
pub mod theme;
pub mod themes;
pub mod widgets;
pub mod window;
pub mod xkb;
