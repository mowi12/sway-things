// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Filling the cells a widget's constructor sets once: right after `glib::Object::new()` nothing
//! has set them, so a set can't fail.

use std::cell::OnceCell;

/// Puts `value` into `cell`, which a constructor fills once. A cell that is full already keeps its
/// value, as `OnceCell::set` does.
pub fn init<T>(cell: &OnceCell<T>, value: T) {
    // Full only if a constructor ran twice on the same object, which none does.
    drop(cell.set(value));
}
