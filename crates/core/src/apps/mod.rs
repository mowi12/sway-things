// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Apps & Autostart page: the terminal and launcher the main keys open, the default apps,
//! and everything that starts with the session.
//!
//! - [`entry`]: desktop entries, read as the Desktop Entry Specification says, their command
//!   line split into arguments and never passed through a shell.
//! - [`installed`]: the installed apps under their desktop file IDs.
//! - [`launchers`]: the terminals and launchers, and the bindings of `$mod+Return` and `$mod+d`
//!   Sway Things writes for them through the bindings of the Keyboard Shortcuts page.
//! - [`mime`]: the default apps: what the MIME apps lists say now and which one wins, and our
//!   own `sway-mimeapps.list`.
//! - [`autostart`]: the `exec` lines of Sway Things in `70-autostart.conf`, the user's own `exec`
//!   lines, the XDG autostart entries with what runs them, and our `Hidden=true` overrides.
//! - [`files`]: the files of other programs Sway Things writes for the page, each only if it is
//!   its own.
//! - [`launch`]: starting an app by its desktop file ID, for `sway-things hook launch`.
//! - [`windows`]: the apps with open windows, for picking one by its windows.

pub mod autostart;
pub mod entry;
pub mod files;
pub mod installed;
pub mod launch;
pub mod launchers;
pub mod mime;
#[cfg(test)]
mod tests;
pub mod windows;

pub use installed::App;
