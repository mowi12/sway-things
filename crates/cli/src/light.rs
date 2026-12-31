// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! `brightness`, `night-light` and `hook night-light`: the Brightness & Night Light page from the
//! command line, through [`sway_things_core::brightness`] and [`sway_things_core::night_light`].

use std::path::Path;

use crate::Stream;

use clap::Subcommand;
use sway_things_core::brightness::{self, Device, Logind};
use sway_things_core::generate::Validate;
use sway_things_core::i18n::{Text, trf};
use sway_things_core::msg;
use sway_things_core::night_light::{self, ENABLED, Synced};

use super::change::{Change, set};
use super::{Command, Exit, Io, Prompt, Session, Switch, fail_with};

/// A command of `sway-things brightness`.
#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum BrightnessAction {
    /// Print the brightness in percent, or auto for a keyboard light the hardware drives
    Get,
    /// Set the brightness, in percent: 50% or 50
    Set {
        /// The brightness, from 0 to 100 (a backlight stays at 1 % at least)
        value: String,
    },
    /// Make it brighter by 5 %
    Up,
    /// Make it darker by 5 %, not below 1 % for a backlight
    Down,
}

/// The percent in `text`: `50%` or `50`, from 0 to 100.
fn parse_percent(text: &str) -> Option<u32> {
    let digits = text.trim().strip_suffix('%').unwrap_or(text.trim());
    digits.parse::<u32>().ok().filter(|percent| *percent <= 100)
}

/// What `brightness get` prints for a keyboard light in [`brightness::Level::Auto`]; scripts read
/// it, so it isn't translated.
const AUTO: &str = "auto";

/// The device `name` names below `root` (the place of `/sys/class`), or the screen's backlight.
fn device_of(root: &Path, name: Option<&str>) -> Result<Device, Text> {
    match name {
        Some(name) => brightness::device_in(root, name)
            .ok_or_else(|| Text::new(msg!("There is no backlight named {name}")).arg("name", name)),
        None => brightness::screen_in(root).ok_or_else(|| {
            Text::new(msg!(
                "This computer has no backlight that can be set, because /sys/class/backlight is \
                 empty"
            ))
        }),
    }
}

/// `brightness`: prints or changes the brightness of the backlight `device` (by its name in
/// sysfs, a keyboard light too), else of the screen's; `root` is the place of `/sys/class`.
pub(super) async fn brightness(
    root: &Path,
    action: &BrightnessAction,
    device: Option<&str>,
    out: &mut Stream<'_>,
    err: &mut Stream<'_>,
) -> Exit {
    let device = match device_of(root, device) {
        Ok(device) => device,
        Err(text) => return fail_with(err, &text),
    };
    let raw = match action {
        BrightnessAction::Get => {
            match device.percent() {
                Some(percent) => writeln!(out, "{percent}%"),
                None => writeln!(out, "{AUTO}"),
            }
            return Exit::Ok;
        }
        BrightnessAction::Set { value } => {
            let Some(percent) = parse_percent(value) else {
                let text = Text::new(msg!(
                    "{value} isn't a brightness. Write a percent from 0 to 100, such as 50%."
                ))
                .arg("value", value);
                let _ = fail_with(err, &text);
                return Exit::Usage;
            };
            device.raw_for(percent)
        }
        BrightnessAction::Up | BrightnessAction::Down => {
            let Some(raw) = device.stepped(*action == BrightnessAction::Up) else {
                return fail_with(
                    err,
                    &Text::new(msg!(
                        "The keyboard light is in auto mode. Set a percent with sway-things \
                         brightness set, or change it on the keyboard, with Fn+Space on ThinkPads."
                    )),
                );
            };
            raw
        }
    };
    let logind = match Logind::connect().await {
        Ok(logind) => logind,
        Err(error) => return fail_with(err, &error.text()),
    };
    match logind.set(&device, raw).await {
        Ok(()) => Exit::Ok,
        Err(error) => fail_with(err, &error.text()),
    }
}

/// `brightness` or `night-light` in `session`.
pub(super) async fn run<V: Validate>(
    command: &Command,
    session: &mut Session<V>,
    prompt: &mut impl Prompt,
    io: &mut Io<'_, '_, '_>,
) -> Exit {
    match command {
        Command::Brightness { action, device } => {
            brightness(
                brightness::sysfs(),
                action,
                device.as_deref(),
                io.out,
                io.err,
            )
            .await
        }
        Command::NightLight { switch } => night_light(*switch, session, prompt, io).await,
        _ => Exit::Ok,
    }
}

/// `night-light on|off|toggle`: stores the night light's switch as `set night_light.enabled`
/// does; [`super::run_for_user`] then has the tool follow it.
pub(super) async fn night_light<V: Validate>(
    switch: Switch,
    session: &mut Session<V>,
    prompt: &mut impl Prompt,
    io: &mut Io<'_, '_, '_>,
) -> Exit {
    let on = match switch {
        Switch::On => true,
        Switch::Off => false,
        Switch::Toggle => !night_light::Settings::of(session.applier.state()).on,
    };
    let text = on.to_string();
    let change = Change {
        key: ENABLED,
        device: None,
        text: &text,
        layer: None,
        yes: false,
    };
    set(session, &change, false, prompt, io).await
}

/// Whether the user's config of `session` starts a night light itself.
pub(super) fn starts_its_own<V>(session: &Session<V>) -> bool {
    !night_light::own_lines(session.status.config()).is_empty()
}

/// Has the night light's tool follow the settings of `session` ([`night_light::sync`]) and says
/// on `err` why it runs none. [`Exit::Failure`] only if it couldn't look.
pub(super) fn follow_night_light<V: Validate>(session: &Session<V>, err: &mut Stream<'_>) -> Exit {
    let external = starts_its_own(session);
    // Read again once no other process changes it: that one may have saved newer settings.
    let mut state = session.applier.state().clone();
    let settings = move || {
        state.reload();
        night_light::Settings::of(&state)
    };
    match night_light::sync_with(settings, external) {
        Ok(synced) => {
            report(&synced, external, err);
            if synced.problem.is_some() {
                Exit::Failure
            } else {
                Exit::Ok
            }
        }
        Err(error) => fail_with(err, &error.text()),
    }
}

/// Says on `err` why the night light runs none, if it doesn't.
pub(super) fn report(synced: &Synced, external: bool, err: &mut Stream<'_>) {
    if let Some(foreign) = &synced.foreign {
        writeln!(
            err,
            "{}",
            trf(
                msg!(
                    "Your own night light {program} already runs as process {pid}, so Sway Things \
                     starts none"
                ),
                &[("program", &foreign.program), ("pid", &foreign.pid)],
            )
        );
    } else if external {
        writeln!(
            err,
            "{}",
            sway_things_core::i18n::tr(msg!(
                "Your sway config starts a night light itself, so Sway Things starts none"
            ))
        );
    }
    if let Some(problem) = &synced.problem {
        writeln!(err, "{}", super::error_line(&problem.text().translated()));
    }
}

/// `hook night-light`: starts the tool as the settings say, or ends it.
pub(super) fn hook_night_light<V: Validate>(session: &Session<V>, io: &mut Io<'_, '_, '_>) -> Exit {
    follow_night_light(session, io.err)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use async_io::block_on;

    use super::{BrightnessAction, brightness, parse_percent};
    use crate::{Exit, Stream};

    /// A keyboard light as `thinkpad_acpi` reads it in auto mode: 3 of 2.
    fn auto_keyboard(root: &Path) {
        let dir = root.join("leds").join("tpacpi::kbd_backlight");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("brightness"), "3\n").unwrap();
        std::fs::write(dir.join("max_brightness"), "2\n").unwrap();
    }

    /// Runs `action` on the keyboard light below `root`: the exit, what it printed and said.
    fn run(root: &Path, action: &BrightnessAction) -> (Exit, String, String) {
        let (mut printed, mut said) = (Vec::new(), Vec::new());
        let exit = {
            let (mut out, mut err) = (Stream::new(&mut printed), Stream::new(&mut said));
            block_on(brightness(
                root,
                action,
                Some("tpacpi::kbd_backlight"),
                &mut out,
                &mut err,
            ))
        };
        (
            exit,
            String::from_utf8(printed).unwrap(),
            String::from_utf8(said).unwrap(),
        )
    }

    #[test]
    fn a_keyboard_light_in_auto_mode_reads_auto_and_has_no_step_up_or_down() {
        let root = tempfile::tempdir().unwrap();
        auto_keyboard(root.path());
        let (exit, printed, said) = run(root.path(), &BrightnessAction::Get);
        assert_eq!(
            (exit, printed.as_str(), said.as_str()),
            (Exit::Ok, "auto\n", "")
        );
        for action in [BrightnessAction::Up, BrightnessAction::Down] {
            let (exit, printed, said) = run(root.path(), &action);
            assert_eq!(exit, Exit::Failure);
            assert_eq!(printed, "");
            assert!(said.contains("auto mode"), "{said}");
            assert!(said.contains("Fn+Space"), "{said}");
        }
    }

    #[test]
    fn a_percent_has_an_optional_sign() {
        assert_eq!(parse_percent("50%"), Some(50));
        assert_eq!(parse_percent("50"), Some(50));
        assert_eq!(parse_percent(" 0 "), Some(0));
        assert_eq!(parse_percent("100%"), Some(100));
        assert_eq!(parse_percent("101"), None);
        assert_eq!(parse_percent("-5"), None);
        assert_eq!(parse_percent("half"), None);
    }
}
