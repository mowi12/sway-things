// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The end of a cairo drawing step in a draw function, which has nobody to tell about a failure.

/// Drops the result of a cairo step (`paint`, `fill`, `stroke`). It fails only on a context in an
/// error state, which leaves the area as it was; GTK draws it again with the next frame.
pub fn done(result: Result<(), gtk::cairo::Error>) {
    let (Ok(()) | Err(_)) = result;
}
