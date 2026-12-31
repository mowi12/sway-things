// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Core of Sway Things: settings registry, state, generators, sway config parser, IPC and backends.
//!
//! This crate has no GTK dependency; it uses GIO only to read and write GSettings. Both the `sway-things` CLI and the `sway-things-gui` app build on it.

#![warn(missing_docs)]
#![deny(clippy::print_stdout)]

pub mod apply;
pub mod apps;
mod atomic;
pub mod bar;
pub mod best_effort;
pub mod bindings;
pub mod bluetooth;
pub mod brightness;
pub mod capture;
pub mod channel;
pub mod child;
pub mod command;
pub mod conflict;
pub mod cursor;
pub mod dbus;
pub mod delegate;
pub mod devices;
pub mod doctor;
pub mod editor;
pub mod environment;
#[cfg(test)]
mod fake_program;
pub mod generate;
pub mod gsettings;
pub mod helpers;
pub mod home;
pub mod hook_program;
pub mod i18n;
pub mod include;
pub mod ipc;
pub mod live;
pub mod look;
pub mod manifest;
pub mod network;
pub mod night_light;
pub mod notifications;
pub mod os_release;
pub mod outputs;
pub mod packages;
pub mod participant;
pub mod paths;
pub mod power;
pub mod printers;
pub mod push;
pub mod region;
pub mod registry;
pub mod scanners;
pub mod session;
pub(crate) mod shared;
pub mod shell;
pub mod sound;
pub mod state;
pub mod sway_config;
pub mod sway_outputs;
pub mod swayosd;
pub mod system;
pub mod systemd;
pub mod theme;
pub mod ui_state;
pub mod version;
pub mod view;
pub mod wallpaper;
pub mod watch;
pub mod xkb;
