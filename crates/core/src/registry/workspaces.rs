// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Settings of the Workspaces page: how the numbered workspaces are placed on the displays, how
//! many are placed, and their names.
//!
//! Neither has a sway directive of its own: the placement depends on the displays connected, so
//! `sway-things hook workspaces` sends it when sway starts or reloads and whenever kanshi applies
//! a profile, and the page sends it at once ([`crate::outputs::workspaces`]). A fixed placement
//! is remembered per combination of displays in `displays.toml`.
//!
//! A name is per workspace, by its number (`[workspace."1"]`): sway's name becomes `1:web`, the
//! number first, so keys and placement by number keep working ([`crate::outputs::names`]). It
//! has no sway directive either: the keys of the named workspaces, the placement, the gaps of a
//! workspace and the bars use it, and the hook renames the open workspaces.

use super::{Apply, Choice, Page, Scope, Setting, ValueError, When};
use crate::msg;

/// The key of the placement rule.
pub const PLACEMENT: &str = "workspaces.placement";
/// The key of the number of workspaces placed.
pub const COUNT: &str = "workspaces.count";
/// The key of a workspace's name, per workspace by its number.
pub const NAME: &str = "workspace.name";

/// The longest name, in characters.
pub const MAX_NAME: usize = 40;

/// The check of a name: empty (none), or text sway can take as part of a workspace's name,
/// without spaces around it (the bars would show them).
///
/// # Errors
///
/// [`ValueError::NotAWorkspaceName`].
pub fn check_name(text: &str) -> Result<(), ValueError> {
    if text.is_empty() {
        return Ok(());
    }
    if text.trim() != text
        || text.chars().count() > MAX_NAME
        || crate::command::SwayText::new(text).is_err()
    {
        return Err(ValueError::NotAWorkspaceName);
    }
    Ok(())
}

/// How the workspaces are placed, by the id of the choice.
pub const PLACEMENTS: &[Choice] = &[
    Choice::new("sway", msg!("Off (sway decides)")),
    Choice::new("round_robin", msg!("Round robin, left to right")),
    Choice::new("blocks", msg!("A block per display")),
    Choice::new(
        "one_display",
        msg!("All on one display (the laptop's, or the leftmost)"),
    ),
    Choice::new("fixed", msg!("Fixed, as you arrange them")),
];

/// The most workspaces that are placed.
pub const MAX_COUNT: i64 = 20;

pub(super) fn settings() -> Vec<Setting> {
    vec![
        Setting::choice(PLACEMENT, Page::Workspaces, "sway", PLACEMENTS)
            .section(msg!("Placement"))
            .title(msg!("Place workspaces"))
            .subtitle(msg!(
                "Which display each number goes to. Open workspaces move at once, the others with \
                 the reload. The placement is worked out again when sway starts, and with kanshi \
                 whenever displays come and go."
            ))
            .apply(Apply::Reload)
            .keywords(&[
                msg!("workspace output"),
                msg!("monitor"),
                msg!("display"),
                msg!("screen"),
                msg!("assign"),
                msg!("pin"),
                msg!("round robin"),
            ])
            .build(),
        Setting::integer(COUNT, Page::Workspaces, 10, 1, MAX_COUNT)
            .section(msg!("Placement"))
            .title(msg!("Workspaces placed"))
            .subtitle(msg!(
                "Workspaces 1 to this number. The default keys, $mod+1 to $mod+0, reach 1 to 10."
            ))
            .apply(Apply::Reload)
            .slider(1.0, 20.0, 1.0)
            .keywords(&[msg!("number of workspaces"), msg!("how many")])
            .depends_on(PLACEMENT, When::NoneOf(&["sway"]))
            .build(),
        Setting::text(NAME, Page::Workspaces, "")
            .section(msg!("Names"))
            .title(msg!("Name"))
            .subtitle(msg!(
                "What the bar shows for this workspace. Its keys and its display stay as they are."
            ))
            .scope(Scope::PerWorkspace)
            .check_text(check_name)
            .apply(Apply::Live)
            .keywords(&[
                msg!("workspace name"),
                msg!("label"),
                msg!("icon"),
                msg!("emoji"),
                msg!("rename"),
            ])
            .build(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_empty_or_text_sway_takes_without_spaces_around_it() {
        for good in ["", "web", "\u{1f310} web", "1:2", "it's \"mail\""] {
            assert_eq!(check_name(good), Ok(()), "{good:?}");
        }
        let long = "x".repeat(MAX_NAME + 1);
        for bad in [" web", "web ", "a\\b", "a\nb", long.as_str()] {
            assert_eq!(
                check_name(bad),
                Err(ValueError::NotAWorkspaceName),
                "{bad:?}"
            );
        }
        assert_eq!(check_name(&"\u{e9}".repeat(MAX_NAME)), Ok(()));
    }
}
