// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Following CUPS's state without reading all of it every time: a pull subscription to the
//! events of every printer and job.
//!
//! CUPS delivers pull events only when asked (`Get-Notifications` answers at once and never
//! waits for one), so the caller still asks every few seconds, but that is one small request
//! instead of the three a [`Snapshot`] takes, and the snapshot is read only after an event. The
//! subscription has a short lease that each call renews in time, so one left behind by a closed
//! app ends by itself: CUPS allows 100 subscriptions in all by default. Where CUPS refuses the
//! subscription, every call reads a snapshot, as without one.

use std::time::{Duration, Instant};

use super::cups::{CallError, Subscription};
use super::{Cups, Error, Snapshot};

/// The events that change what the Printers page shows. `job-progress` (each page printed) is
/// left out: the page doesn't show it.
const EVENTS: [&str; 11] = [
    "printer-added",
    "printer-deleted",
    "printer-modified",
    "printer-state-changed",
    "printer-config-changed",
    "printer-stopped",
    "job-created",
    "job-completed",
    "job-state-changed",
    "job-config-changed",
    "job-stopped",
];

/// How long CUPS keeps the subscription without a renewal.
const LEASE: Duration = Duration::from_secs(120);
/// How often the subscription is renewed: well within its lease.
const RENEW: Duration = Duration::from_secs(60);
/// How often everything is read even without an event: the ink levels, and CUPS's default
/// printer when another tool changes it, may change without one.
const FULL_READ: Duration = Duration::from_secs(30);
/// How long to wait before subscribing again after CUPS refused.
const RETRY: Duration = Duration::from_secs(60);

/// CUPS's state, followed through its events. See the [module](self).
#[derive(Debug)]
pub struct Watch {
    cups: Cups,
    /// The subscription with when it was last renewed, while there is one.
    subscription: Option<(Subscription, Instant)>,
    /// When CUPS last refused the subscription.
    refused: Option<Instant>,
    /// When the last snapshot was read.
    read: Option<Instant>,
}

impl Watch {
    /// Follows the CUPS `cups`; nothing is asked before the first [`poll`](Self::poll).
    pub fn new(cups: Cups) -> Self {
        Self {
            cups,
            subscription: None,
            refused: None,
            read: None,
        }
    }

    /// Whether CUPS sends events to this watch; `false` before the first [`poll`](Self::poll)
    /// and while CUPS refuses them.
    pub fn subscribed(&self) -> bool {
        self.subscription.is_some()
    }

    /// The state if it may have changed since the last call, `None` if not. The first call, and
    /// every call while CUPS refuses the subscription, reads it.
    ///
    /// # Errors
    ///
    /// As [`Cups::snapshot`].
    pub async fn poll(&mut self) -> Result<Option<Snapshot>, Error> {
        let now = Instant::now();
        if let Some((mut subscription, renewed)) = self.subscription.take() {
            match self.cups.notifications(&mut subscription).await {
                Ok(changed) => {
                    let renewed = if now.duration_since(renewed) >= RENEW {
                        match self.cups.renew(subscription.id, LEASE).await {
                            Ok(()) => Some(now),
                            // The next call subscribes again.
                            Err(_) => None,
                        }
                    } else {
                        Some(renewed)
                    };
                    self.subscription = renewed.map(|renewed| (subscription, renewed));
                    let due = self
                        .read
                        .is_none_or(|read| now.duration_since(read) >= FULL_READ);
                    if !changed && !due && self.subscription.is_some() {
                        return Ok(None);
                    }
                    return self.read(now).await.map(Some);
                }
                // It expired, or CUPS restarted: subscribe again below.
                Err(CallError::NotFound) => {}
                Err(error @ CallError::Unreachable(..)) => return Err(Cups::error(error)),
                Err(_) => self.refused = Some(now),
            }
        }
        let retry = self
            .refused
            .is_none_or(|refused| now.duration_since(refused) >= RETRY);
        if retry {
            match self.cups.subscribe(&EVENTS, LEASE).await {
                Ok(subscription) => {
                    self.subscription = Some((subscription, now));
                    self.refused = None;
                }
                Err(error @ CallError::Unreachable(..)) => return Err(Cups::error(error)),
                Err(_) => self.refused = Some(now),
            }
        }
        // Without a subscription, or with a new one: what happened before it isn't known.
        self.read(now).await.map(Some)
    }

    /// Cancels the subscription. A watch dropped without this leaves it to its lease.
    pub async fn stop(mut self) {
        if let Some((subscription, _)) = self.subscription.take() {
            #[allow(
                clippy::let_underscore_must_use,
                reason = "a subscription that can't be cancelled ends with its lease"
            )]
            let _ = self.cups.unsubscribe(subscription.id).await;
        }
    }

    /// Reads the snapshot, as of `now`.
    async fn read(&mut self, now: Instant) -> Result<Snapshot, Error> {
        let snapshot = self.cups.snapshot().await;
        // A read that failed counts too, so an unreachable CUPS isn't read twice per call.
        self.read = Some(now);
        snapshot
    }
}
