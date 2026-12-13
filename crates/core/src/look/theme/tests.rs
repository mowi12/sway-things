// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use super::*;

const DARK: Palette = Palette {
    background: Color::rgb(0x15, 0x15, 0x1a),
    text: Color::rgb(0xe8, 0xe8, 0xed),
    accent: Color::rgb(0xb1, 0x62, 0xd5),
    second: Color::rgb(0x2a, 0xa1, 0x98),
    corners: 8,
};

/// A home directory, and the settings with `stored` in it.
fn setup(stored: &str) -> (tempfile::TempDir, State, Dirs) {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().display().to_string();
    let paths = crate::paths::Paths::new(
        &home.path().join(".config/sway-things"),
        &home.path().join(".local/state/sway-things"),
        "host",
    )
    .unwrap();
    let file = paths.path(crate::paths::Layer::Shared).to_owned();
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, format!("version = 1\n{stored}")).unwrap();
    let state = State::load(Registry::builtin(), paths);
    let dirs = Dirs::with(|name| (name == "HOME").then(|| root.clone())).unwrap();
    (home, state, dirs)
}

const ON: &str = "\n[look]\ngtk_theme = \"Sway-Things\"\n";

#[test]
fn a_theme_survives_export_and_import() {
    assert_eq!(Palette::import(&DARK.export()), Ok(DARK));
    // What isn't a value of a theme is never used.
    let more = format!("{}command = \"rm -rf ~\"\n", DARK.export());
    assert_eq!(Palette::import(&more), Ok(DARK));
    // One without a second color uses the accent for both.
    let single = DARK.export().replace("second = ", "other = ");
    let single = Palette::import(&single).unwrap();
    assert_eq!(single.second, DARK.accent);
}

#[test]
fn a_broken_theme_file_is_refused() {
    let file = DARK.export();
    for (text, error) in [
        (String::new(), ImportError::NotATheme),
        ("* { color: red; }".to_owned(), ImportError::NotATheme),
        (
            file.replace("version = 1", "version = 2"),
            ImportError::Version,
        ),
        (
            file.replace("#15151a", "url(http://x)"),
            ImportError::Value("background"),
        ),
        (
            file.replace("accent", "akzent"),
            ImportError::Value("accent"),
        ),
        (
            file.replace("corners = 8", "corners = 4000"),
            ImportError::Value("corners"),
        ),
        (
            file.replace("corners = 8", "corners = \"8px; }\""),
            ImportError::Value("corners"),
        ),
    ] {
        assert_eq!(Palette::import(&text), Err(error), "{text}");
    }
}

impl Palette {
    /// Checks that every text of the theme can be read where it stands.
    pub(super) fn assert_readable(&self) {
        let shades = self.shades();
        for (text, below) in [
            (shades.text, shades.background),
            (shades.text, shades.raised),
            (shades.text, shades.pressed),
            (shades.dim, shades.raised),
            (shades.dim, shades.background),
            (shades.on_accent, shades.accent),
            (shades.accent_text, shades.background),
            (shades.link, shades.background),
            (shades.error.on_fill, shades.error.fill),
            (shades.error.on_background, shades.background),
            (shades.warning.on_background, shades.background),
            (shades.success.on_background, shades.background),
        ] {
            assert!(
                ratio(text, below) >= NORMAL_TEXT,
                "{self:?}: {text} on {below}"
            );
        }
    }
}

#[test]
fn every_text_of_the_theme_is_readable() {
    let light = Palette {
        background: Color::rgb(0xfa, 0xfa, 0xfa),
        text: Color::rgb(0x22, 0x22, 0x22),
        ..DARK
    };
    // Text that can't be read on the background is replaced.
    let alike = Palette {
        text: DARK.background,
        ..DARK
    };
    for palette in [DARK, light, alike] {
        palette.assert_readable();
    }
    assert!(DARK.is_dark() && !light.is_dark());
    assert!(light.gtk3().contains("Adwaita/gtk-contained.css"));
    assert!(light.gtk4().contains("Default/Default-light.css"));
}

#[test]
fn every_color_the_rules_use_is_defined() {
    for text in [DARK.gtk3(), DARK.gtk4()] {
        assert!(!text.contains(RADIUS));
        assert!(text.contains("border-radius: 8px;"));
        for word in text.split(|char: char| !char.is_alphanumeric() && !"@_".contains(char)) {
            if let Some(name) = word.strip_prefix("@st_") {
                assert!(
                    text.contains(&format!("@define-color st_{name} #")),
                    "{name}"
                );
            }
        }
        // A button that can't be pressed doesn't keep the color that asks for it.
        for kind in ["suggested", "destructive"] {
            let always = format!("button.{kind}-action:not(.flat):not(.titlebutton),");
            assert!(!text.contains(&always), "{kind}");
        }
        // The theme recolors lines, it doesn't add any.
        for adds in ["border:", "border-width", "border-style", "border-bottom:"] {
            assert!(!text.contains(adds), "{adds}");
        }
    }
}

#[test]
fn the_files_are_there_only_while_the_theme_is_picked() {
    let (_home, state, dirs) = setup("");
    assert!(wanted(&state, &dirs).iter().all(|file| file.text.is_none()));

    let (home, state, dirs) = setup(ON);
    let files = wanted(&state, &dirs);
    assert_eq!(files.len(), 5);
    assert!(files.iter().all(|file| file.text.is_some()));
    let users = home.path().join(".config/gtk-4.0/gtk.css");
    let last = files.last().unwrap();
    assert_eq!(last.path, users);
    let uri = format!(
        "file://{}/.local/share/themes/Sway-Things/libadwaita.css",
        home.path().display()
    );
    assert!(last.text.as_ref().unwrap().contains(&uri));

    let (_home, state, dirs) = setup(&format!("{ON}\n[look.theme]\nlibadwaita = false\n"));
    assert_eq!(wanted(&state, &dirs).last().unwrap().text, None);
}

#[test]
fn the_window_colors_are_taken_when_asked_for() {
    let (_home, state, _) = setup(
        "\n[look.theme]\ncolors = \"windows\"\n\n[windows.unfocused]\nbackground = \"#101820b8\"\n\
         \n[windows.focused]\nchild_border = \"#ff8800\"\n",
    );
    let palette = Palette::of(&state);
    assert_eq!(palette.background, Color::rgb(0x10, 0x18, 0x20));
    assert_eq!(palette.accent, Color::rgb(0xff, 0x88, 0x00));
}

#[test]
fn the_users_own_styles_stay_and_get_a_command() {
    let (home, state, dirs) = setup(ON);
    assert_eq!(users_styles(&dirs), UsersStyles::default());
    let gtk3 = home.path().join(".config/gtk-3.0/gtk.css");
    let gtk4 = home.path().join(".config/gtk-4.0/gtk.css");
    for file in [&gtk3, &gtk4] {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "* { color: red; }").unwrap();
    }
    assert_eq!(wanted(&state, &dirs).last().unwrap().text, None);
    let styles = users_styles(&dirs);
    assert_eq!(styles.gtk3, Some(gtk3));
    let command = styles.gtk4_command.unwrap();
    let line = include_line(&dirs);
    assert!(command.contains(&line), "{command}");
    assert!(command.ends_with(".config/gtk-4.0/gtk.css"), "{command}");
    // With the line there is nothing left to do.
    std::fs::write(&gtk4, format!("* {{ color: red; }}\n{line}\n")).unwrap();
    assert_eq!(users_styles(&dirs).gtk4_command, None);
    // Ours, edited: it isn't written again, so the line has to come from the command.
    std::fs::write(&gtk4, format!("{HEADER}* {{ color: red; }}\n")).unwrap();
    assert!(users_styles(&dirs).gtk4_command.is_some());
}

#[test]
fn an_imported_theme_is_what_the_settings_make() {
    let (_home, mut state, _) = setup("\n[look.theme]\ncolors = \"windows\"\n");
    let palette = Palette {
        corners: 3,
        accent: Color::rgb(0x12, 0x90, 0x44),
        ..DARK
    };
    for (key, value) in palette.settings() {
        state.set(key, None, value, None).unwrap();
    }
    assert!(is_on(&state));
    assert_eq!(Palette::of(&state), palette);
}

#[test]
fn the_preview_has_the_rules_of_the_theme_below_its_class_only() {
    let css = DARK.preview("here");
    assert!(!css.contains('@'), "{css}");
    assert!(!css.contains("/*"));
    assert!(css.contains(".here switch:checked {"));
    // The user's styles are reset by a rule any other wins over, or a switch has no knob.
    let reset = css.find(".here * {").unwrap();
    assert!(reset < css.find(".here switch > slider").unwrap());
    assert!(css.contains(".here box.st-theme-second { background-color: #2aa198; }"));
    assert!(css.contains("border-radius: 8px;"));
    for line in css.lines().filter(|line| line.contains('{')) {
        let (selectors, _) = line.split_once('{').unwrap();
        for selector in selectors.split(',') {
            assert!(selector.trim().starts_with(".here "), "{selector}");
        }
    }
}

#[test]
fn the_windows_get_the_colors_of_the_theme_and_stay_readable() {
    let light = Palette {
        background: Color::rgb(0xf6, 0xf2, 0xfa),
        text: Color::rgb(0x20, 0x1c, 0x24),
        ..DARK
    };
    let yellow = Palette {
        accent: Color::rgb(0xff, 0xe0, 0x00),
        ..DARK
    };
    for palette in [DARK, light, yellow] {
        let values = palette.windows();
        let keys: Vec<&str> = values.iter().map(|(key, _)| *key).collect();
        let all: Vec<&str> = crate::registry::windows::presets::keys().collect();
        assert_eq!(keys, all);
        let color = |key: &str| match values.iter().find(|(name, _)| *name == key) {
            Some((_, Value::Color(color))) => *color,
            other => panic!("{key}: {other:?}"),
        };
        assert_eq!(color(FOCUSED_CHILD_BORDER), palette.accent);
        for state in [
            "focused",
            "focused_inactive",
            "unfocused",
            "urgent",
            "focused_tab_title",
        ] {
            let text = color(&format!("windows.{state}.text"));
            let background = color(&format!("windows.{state}.background"));
            let contrast = ratio(text.into(), background.into());
            assert!(contrast >= NORMAL_TEXT, "{palette:?} {state}: {contrast}");
        }
    }
}

#[test]
fn the_users_own_colors_stay_known_while_the_theme_takes_others() {
    let (_home, state, _) = setup("");
    assert_eq!(Palette::own(&state), None);
    let stored = format!(
        "{ON}[look.theme]\ncolors = \"windows\"\nbackground = \"{}\"\ntext = \"{}\"\n\
         accent = \"{}\"\nsecond = \"{}\"\ncorners = 8\n",
        DARK.background, DARK.text, DARK.accent, DARK.second
    );
    let (_home, state, _) = setup(&stored);
    assert_eq!(Palette::own(&state), Some(DARK));
    assert_ne!(Palette::of(&state), DARK);
}
