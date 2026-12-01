// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The commands that set or lift a battery's charge limit, for the user to run in a terminal.
//!
//! The kernel's thresholds (`/sys/class/power_supply/<supply>/charge_control_*_threshold`) are
//! root's, and UPower can only switch its own limit on or off: its hardware database's
//! `CHARGE_LIMIT` is ignored once it has values (UPower 1.91.5). So the page builds a command
//! that writes a tmpfiles.d entry, [`LIMIT_FILE`], and applies it with `systemd-tmpfiles`: the
//! limits take effect at once and again at every start. Sway Things never runs the command and
//! never writes the file; the commands are only shown, with _Copy_.

use crate::i18n::Text;
use crate::msg;

/// The tmpfiles.d entry the command makes. The page knows it as its own by this path.
pub const LIMIT_FILE: &str = "/etc/tmpfiles.d/sway-things-battery.conf";

/// The end of no limit: charge to full.
const NO_END: u8 = 100;
/// The start of no limit, as UPower writes it: charge whenever below 95 %.
const NO_START: u8 = 95;

/// Where the kernel lists its power supplies, as the command names them.
const SUPPLIES: &str = "/sys/class/power_supply";

/// The command that sets the thresholds of the power supply `supply` (`BAT0`) to `start` and
/// `end` percent, now and at every start. `now` are the kernel's thresholds at the moment: the
/// kernel refuses a start above the current end and an end below the current start, so the lines
/// come in the order that works from there.
///
/// # Errors
///
/// A text for a supply name that isn't one (only letters, digits, `_` and `-`), or limits the
/// kernel doesn't take: `start` from 1 and below `end`, `end` up to 100.
pub fn set_command(
    supply: &str,
    now: (Option<u8>, Option<u8>),
    start: u8,
    end: u8,
) -> Result<String, Text> {
    check_supply(supply)?;
    if start == 0 || start >= end || end > 100 {
        return Err(msg!(
            "Charging must start again below where it stops: from 1 %, and stop at 100 % at the \
             most."
        )
        .into());
    }
    let line = |name: &str, value: u8| {
        format!("w {SUPPLIES}/{supply}/charge_control_{name}_threshold - - - - {value}")
    };
    let (start_line, end_line) = (line("start", start), line("end", end));
    // Raising the pair above the current end needs the end first; else the start first.
    let end_first = now.1.is_some_and(|current_end| start > current_end);
    let (first, second) = if end_first {
        (end_line, start_line)
    } else {
        (start_line, end_line)
    };
    Ok(format!(
        "printf '%s\\n' '# Made with Sway Things: the charge limit of {supply}' '{first}' \
         '{second}' | sudo tee {LIMIT_FILE} > /dev/null && sudo systemd-tmpfiles --create \
         {LIMIT_FILE}"
    ))
}

/// The command that removes [`LIMIT_FILE`] and lets the power supply `supply` charge fully again:
/// an end of 100 %, then a start of 95 %, as UPower writes when its limit is switched off. The
/// start matters too: left lower, a battery above it isn't charged until it drops below it.
///
/// # Errors
///
/// A text for a supply name that isn't one.
pub fn remove_command(supply: &str) -> Result<String, Text> {
    check_supply(supply)?;
    Ok(format!(
        "sudo rm {LIMIT_FILE} && echo {NO_END} | sudo tee \
         {SUPPLIES}/{supply}/charge_control_end_threshold > /dev/null && echo {NO_START} | sudo \
         tee {SUPPLIES}/{supply}/charge_control_start_threshold > /dev/null"
    ))
}

/// An error for a supply name that a command can't carry as it is: the kernel's names are
/// letters, digits, `_` and `-` (`BAT0`, `CMB1`, `macsmc-battery`).
fn check_supply(supply: &str) -> Result<(), Text> {
    let plain = !supply.is_empty()
        && supply
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if plain {
        Ok(())
    } else {
        Err(Text::new(msg!("{supply} isn't a battery the command can name")).arg("supply", supply))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lowering_writes_the_start_first_and_raising_the_end() {
        assert_eq!(
            set_command("BAT0", (Some(75), Some(80)), 40, 50).unwrap(),
            "printf '%s\\n' '# Made with Sway Things: the charge limit of BAT0' \
             'w /sys/class/power_supply/BAT0/charge_control_start_threshold - - - - 40' \
             'w /sys/class/power_supply/BAT0/charge_control_end_threshold - - - - 50' \
             | sudo tee /etc/tmpfiles.d/sway-things-battery.conf > /dev/null && sudo \
             systemd-tmpfiles --create /etc/tmpfiles.d/sway-things-battery.conf"
        );
        let raised = set_command("BAT0", (Some(75), Some(80)), 85, 95).unwrap();
        let end = raised.find("end_threshold").unwrap();
        let start = raised.find("start_threshold").unwrap();
        assert!(end < start, "{raised}");
        // From no limit (95–100 after UPower switched its off), the start goes first.
        let from_none = set_command("BAT0", (Some(95), Some(100)), 60, 80).unwrap();
        assert!(from_none.find("start_threshold") < from_none.find("end_threshold"));
    }

    #[test]
    fn limits_and_names_the_kernel_doesnt_take_are_refused() {
        assert!(set_command("BAT0", (None, None), 0, 80).is_err());
        assert!(set_command("BAT0", (None, None), 80, 80).is_err());
        assert!(set_command("BAT0", (None, None), 60, 101).is_err());
        assert!(set_command("BAT0; rm -rf ~", (None, None), 60, 80).is_err());
        assert!(set_command("../BAT0", (None, None), 60, 80).is_err());
        assert!(remove_command("BAT 0").is_err());
        assert_eq!(
            remove_command("BAT0").unwrap(),
            "sudo rm /etc/tmpfiles.d/sway-things-battery.conf && echo 100 | sudo tee \
             /sys/class/power_supply/BAT0/charge_control_end_threshold > /dev/null && echo 95 | \
             sudo tee /sys/class/power_supply/BAT0/charge_control_start_threshold > /dev/null"
        );
    }
}
