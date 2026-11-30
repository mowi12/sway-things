// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Following the reloads of sway's config in a session, whoever asks for them, so the changes
//! that waited for one ([`Waiting`](super::Waiting)) count as in effect.

use std::path::PathBuf;

use crate::ipc::{Client, IpcError, Reloads};

/// The reloads of sway's config in one session, on a connection of its own.
#[derive(Debug)]
pub struct ReloadWatch {
    reloads: Reloads,
}

impl ReloadWatch {
    /// Connects to the session on `socket` and subscribes to its reloads.
    ///
    /// # Errors
    ///
    /// The errors of [`Client::connect_to`] and of subscribing.
    pub async fn connect(socket: impl Into<PathBuf>) -> Result<Self, IpcError> {
        let client = Client::connect_to(socket).await?;
        Ok(Self {
            reloads: Reloads::start(&client).await?,
        })
    }

    /// Waits until sway reloaded its config. `None` once sway closed the connection.
    ///
    /// # Errors
    ///
    /// An event that can't be read; the events after it still come.
    pub async fn next(&mut self) -> Option<Result<(), IpcError>> {
        self.reloads.next().await
    }
}
