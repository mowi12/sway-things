// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Passwords and keys in types that can be printed for debugging, without being printed there.

use std::fmt;
use std::ops::{Deref, DerefMut};

/// A password, a key or several of them: everything a `T` does, but `{:?}` shows only that it
/// is hidden.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Hidden<T>(pub T);

impl<T> fmt::Debug for Hidden<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("(hidden)")
    }
}

impl<T> Deref for Hidden<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T> DerefMut for Hidden<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

impl<T> From<T> for Hidden<T> {
    fn from(value: T) -> Self {
        Self(value)
    }
}

#[cfg(test)]
mod tests {
    use super::super::enterprise::Enterprise;
    use super::super::wireguard::WireGuard;

    #[test]
    fn what_is_printed_for_debugging_has_no_password() {
        let enterprise = Enterprise {
            identity: "ada".to_owned(),
            password: "hunter2".to_owned().into(),
            key_password: "hunter2".to_owned().into(),
            ..Enterprise::default()
        };
        let wireguard = WireGuard {
            private_key: "hunter2".to_owned().into(),
            ..WireGuard::default()
        };
        let printed = format!("{enterprise:?} {wireguard:?}");
        assert!(
            printed.contains("ada") && !printed.contains("hunter2"),
            "{printed}"
        );
    }
}
