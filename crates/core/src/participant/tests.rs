// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use super::{Change, FollowUp, follow_ups, merged};
use crate::generate::tests::state;

#[test]
fn a_change_of_the_clipboard_history_has_its_watcher_follow_and_nothing_else() {
    let (_dir, state) = state(
        "version = 1\n\n[clipboard]\nenabled = true\n",
        "version = 1\n",
    );
    let keys = [crate::capture::HISTORY];
    let change = Change {
        keys: &keys,
        state: &state,
        config: None,
    };
    assert_eq!(
        follow_ups(&change),
        [FollowUp::SyncClipboard { on: true, max: 750 }]
    );
    let keys = [crate::registry::region::AUTOMATIC_TIMEZONE];
    let change = Change {
        keys: &keys,
        state: &state,
        config: None,
    };
    assert_eq!(follow_ups(&change), []);
}

#[test]
fn the_night_light_follows_unless_the_user_s_config_starts_one() {
    let (_dir, state) = state("version = 1\n", "version = 1\n");
    let keys = [crate::night_light::ENABLED];
    let config = crate::sway_config::parse(
        std::path::Path::new("/config"),
        &crate::sway_config::MemoryFiles::new().file("/config", "exec wlsunset\n"),
    );
    let change = Change {
        keys: &keys,
        state: &state,
        config: Some(&config),
    };
    assert!(matches!(
        follow_ups(&change).as_slice(),
        [FollowUp::SyncNightLight { external: true, .. }]
    ));
}

#[test]
fn the_timer_of_the_automatic_style_follows_what_it_goes_by() {
    let (_dir, automatic) = state("version = 1\n\n[look]\nstyle = \"auto\"\n", "version = 1\n");
    let (_dir, dark) = state(
        "version = 1\n\n[look]\nstyle = \"prefer-dark\"\n",
        "version = 1\n",
    );
    let follows = |key: &str, state| {
        follow_ups(&Change {
            keys: &[key],
            state,
            config: None,
        })
    };
    for key in crate::look::schedule::KEYS {
        assert!(
            follows(key, &automatic)
                .iter()
                .any(|follow_up| matches!(follow_up, FollowUp::SyncStyle { schedule: Some(_) })),
            "{key}"
        );
    }
    // Another style stops it.
    assert_eq!(
        follows(crate::registry::look::STYLE, &dark),
        [FollowUp::SyncStyle { schedule: None }]
    );
    assert_eq!(follows(crate::registry::look::ICON_THEME, &automatic), []);
}

#[test]
fn swayidle_follows_unless_the_user_s_config_starts_one() {
    let (_dir, state) = state("version = 1\n\n[idle]\nenabled = true\n", "version = 1\n");
    let keys = [crate::power::idle::LOCK_AFTER];
    let change = Change {
        keys: &keys,
        state: &state,
        config: None,
    };
    assert!(matches!(
        follow_ups(&change).as_slice(),
        [FollowUp::SyncIdle {
            external: false,
            settings: crate::power::idle::Settings { on: true, .. },
        }]
    ));
    let config = crate::sway_config::parse(
        std::path::Path::new("/config"),
        &crate::sway_config::MemoryFiles::new().file("/config", "exec swayidle -w\n"),
    );
    let change = Change {
        keys: &keys,
        state: &state,
        config: Some(&config),
    };
    assert!(matches!(
        follow_ups(&change).as_slice(),
        [FollowUp::SyncIdle { external: true, .. }]
    ));
}

#[test]
fn a_change_of_a_wallpaper_setting_starts_the_timers_of_the_collections_again() {
    let (_dir, state) = state(
        "version = 1\n\n[wallpaper]\ncollection = \"Trips\"\n",
        "version = 1\n",
    );
    let keys = [crate::registry::wallpaper::FILL];
    let change = Change {
        keys: &keys,
        state: &state,
        config: None,
    };
    assert_eq!(
        follow_ups(&change),
        [FollowUp::RescheduleWallpaper {
            timers: crate::wallpaper::timers(&state),
        }]
    );
    assert_eq!(
        crate::wallpaper::timers(&state),
        [crate::wallpaper::Timer {
            output: None,
            change: crate::wallpaper::Change::Daily,
        }]
    );
    let keys = [crate::night_light::TEMPERATURE_DAY];
    let change = Change {
        keys: &keys,
        state: &state,
        config: None,
    };
    assert!(
        !follow_ups(&change)
            .iter()
            .any(|follow_up| matches!(follow_up, FollowUp::RescheduleWallpaper { .. }))
    );
}

#[test]
fn restarting_the_portals_restarts_the_screen_sharing_too() {
    assert_eq!(
        merged(vec![
            FollowUp::RestartScreencast,
            FollowUp::ReloadUserManager,
            FollowUp::RestartPortals,
            FollowUp::ReloadUserManager,
        ]),
        [FollowUp::ReloadUserManager, FollowUp::RestartPortals]
    );
}

#[test]
fn every_part_of_the_shortcuts_page_rewrites_the_bindings() {
    use crate::participant::Participant as _;
    let binds = |key: &str| super::lines::Bindings.binds(key);
    for key in [
        crate::registry::shortcuts::KEYS[0],
        crate::capture::shortcuts::KEYS[0],
        crate::apps::launchers::KEYS[0],
        crate::registry::workspaces::NAME,
        crate::outputs::keys::KEYS[0],
    ] {
        assert!(binds(key), "{key}");
    }
    assert!(!binds(crate::night_light::ENABLED));
}
