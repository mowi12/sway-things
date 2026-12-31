// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Feeds the reader of the user's kanshi config a file, and copies every profile as the file of
//! ours has it: the copy must be that one profile again, whatever the user wrote.

#![no_main]

use libfuzzer_sys::fuzz_target;
use sway_things_core::outputs::kanshi_config::{Item, Kind, include_path, parse};

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    for item in parse(&text) {
        let profile = match item {
            Item::Profile(profile) => profile,
            Item::Include(line) => {
                let _: Option<String> = include_path(&line);
                continue;
            }
        };
        for places in [false, true] {
            let Some(copy) = profile.copy("~/.config/kanshi/config", &[], places) else {
                assert!(
                    profile.outputs.is_empty(),
                    "a profile with displays isn't copied"
                );
                continue;
            };
            let read = parse(&copy);
            let [Item::Profile(again)] = read.as_slice() else {
                unreachable!("the copy holds something else than one profile: {copy}");
            };
            assert_eq!(again.name, profile.copy_name());
            assert_eq!(again.outputs, profile.outputs, "{copy}");
            assert!(again.statements.iter().all(|statement| {
                statement.kind != Kind::OurHook
                    && !(places && statement.kind == Kind::PlacesWorkspaces)
            }));
        }
    }
});
