// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Several stored values changed as one.

use std::time::Instant;

use super::{Applier, ApplyError};
use crate::generate::Validate;
use crate::include::WriteAccess;
use crate::state::{State, StateError};

impl<V: Validate> Applier<V> {
    /// Changes the stored values as `change` does: all of it or, after an error, nothing. For what
    /// looks the same in the session before and after, such as a collection with a new name:
    /// nothing is sent to it, and no safety net waits.
    ///
    /// # Errors
    ///
    /// [`ApplyError::PendingChange`] while a restore or an import waits to be kept, and
    /// [`ApplyError::State`] with the error of `change`.
    pub fn store_together(
        &mut self,
        change: impl FnOnce(&mut State) -> Result<(), StateError>,
        _access: &WriteAccess,
    ) -> Result<(), ApplyError> {
        self.whole_waits()?;
        let mut state = self.state.clone();
        change(&mut state)?;
        self.state = state;
        if self.state.is_dirty() {
            self.unsaved_since = Some(Instant::now());
        }
        Ok(())
    }
}
