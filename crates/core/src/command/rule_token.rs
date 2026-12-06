// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The token that makes a `for_window` rule sent to the running sway new to it.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// How many tokens this process has made.
static MADE: AtomicU64 = AtomicU64::new(0);

/// A word that makes a `for_window` rule sent to the running sway differ from every rule sent
/// before it, so sway appends it ([`SwayCmd::render_live`](super::SwayCmd::render_live)).
///
/// sway skips a runtime rule whose criteria and command equal one it has and can't remove one,
/// and a new window runs the matching rules in order. A value sent again would otherwise not be
/// the last rule, and new windows would get the one sent in between.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleToken(String);

impl RuleToken {
    /// A token no other rule has had: `st-`, then the time since the epoch in nanoseconds, the
    /// process id and a counter of this process, in hexadecimal.
    pub fn fresh() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        let count = MADE.fetch_add(1, Ordering::Relaxed);
        Self(format!("st-{nanos:x}-{:x}-{count:x}", std::process::id()))
    }

    /// A given token, for tests.
    #[cfg(test)]
    pub(crate) fn fixed(word: &str) -> Self {
        Self(word.to_owned())
    }
}

impl fmt::Display for RuleToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
