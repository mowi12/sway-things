// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What `displays.toml` has that this version doesn't know, written by a newer one: it stays when
//! this version saves the file, e.g. from a hook of sway while the newer app is open.

use toml_edit::{ArrayOfTables, DocumentMut, Item, Table};

/// The keys of the file this version writes.
const FILE: [&str; 2] = ["version", "profile"];

/// Those of a combination.
const PROFILE: [&str; 4] = ["placement_only", "order", "output", "workspaces"];

/// Those of a display in it.
const SETUP: [&str; 9] = [
    "enabled",
    "mode",
    "position",
    "scale",
    "transform",
    "mirror",
    "mirror_scaling",
    "mirror_workspaces",
    "mirror_session",
];

/// Adds to `new` what `old` has beside the keys above: of the file, of the combinations that are
/// still remembered, and of their displays. A combination whose displays were forgotten keeps
/// only its own.
pub(super) fn keep(old: &DocumentMut, new: &mut DocumentMut) {
    copy(old, new, &FILE);
    let before: Vec<&Table> = old
        .get("profile")
        .and_then(Item::as_array_of_tables)
        .into_iter()
        .flatten()
        .collect();
    let now = new
        .get_mut("profile")
        .and_then(Item::as_array_of_tables_mut)
        .into_iter()
        .flat_map(ArrayOfTables::iter_mut);
    for profile in now {
        let Some(old) = before.iter().find(|old| names(old) == names(profile)) else {
            continue;
        };
        copy(old, profile, &PROFILE);
        if only_placed(profile) && !only_placed(old) {
            continue;
        }
        let displays = profile.get_mut("output").and_then(Item::as_table_mut);
        for (name, setup) in displays.into_iter().flat_map(Table::iter_mut) {
            let old = old
                .get("output")
                .and_then(|displays| displays.get(name.get()))
                .and_then(Item::as_table);
            if let (Some(old), Some(setup)) = (old, setup.as_table_mut()) {
                copy(old, setup, &SETUP);
            }
        }
    }
}

/// The displays of the combination in `profile`, sorted.
fn names(profile: &Table) -> Vec<&str> {
    let mut names: Vec<&str> = profile
        .get("output")
        .and_then(Item::as_table)
        .into_iter()
        .flat_map(Table::iter)
        .map(|(name, _)| name)
        .collect();
    names.sort_unstable();
    names
}

/// Whether only the numbers or the placement of the workspaces were set for `profile`.
fn only_placed(profile: &Table) -> bool {
    profile
        .get("placement_only")
        .and_then(Item::as_bool)
        .unwrap_or(false)
}

fn copy(old: &Table, new: &mut Table, known: &[&str]) {
    for (key, item) in old.iter().filter(|(key, _)| !known.contains(key)) {
        new.insert(key, moved(item));
    }
}

/// `item` without the place it had in its file: a table that keeps it could end up below the
/// header of another combination.
fn moved(item: &Item) -> Item {
    let table = |old: &Table| {
        let mut new = Table::new();
        copy(old, &mut new, &[]);
        new
    };
    match item {
        Item::Table(old) => Item::Table(table(old)),
        Item::ArrayOfTables(old) => Item::ArrayOfTables(old.iter().map(table).collect()),
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{HEADER, Profiles};

    /// Two combinations with settings of a newer version at every level.
    const NEWER: &str = r#"
version = 1
future = "file"

[[profile]]
order = ["A", "B"]
tint = "red"

[profile.output.A]
enabled = true
position = "0,0"
hdr = true

[profile.output.B]
enabled = false

[profile.extra]
one = 1

[[profile]]
tint = "blue"

[profile.output.C]
enabled = true
hdr = false

[[profile.rules]]
name = "first"

[[profile.rules]]
name = "second"

[later]
two = 2
"#;

    fn saved(change: impl FnOnce(&mut Profiles)) -> toml_edit::DocumentMut {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("displays.toml");
        std::fs::write(&path, format!("{HEADER}{NEWER}")).unwrap();
        let mut profiles = Profiles::load(&path).unwrap();
        change(&mut profiles);
        profiles.save().unwrap();
        // It is still a file this version reads as it saved it.
        assert_eq!(Profiles::load(&path).unwrap(), profiles);
        std::fs::read_to_string(&path).unwrap().parse().unwrap()
    }

    #[test]
    fn what_a_newer_version_wrote_stays() {
        let file = saved(|_| {});
        assert_eq!(file["future"].as_str(), Some("file"));
        assert_eq!(file["later"]["two"].as_integer(), Some(2));
        let first = &file["profile"][0];
        assert_eq!(first["tint"].as_str(), Some("red"));
        assert_eq!(first["extra"]["one"].as_integer(), Some(1));
        assert_eq!(first["output"]["A"]["hdr"].as_bool(), Some(true));
        let second = &file["profile"][1];
        assert_eq!(second["tint"].as_str(), Some("blue"));
        assert_eq!(second["output"]["C"]["hdr"].as_bool(), Some(false));
        assert_eq!(second["rules"][1]["name"].as_str(), Some("second"));
    }

    #[test]
    fn it_stays_with_its_combination() {
        // The first one goes; what the second had doesn't move anywhere else.
        let file = saved(|profiles| {
            profiles.list.remove(0);
        });
        let left = file["profile"].as_array_of_tables().unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(file["profile"][0]["tint"].as_str(), Some("blue"));
        assert!(file["profile"][0].get("extra").is_none());
        // In another order here, the file keeps its order, and each its own.
        let file = saved(|profiles| profiles.list.reverse());
        assert_eq!(file["profile"][0]["tint"].as_str(), Some("red"));
        assert_eq!(file["profile"][0]["extra"]["one"].as_integer(), Some(1));
        assert_eq!(
            file["profile"][1]["rules"][0]["name"].as_str(),
            Some("first")
        );
    }

    #[test]
    fn displays_that_are_forgotten_keep_nothing() {
        let file = saved(|profiles| {
            assert!(profiles.forget(&["A", "B"]));
        });
        let first = &file["profile"][0];
        // The numbers keep the combination, but not how its displays were set up.
        assert_eq!(first["tint"].as_str(), Some("red"));
        assert!(first["output"]["A"].get("hdr").is_none());
    }
}
