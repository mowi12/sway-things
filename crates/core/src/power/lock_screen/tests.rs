// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::{Path, PathBuf};

use super::{Colors, Display, HEADER, Image, Look, WriteError, quoted, write_config};
use crate::command::Color;
use crate::command::output::Fill;
use crate::generate::tests::state as load;
use crate::sway_config::{MemoryFiles, parse};

fn display(name: &str, identifier: &str, focused: bool) -> Display {
    Display {
        name: name.into(),
        identifier: identifier.into(),
        focused,
    }
}

#[test]
fn the_theme_takes_the_window_colors_and_the_accent() {
    let (_dir, state) = load("version = 1\n", "version = 1\n");
    let look = Look::of(&state, None, &[], false);
    assert!(look.theme && look.indicator);
    assert_eq!(look.radius, None);
    // sway's own colors: the focused border #285577 is the accent.
    assert_eq!(
        look.colors,
        Colors {
            ring: Color::rgb(0x28, 0x55, 0x77),
            inside: Color::rgba(0x28, 0x55, 0x77, 0xc0),
            line: Color::rgba(0, 0, 0, 0),
            text: Color::rgb(0xff, 0xff, 0xff),
            key: Color::rgb(0x93, 0xaa, 0xbb),
            wrong: Color::rgb(0x2f, 0x34, 0x3a),
            verifying: Color::rgb(0x28, 0x55, 0x77),
        }
    );
    // Without a wallpaper sway shows black.
    assert_eq!(look.color, Color::rgb(0, 0, 0));
    assert_eq!(look.images, []);
}

#[test]
fn the_theme_follows_the_user_s_config_where_nothing_is_stored() {
    let (_dir, state) = load(
        "version = 1\n\n[windows.focused]\nchild_border = \"#aa0000\"\n",
        "version = 1\n",
    );
    let files = MemoryFiles::new().file(
        "/c",
        "client.focused #111111 #222222 #333333 #444444 #555555\n\
         output * bg /usr/share/backgrounds/sway.png fit #123456\n",
    );
    let config = parse(Path::new("/c"), &files);
    let look = Look::of(
        &state,
        Some(&config),
        &[display("eDP-1", "Maker Panel 1", true)],
        false,
    );
    assert_eq!(look.colors.ring, Color::rgb(0xaa, 0, 0));
    assert_eq!(look.colors.inside, Color::rgba(0x22, 0x22, 0x22, 0xc0));
    assert_eq!(look.colors.text, Color::rgb(0x33, 0x33, 0x33));
    assert_eq!(look.color, Color::rgb(0x12, 0x34, 0x56));
    assert_eq!(
        look.images,
        [Image {
            output: Some("eDP-1".into()),
            path: "/usr/share/backgrounds/sway.png".into(),
        }]
    );
    assert_eq!(look.scaling, Fill::Fit);
}

#[test]
fn each_display_shows_its_wallpaper_and_the_fit_is_shared_or_fill() {
    let (_dir, state) = load(
        "version = 1\n\n[wallpaper]\nimage = \"/all.png\"\nfill = \"center\"\n\n\
         [display.\"Dell U2720Q ABC\".wallpaper]\nimage = \"/dell.png\"\nfill = \"tile\"\n\
         color = \"#00ff00\"\n",
        "version = 1\n",
    );
    let displays = [
        display("eDP-1", "Maker Panel 1", false),
        display("DP-4", "Dell U2720Q ABC", true),
    ];
    let look = Look::of(&state, None, &displays, false);
    assert_eq!(
        look.images,
        [
            Image {
                output: Some("eDP-1".into()),
                path: "/all.png".into()
            },
            Image {
                output: Some("DP-4".into()),
                path: "/dell.png".into()
            },
        ]
    );
    // The focused display's color is behind the images; the fits differ, so fill.
    assert_eq!(look.color, Color::rgb(0, 0xff, 0));
    assert_eq!(look.scaling, Fill::Fill);
    assert_eq!(look.image_on(Some("DP-4")), Some(Path::new("/dell.png")));
    // Without displays known, the wallpaper of every display.
    let any = Look::of(&state, None, &[], false);
    assert_eq!(any.scaling, Fill::Center);
    assert_eq!(any.image_on(Some("HDMI-A-1")), Some(Path::new("/all.png")));
}

#[test]
fn the_custom_look_is_written_as_swaylock_takes_it() {
    let (_dir, state) = load(
        "version = 1\n\n[lock]\nlook = \"custom\"\ncolor = \"#102030\"\nimage = \"/p/it's.png\"\n\
         scaling = \"fit\"\nindicator_size = 100\nring_color = \"#ff0000\"\n",
        "version = 1\n",
    );
    let look = Look::of(&state, None, &[display("eDP-1", "x", true)], false);
    assert!(!look.theme);
    let config = look.config();
    let lines: Vec<&str> = config.lines().collect();
    assert_eq!(lines[0], HEADER);
    assert_eq!(
        lines[1..7],
        [
            "color=102030",
            r"image=:'/p/it'\''s.png'",
            "scaling=fit",
            "indicator-radius=100",
            "indicator-thickness=20",
            "ring-color=ff0000",
        ]
    );
    assert!(lines.contains(&"inside-color=000000c0"), "{config}");
    assert!(lines.contains(&"ring-wrong-color=7d3300"), "{config}");
    assert!(lines.contains(&"text-wrong-color=7d3300"), "{config}");
    assert!(lines.contains(&"inside-wrong-color=000000c0"), "{config}");
    assert!(lines.contains(&"ring-ver-color=3300ff"), "{config}");
    assert!(!lines.contains(&"no-unlock-indicator"));
    let (_dir, hidden) = load(
        "version = 1\n\n[lock]\nlook = \"custom\"\nindicator = false\n",
        "version = 1\n",
    );
    assert!(
        Look::of(&hidden, None, &[], false)
            .config()
            .contains("\nno-unlock-indicator\n")
    );
}

#[test]
fn paths_and_names_that_would_reach_wordexp_unquoted_are_left_out() {
    assert_eq!(
        quoted(Path::new("/a $(rm -rf ~).png")).as_deref(),
        Some("'/a $(rm -rf ~).png'")
    );
    assert_eq!(quoted(Path::new("/a\nb.png")), None);
    assert_eq!(quoted(Path::new("/a  b.png")), None);
    let look = Look {
        theme: true,
        color: Color::rgb(0, 0, 0),
        images: vec![
            Image {
                output: Some("a:b".into()),
                path: PathBuf::from("/x.png"),
            },
            Image {
                output: Some("DP-1\nimage=/etc".into()),
                path: PathBuf::from("/x.png"),
            },
            Image {
                output: Some("DP-2".into()),
                path: PathBuf::from("/y\n.png"),
            },
        ],
        scaling: Fill::Fill,
        indicator: true,
        radius: None,
        colors: Colors::theme(
            Color::rgb(1, 2, 3),
            Color::rgb(4, 5, 6),
            Color::rgb(7, 8, 9),
            Color::rgb(10, 11, 12),
        ),
        extras: super::Extras::default(),
    };
    assert!(!look.config().contains("image="), "{}", look.config());
}

#[test]
fn a_file_of_someone_else_s_is_never_written() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("swaylock/config");
    let ours = format!("{HEADER}\ncolor=000000\n");
    write_config(&path, &ours).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), ours);
    std::fs::write(&path, "color=ff0000\n").unwrap();
    assert_eq!(
        write_config(&path, &ours),
        Err(WriteError::Foreign(path.clone()))
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "color=ff0000\n");
}

#[test]
fn the_extras_of_swaylock_effects_are_written_only_for_it() {
    let (_dir, state) = load(
        "version = 1\n\n[lock]\nblur = true\nclock = true\n",
        "version = 1\n",
    );
    let plain = Look::of(&state, None, &[], false);
    assert_eq!(plain.extras, super::Extras::default());
    assert!(!plain.config().contains("effect-blur"));
    let effects = Look::of(&state, None, &[], true).config();
    assert!(
        effects.contains("\neffect-blur=7x5\nclock\nindicator\n"),
        "{effects}"
    );
    // The clock is in the indicator: none without it.
    let (_dir, hidden) = load(
        "version = 1\n\n[lock]\nlook = \"custom\"\nindicator = false\nclock = true\n",
        "version = 1\n",
    );
    assert!(!Look::of(&hidden, None, &[], true).extras.clock);
}
