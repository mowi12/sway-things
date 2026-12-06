// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Bindings sent to a real sway or SwayFX, pressed on a virtual keyboard.
//!
//! These tests switch sway's binding mode, which the other tests of a running sway expect to be
//! the default one, so they are a test binary of their own: cargo runs one after the other.
//! They need a running compositor, so a plain `cargo test` skips them;
//! `scripts/check-integration.sh` runs them with `--ignored`, with `SWAYSOCK` pointing at it.

use std::error::Error;
use std::future::Future;
use std::time::Duration;

use async_io::{Timer, block_on};
use futures_lite::future;
use sway_things_core::bindings::ours;
use sway_things_core::command::{SwayCmd, SwayText};
use sway_things_core::ipc::Client;
use sway_things_core::sway_config::bindings::Modifiers;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Runs a test, which fails instead of hanging if sway doesn't answer.
fn run(test: impl Future<Output = Result<()>>) -> Result<()> {
    block_on(future::or(test, async {
        Timer::after(Duration::from_secs(30)).await;
        Err("sway didn't answer within 30 seconds".into())
    }))
}

/// Presses `key` on a virtual keyboard (`wtype`, run by sway, which gives it its display) and
/// waits until sway is in the binding mode `mode`.
async fn press_into(sway: &mut Client, key: &str, mode: &str) -> Result<()> {
    sway.run(&SwayCmd::exec(
        SwayText::new(format!("wtype -k {key}"))?,
        false,
    ))
    .await?;
    while sway.binding_state().await? != mode {
        Timer::after(Duration::from_millis(50)).await;
    }
    Ok(())
}

/// After `mode <name>`, sway keeps the quotes of an IPC message, so a binding of a mode is sent
/// like a config line: once pressed, its keys run its command, here leaving the mode. The mode
/// is one of the binding fixtures, so the modes sway has stay those of the config.
#[test]
#[ignore = "needs a running sway; run scripts/check-integration.sh"]
fn bindings_of_a_mode_sent_live_run_when_pressed() -> Result<()> {
    run(async {
        let mut sway = Client::connect().await?;
        for item in [
            "bindsym F14 mode \"two words\"",
            "mode \"two words\" bindsym F13 mode \"default\"",
        ] {
            let line = ours::parse_item(item)?;
            sway.run(&line.live_cmd(Modifiers::SUPER, true)?).await?;
        }
        press_into(&mut sway, "F14", "two words").await?;
        press_into(&mut sway, "F13", "default").await?;
        Ok(())
    })
}
