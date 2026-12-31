// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Settings of the Keyboard Shortcuts page: the bindings Sway Things adds, removes or changes,
//! the main modifier they use, and the groups of media keys, each with the on-screen display of
//! SwayOSD.
//!
//! None of them has a sway directive of its own: they all go to `50-bindings.conf` as binding
//! lines ([`crate::bindings::ours`]), which the applier sends to a running sway as the
//! difference to what it has ([`crate::bindings::live`]).

pub mod gesture_item;
pub mod item;

use super::{Apply, Choice, Holds, Page, Setting, Value, ValueError, When};
use crate::msg;
use crate::sway_config::bindings::Modifiers;

/// The key of the main modifier of the bindings Sway Things writes.
pub const MODIFIER: &str = "shortcuts.modifier";
/// The key of the bindings Sway Things writes and the user's it removes or changes.
pub const BINDINGS: &str = "shortcuts.bindings";
/// The key of the touchpad gestures Sway Things binds and the user's it removes or changes.
pub const GESTURES: &str = "shortcuts.gestures";
/// The key of the switch of the volume keys.
pub const VOLUME: &str = "shortcuts.media.volume";
/// The key of the switch of the brightness keys.
pub const BRIGHTNESS: &str = "shortcuts.media.brightness";
/// The key of the switch of the media player keys.
pub const PLAYER: &str = "shortcuts.media.player";
/// The key of the switch of the on-screen display of the volume keys.
pub const VOLUME_OSD: &str = "shortcuts.media.volume_osd";
/// The key of the switch of the on-screen display of the brightness keys.
pub const BRIGHTNESS_OSD: &str = "shortcuts.media.brightness_osd";
/// The key of the switch of the on-screen display of the media player keys.
pub const PLAYER_OSD: &str = "shortcuts.media.player_osd";

/// The main modifiers, by the id of the choice.
pub const MODIFIERS: &[Choice] = &[
    Choice::new("super", msg!("Super (the logo key)")),
    Choice::new("alt", msg!("Alt")),
];

/// The keys of every setting of the page.
pub const KEYS: [&str; 9] = [
    BINDINGS,
    GESTURES,
    VOLUME,
    VOLUME_OSD,
    BRIGHTNESS,
    BRIGHTNESS_OSD,
    PLAYER,
    PLAYER_OSD,
    MODIFIER,
];

/// The switch of the on-screen display of a group of media keys, `key`, below the group's
/// switch `group`: `swayosd-client` in place of the group's program.
fn osd(key: &'static str, group: &'static str, subtitle: crate::i18n::Msg) -> Setting {
    Setting::toggle(key, Page::KeyboardShortcuts, false)
        .section(msg!("Media Keys"))
        .title(msg!("Show an on-screen display (SwayOSD)"))
        .subtitle(subtitle)
        .apply(Apply::Reload)
        .requires_tools(&["swayosd-client"])
        .depends_on(group, When::On)
        .keywords(&[
            msg!("swayosd"),
            msg!("osd"),
            msg!("on-screen display"),
            msg!("popup"),
            msg!("indicator"),
        ])
        .build()
}

/// The modifier `shortcuts.modifier` stands for, by the id of its choice.
pub fn modifier_of(id: &str) -> Modifiers {
    match id {
        "alt" => Modifiers::ALT,
        _ => Modifiers::SUPER,
    }
}

/// The main modifier the stored value of `shortcuts.modifier` stands for (`None`: not stored).
pub fn modifier(stored: Option<&Value>) -> Modifiers {
    match stored {
        Some(Value::Choice(id)) => modifier_of(id),
        _ => Modifiers::SUPER,
    }
}

/// The check of the items of `shortcuts.bindings`: what can be read at all. A command sway
/// doesn't know passes here, so one typo in `settings.toml` doesn't drop every binding; its item
/// becomes a comment of the generated file, which `doctor` reports, and `sway-things set` and the
/// app refuse it ([`parse_strict`](crate::bindings::ours::parse_strict)).
///
/// The items are read by [`item`], which uses only the binding lines of the sway layer, so the
/// registry uses nothing above it.
///
/// # Errors
///
/// [`ValueError::NotABinding`] with the reason of [`parse`](crate::bindings::ours::parse).
pub fn check_item(text: &str) -> Result<(), ValueError> {
    item::parse(text)
        .map(|_| ())
        .map_err(|error| ValueError::NotABinding(error.kind()))
}

/// The check of the items of `shortcuts.gestures`, as [`check_item`] for the keys.
///
/// # Errors
///
/// [`ValueError::NotAGesture`] with the reason of [`gesture_item::parse_gesture`].
pub fn check_gesture(text: &str) -> Result<(), ValueError> {
    gesture_item::parse_gesture(text)
        .map(|_| ())
        .map_err(|error| ValueError::NotAGesture(error.kind()))
}

/// The setting of the gestures.
fn gestures() -> Setting {
    Setting::list(GESTURES, Page::KeyboardShortcuts, &[])
        .holds(Holds::Commands)
        .section(msg!("Touchpad Gestures"))
        .title(msg!("Touchpad gestures"))
        .subtitle(msg!(
            "The gestures Sway Things binds, and the gestures of your config it removes or \
             changes, as sway lines: bindgesture swipe:3:left workspace next"
        ))
        .check_text(check_gesture)
        .apply(Apply::Reload)
        .keywords(&[
            msg!("bindgesture"),
            msg!("gesture"),
            msg!("swipe"),
            msg!("pinch"),
            msg!("touchpad"),
        ])
        .build()
}

pub(super) fn settings() -> Vec<Setting> {
    vec![
        Setting::list(BINDINGS, Page::KeyboardShortcuts, &[])
            .holds(Holds::Commands)
            .section(msg!("Shortcuts"))
            .title(msg!("Shortcuts"))
            .subtitle(msg!(
                "The bindings Sway Things adds, and the bindings of your config it removes or \
                 changes, as sway lines: bindsym $mod+Return exec foot, unbindsym Mod4+d"
            ))
            .check_text(check_item)
            .apply(Apply::Reload)
            .keywords(&[
                msg!("bindsym"),
                msg!("key binding"),
                msg!("hotkey"),
                msg!("keyboard shortcut"),
            ])
            .build(),
        gestures(),
        Setting::toggle(VOLUME, Page::KeyboardShortcuts, false)
            .section(msg!("Media Keys"))
            .title(msg!("Volume keys"))
            .subtitle(msg!(
                "Volume up and down, mute and microphone mute with wpctl, also on the lock screen"
            ))
            .apply(Apply::Reload)
            .requires_tools(&["wpctl"])
            .keywords(&[msg!("volume"), msg!("mute"), msg!("speaker"), msg!("audio")])
            .build(),
        osd(
            VOLUME_OSD,
            VOLUME,
            msg!(
                "The volume keys show the volume as they change it, with swayosd-client in place \
                 of wpctl"
            ),
        ),
        Setting::toggle(BRIGHTNESS, Page::KeyboardShortcuts, false)
            .section(msg!("Media Keys"))
            .title(msg!("Brightness keys"))
            .subtitle(msg!(
                "Display brightness up and down with brightnessctl, also on the lock screen"
            ))
            .apply(Apply::Reload)
            .requires_tools(&["brightnessctl"])
            .keywords(&[msg!("brightness"), msg!("backlight"), msg!("screen")])
            .build(),
        osd(
            BRIGHTNESS_OSD,
            BRIGHTNESS,
            msg!(
                "The brightness keys show the brightness as they change it, with swayosd-client \
                 in place of brightnessctl"
            ),
        ),
        Setting::toggle(PLAYER, Page::KeyboardShortcuts, false)
            .section(msg!("Media Keys"))
            .title(msg!("Media player keys"))
            .subtitle(msg!(
                "Play, pause, next and previous track with playerctl, also on the lock screen"
            ))
            .apply(Apply::Reload)
            .requires_tools(&["playerctl"])
            .keywords(&[msg!("play"), msg!("pause"), msg!("music"), msg!("track")])
            .build(),
        osd(
            PLAYER_OSD,
            PLAYER,
            msg!(
                "The media player keys show the track as they change it, with swayosd-client in \
                 place of playerctl"
            ),
        ),
        Setting::choice(MODIFIER, Page::KeyboardShortcuts, "super", MODIFIERS)
            .section(msg!("Main Modifier"))
            .title(msg!("Main modifier ($mod)"))
            .subtitle(msg!(
                "The key the shortcuts Sway Things adds start with. Your config's own lines keep \
                 the $mod they were read with, because sway replaces a variable when it reads a \
                 line."
            ))
            .apply(Apply::Reload)
            .keywords(&[
                msg!("mod key"),
                msg!("super"),
                msg!("windows key"),
                msg!("logo key"),
            ])
            .build(),
    ]
}
