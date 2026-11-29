// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Reading and following the Settings portal's `color-scheme` on a private bus
//! (`environment::portals::stand_in`).
//!
//! These tests need `dbus-daemon`, so a plain `cargo test` skips them.
//! `scripts/check-integration.sh` runs them with `--ignored` in the containers.

use std::error::Error;

use async_io::block_on;
use futures_lite::StreamExt;
use sway_things_core::environment::portals::appearance::ColorScheme;
use sway_things_core::environment::portals::stand_in::StandIn;

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

#[test]
#[ignore = "needs dbus-daemon; run scripts/check-integration.sh"]
fn the_color_scheme_is_read_from_a_new_portal_and_from_an_old_one() -> Result<()> {
    block_on(async {
        let new = StandIn::start(Some(ColorScheme::Dark), true).await?;
        assert_eq!(
            new.appearance().await?.color_scheme().await,
            Some(ColorScheme::Dark)
        );
        // Before version 2 only `Read`, with the value in one more variant.
        let old = StandIn::start(Some(ColorScheme::Light), false).await?;
        assert_eq!(
            old.appearance().await?.color_scheme().await,
            Some(ColorScheme::Light)
        );
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon; run scripts/check-integration.sh"]
fn a_backend_without_the_setting_reports_none() -> Result<()> {
    block_on(async {
        let stand_in = StandIn::start(None, true).await?;
        assert_eq!(stand_in.appearance().await?.color_scheme().await, None);
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon; run scripts/check-integration.sh"]
fn a_change_of_the_color_scheme_is_followed() -> Result<()> {
    block_on(async {
        let stand_in = StandIn::start(Some(ColorScheme::Default), true).await?;
        let appearance = stand_in.appearance().await?;
        let mut changes = appearance.changes().await?;
        stand_in.set(ColorScheme::Dark).await?;
        stand_in.set(ColorScheme::Light).await?;
        assert_eq!(changes.next().await, Some(ColorScheme::Dark));
        assert_eq!(changes.next().await, Some(ColorScheme::Light));
        assert_eq!(appearance.color_scheme().await, Some(ColorScheme::Light));
        Ok(())
    })
}
