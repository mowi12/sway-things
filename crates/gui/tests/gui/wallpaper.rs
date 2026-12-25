// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Wallpaper page: the preview of the displays, the pictures of the wallpaper folder, the
//! way back to the default, and the notice about wallpaper tools that the user's config starts.

use super::*;
use sway_things_core::registry::wallpaper::FOLDER;
use sway_things_ui::tile;

pub(crate) fn check_wallpaper() -> Vec<(String, Outcome)> {
    vec![
        (
            "wallpaper: a picture for one display".to_owned(),
            check_wallpaper_picker(),
        ),
        (
            "wallpaper: the displays side by side, as on the Displays page".to_owned(),
            check_wallpaper_arrangement(DESK_OUTPUTS, &[(LEFT, "DP-4"), (RIGHT, "DP-5")]),
        ),
        (
            "wallpaper: displays above, turned and scaled, as on the Displays page".to_owned(),
            check_wallpaper_arrangement(
                STACKED_OUTPUTS,
                &[(LEFT, "DP-4"), (RIGHT, "DP-5"), (PANEL, "eDP-1")],
            ),
        ),
        (
            "wallpaper: the config's PNG comes back by its tile, Use Default and Reset page"
                .to_owned(),
            check_wallpaper_default("png"),
        ),
        (
            "wallpaper: the config's WebP comes back, and says it can't be read".to_owned(),
            check_wallpaper_default("webp"),
        ),
        (
            "wallpaper: a fit alone keeps the config's picture".to_owned(),
            check_wallpaper_fit_alone(),
        ),
        (
            "wallpaper: a collection is picked with a click and edited in a view of its own"
                .to_owned(),
            check_collections(),
        ),
        (
            "wallpaper: a tool of the config is managed externally".to_owned(),
            check_wallpaper_notice(),
        ),
    ]
}

/// The screen of a laptop, without a serial, so it is stored by its name.
pub(crate) const LAPTOP_SCREEN: &str = r#"[{"name": "eDP-1", "make": "BOE", "model": "0x0BCA",
  "serial": "Unknown", "active": true, "primary": false,
  "modes": [{"width": 1920, "height": 1080, "refresh": 60000}],
  "current_mode": {"width": 1920, "height": 1080, "refresh": 60000},
  "rect": {"x": 0, "y": 0, "width": 1920, "height": 1080}}]"#;

/// A monitor, one turned on its side right of it at 150 %, and a laptop panel at 200 % below,
/// toward the middle.
const STACKED_OUTPUTS: &str = r#"[
  {"name": "DP-4", "active": true, "primary": false, "make": "Samsung", "model": "LF27T850",
   "serial": "A1", "scale": 1.0, "transform": "normal", "focused": true,
   "modes": [{"width": 2560, "height": 1440, "refresh": 59951}],
   "current_mode": {"width": 2560, "height": 1440, "refresh": 59951},
   "rect": {"x": 0, "y": 0, "width": 2560, "height": 1440}},
  {"name": "DP-5", "active": true, "primary": false, "make": "Samsung", "model": "LF27T850",
   "serial": "B2", "scale": 1.5, "transform": "90",
   "modes": [{"width": 2560, "height": 1440, "refresh": 59951}],
   "current_mode": {"width": 2560, "height": 1440, "refresh": 59951},
   "rect": {"x": 2560, "y": 0, "width": 960, "height": 1707}},
  {"name": "eDP-1", "active": true, "primary": false, "make": "BOE", "model": "0x0BCA",
   "serial": "C3", "scale": 2.0, "transform": "normal",
   "modes": [{"width": 2880, "height": 1800, "refresh": 60000}],
   "current_mode": {"width": 2880, "height": 1800, "refresh": 60000},
   "rect": {"x": 560, "y": 1440, "width": 1440, "height": 900}}
]"#;

/// Where the tiles of `tiles` are, each by its name, relative to the first one and in its size:
/// x, y, width and height. Tiles are a pixel in from their output's edges on both pages.
fn relative_places(tiles: &[(String, gtk::Widget)]) -> Vec<(String, [f64; 4])> {
    let bounds: Vec<(String, [f64; 4])> = tiles
        .iter()
        .filter_map(|(name, tile)| {
            let parent = tile.parent()?;
            let bounds = tile.compute_bounds(&parent)?;
            Some((
                name.clone(),
                [
                    f64::from(bounds.x()) - 1.0,
                    f64::from(bounds.y()) - 1.0,
                    f64::from(bounds.width()) + 2.0,
                    f64::from(bounds.height()) + 2.0,
                ],
            ))
        })
        .collect();
    let Some((_, [x, y, width, height])) = bounds.first().cloned() else {
        return Vec::new();
    };
    bounds
        .into_iter()
        .map(|(name, [tx, ty, tw, th])| {
            (
                name,
                [(tx - x) / width, (ty - y) / height, tw / width, th / height],
            )
        })
        .collect()
}

/// The tiles of the Wallpaper page of `window` place the outputs of `outputs` as the Displays
/// page does: the same places and sizes, relative to each other, of each output in `shown`
/// (its identifier and its connector). Outputs that are off don't show on the Wallpaper page.
fn check_wallpaper_arrangement(outputs: &str, shown: &[(&str, &str)]) -> Outcome {
    let sway = with_outputs(&[outputs]);
    let fixture = displays_fixture(&sway, "version = 1\n")?;
    let window = open(&fixture, Page::Displays)?;
    let (arrangement, _) = displays(&window)?;
    let on_displays: Vec<(String, gtk::Widget)> = arrangement
        .canvas()
        .tiles()
        .into_iter()
        .filter_map(|(id, tile)| {
            let (_, name) = shown.iter().find(|(known, _)| *known == id)?;
            Some(((*name).to_owned(), tile.upcast()))
        })
        .collect();
    let displays_places = relative_places(&on_displays);

    window.show_page(Page::Wallpaper);
    settle(&window)?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let on_wallpaper = || -> Vec<(String, gtk::Widget)> {
        let tiles: Vec<(String, gtk::Widget)> = all::<gtk::Button>(&content)
            .into_iter()
            .filter(|button| button.has_css_class("st-wallpaper-tile"))
            .filter_map(|tile| {
                let tooltip = tile.tooltip_text()?;
                let name = tooltip.rsplit(" \u{b7} ").next()?.to_owned();
                Some((name, tile.upcast()))
            })
            .collect();
        // In the order of the Displays page.
        shown
            .iter()
            .filter_map(|(_, name)| tiles.iter().find(|(known, _)| known == name).cloned())
            .chain(
                tiles
                    .iter()
                    .filter(|(known, _)| !shown.iter().any(|(_, name)| name == known))
                    .cloned(),
            )
            .collect()
    };
    // Every tile there and placed.
    let ready = run_until(Duration::from_secs(5), || {
        let tiles = on_wallpaper();
        tiles.len() == shown.len() && tiles.iter().all(|(_, tile)| tile.width() > 1)
    });
    let names: Vec<String> = on_wallpaper().into_iter().map(|(name, _)| name).collect();
    ensure(ready, &format!("  the Wallpaper page shows {names:?}"))?;
    let wallpaper_places = relative_places(&on_wallpaper());
    let alike = displays_places.len() == shown.len()
        && displays_places
            .iter()
            .zip(&wallpaper_places)
            .all(|((a, on_a), (b, on_b))| {
                a == b && on_a.iter().zip(on_b).all(|(x, y)| (x - y).abs() < 0.03)
            });
    ensure(
        alike,
        &format!(
            "  the Displays page places {displays_places:?}, the Wallpaper page {wallpaper_places:?}"
        ),
    )?;
    window.destroy();
    Ok(())
}

/// A wallpaper folder with two pictures, a file that isn't one, and a subfolder with a picture.
fn wallpaper_folder() -> Result<tempfile::TempDir, String> {
    let pictures = tempfile::tempdir().map_err(|error| error.to_string())?;
    for name in ["a.png", "b.jpg", "notes.txt"] {
        std::fs::write(pictures.path().join(name), b"").map_err(|error| error.to_string())?;
    }
    std::fs::create_dir(pictures.path().join("Holidays")).map_err(|error| error.to_string())?;
    std::fs::write(pictures.path().join("Holidays/c.webp"), b"")
        .map_err(|error| error.to_string())?;
    Ok(pictures)
}

/// The preview shows the screen of the session; switched to one display at a time, the tile of
/// the display is the one edited. The pictures of the wallpaper folder and its subfolders are
/// offered, and picking one sets it for that display and selects it.
fn check_wallpaper_picker() -> Outcome {
    let pictures = wallpaper_folder()?;
    let sway = with_outputs(&[LAPTOP_SCREEN]);
    let stored = format!(
        "{STORED}\n[app]\nwallpaper_folder = {:?}\n",
        pictures.path().display().to_string()
    );
    let fixture = displays_fixture(&sway, &stored)?;
    let window = open(&fixture, Page::Wallpaper)?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let same = all::<Switch>(&content)
        .into_iter()
        .next()
        .ok_or_else(|| "  no switch for all displays".to_owned())?;
    ensure(same.active(), "  the displays start out edited one by one")?;
    let tiles = || -> Vec<gtk::Button> {
        all::<gtk::Button>(&content)
            .into_iter()
            .filter(|button| button.has_css_class("st-wallpaper-tile"))
            .collect()
    };
    let shown = run_until(Duration::from_secs(5), || tiles().len() == 1);
    let names: Vec<String> = tiles()
        .iter()
        .filter_map(|tile| tile.tooltip_text().map(Into::into))
        .collect();
    ensure(
        shown && names == ["BOE 0x0BCA · eDP-1"],
        &format!("  the preview shows {names:?}"),
    )?;
    let pictures_shown = || pictures_of(&content);
    let loaded = run_until(Duration::from_secs(5), || pictures_shown().len() == 3);
    ensure(
        loaded,
        &format!("  {} pictures are offered", pictures_shown().len()),
    )?;
    let chips: Vec<String> = all::<gtk::ToggleButton>(&content)
        .into_iter()
        .filter(|chip| chip.has_css_class("st-chip"))
        .flat_map(|chip| all::<gtk::Label>(chip.upcast_ref()))
        .map(|label| label.text().into())
        .collect();
    ensure(
        chips == ["All", "Holidays"],
        &format!("  the chips are {chips:?}"),
    )?;

    same.set_active(false);
    settle(&window)?;
    ensure(
        tiles().iter().any(|tile| tile.has_css_class("st-editing")),
        "  the display isn't marked as edited",
    )?;
    let second = pictures_shown()
        .into_iter()
        .nth(1)
        .ok_or_else(|| "  no second picture".to_owned())?;
    second.emit_activate();
    wait_for_model(&fixture.model)?;
    let path = pictures.path().join("b.jpg");
    let expected = format!("output \"eDP-1\" bg \"'{}'\" fill #000000", path.display());
    ensure(
        sway.commands().last() == Some(&expected),
        &format!("  sent {:?}", sway.commands()),
    )?;
    let image = Registry::builtin()
        .get("wallpaper.image")
        .ok_or_else(|| "  no wallpaper image".to_owned())?;
    let view = fixture
        .model
        .view(image, Some("eDP-1"))
        .ok_or_else(|| "  no settings".to_owned())?;
    ensure(
        view.source
            == Source::Stored {
                layer: Layer::Host,
                for_type: false,
            },
        &format!("  the display's image comes from {:?}", view.source),
    )?;
    settle(&window)?;
    let selected = pictures_shown().into_iter().nth(1);
    ensure(
        selected.is_some_and(|picture| tile::is_picked(&picture)),
        "the picture in use isn't selected",
    )?;
    let title = all::<gtk::Label>(&content)
        .into_iter()
        .any(|label| label.has_css_class("st-wallpaper-title") && label.text() == "b.jpg");
    ensure(title, "  the picture in use isn't named")?;
    window.destroy();
    Ok(())
}

/// The pictures of the grid of the _Default_ tile, after it. The other grids, such as the
/// collections with the tile of the Sway Things photos, don't count.
fn pictures_of(content: &gtk::Widget) -> Vec<gtk::FlowBoxChild> {
    let children = all::<gtk::FlowBoxChild>(content);
    let is_default = |child: &gtk::FlowBoxChild| child.widget_name() == DEFAULT_TILE;
    let Some(grid) = children
        .iter()
        .find(|child| is_default(child))
        .and_then(WidgetExt::parent)
    else {
        return Vec::new();
    };
    children
        .into_iter()
        .filter(|child| child.parent().as_ref() == Some(&grid) && !is_default(child))
        .collect()
}

/// The widget name of the _Default_ tile.
const DEFAULT_TILE: &str = "st-wallpaper-default";

/// A picture of 16×10 pixels as PNG at `path`.
fn write_png(path: &Path) -> Outcome {
    let pixbuf = gtk::gdk_pixbuf::Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, false, 8, 16, 10)
        .ok_or_else(|| "  no pixbuf".to_owned())?;
    pixbuf.fill(0x2855_77ff);
    pixbuf
        .savev(path, "png", &[])
        .map_err(|error| format!("  the PNG wasn't written: {error}"))
}

/// The user's config sets a picture outside the wallpaper folder (`extension`: a PNG that can be
/// read, or a WebP that can't). It shows as the default, selected, with where it comes from;
/// after another picture is picked, the _Default_ tile, _Use Default_ and _Reset Page…_ each
/// bring it back and send the user's line.
fn check_wallpaper_default(extension: &str) -> Outcome {
    let pictures = wallpaper_folder()?;
    let backgrounds = tempfile::tempdir().map_err(|error| error.to_string())?;
    let original = backgrounds.path().join(format!("original.{extension}"));
    if extension == "png" {
        write_png(&original)?;
    } else {
        // No loader reads an empty file, like swaybg without the WebP loader.
        std::fs::write(&original, b"").map_err(|error| error.to_string())?;
    }
    let sway = with_outputs(&[LAPTOP_SCREEN]);
    let stored = format!(
        "{STORED}\n[app]\nwallpaper_folder = {:?}\n",
        pictures.path().display().to_string()
    );
    let users = format!("{USERS}output * bg {} fill #102030\n", original.display());
    let fixture = fixture_in(SWAY, &stored, &users, true, Some(&sway))?;
    let known = run_until(Duration::from_secs(5), || fixture.model.outputs_known());
    ensure(known, "  the outputs weren't read within 5 s")?;
    let window = open(&fixture, Page::Wallpaper)?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let loaded = run_until(Duration::from_secs(5), || pictures_of(&content).len() == 3);
    ensure(loaded, "  the pictures weren't listed within 5 s")?;
    let page = DefaultPage {
        use_default: button_labeled(&content, "Use Default")
            .ok_or_else(|| "  no Use Default button".to_owned())?,
        reset_page: page_view(&window)
            .and_then(|view| view.reset_button().cloned())
            .ok_or_else(|| "  no Reset page button".to_owned())?,
        name: format!("original.{extension}"),
        users_line: format!("output * bg \"'{}'\" fill #102030", original.display()),
        window: &window,
        content,
        fixture: &fixture,
        sway: &sway,
    };

    page.shows_default("at first")?;
    // The warning that the picture can't be read comes once it was tried.
    let warned = run_until(Duration::from_secs(5), || {
        page.labeled("st-wallpaper-warning")
            .iter()
            .any(|text| text.starts_with(&format!("{} can’t be read", page.name)))
            == (extension == "webp")
    });
    ensure(
        warned,
        &format!(
            "  the warning shows {:?}",
            page.labeled("st-wallpaper-warning")
        ),
    )?;

    page.pick_another("tile")?;
    page.default_tile()
        .ok_or_else(|| "  no Default tile".to_owned())?
        .emit_activate();
    page.back("the Default tile")?;

    page.pick_another("button")?;
    page.use_default.emit_clicked();
    page.back("Use Default")?;

    page.pick_another("page")?;
    fixture.model.reset_page(Page::Wallpaper);
    page.back("Reset page")?;
    ensure(
        !page.reset_page.is_sensitive(),
        "  after Reset page: the wallpaper folder is still stored",
    )?;
    window.destroy();
    Ok(())
}

/// The user's config sets a picture, and only the fit is changed on the page: the picture stays,
/// drawn with the new fit, and _Use Default_ goes back to the user's line.
fn check_wallpaper_fit_alone() -> Outcome {
    let backgrounds = tempfile::tempdir().map_err(|error| error.to_string())?;
    let original = backgrounds.path().join("original.png");
    write_png(&original)?;
    let sway = with_outputs(&[LAPTOP_SCREEN]);
    let users = format!("{USERS}output * bg {} fill #102030\n", original.display());
    let fixture = fixture_in(SWAY, STORED, &users, true, Some(&sway))?;
    let known = run_until(Duration::from_secs(5), || fixture.model.outputs_known());
    ensure(known, "  the outputs weren't read within 5 s")?;
    let window = open(&fixture, Page::Wallpaper)?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let fit = all::<gtk::ToggleButton>(&content)
        .into_iter()
        .find(|button| button.label().as_deref() == Some("Fit"))
        .ok_or_else(|| "  no Fit button".to_owned())?;
    fit.set_active(true);
    wait_for_model(&fixture.model)?;
    settle(&window)?;
    let expected = format!("output * bg \"'{}'\" fit #102030", original.display());
    ensure(
        sway.commands().last() == Some(&expected),
        &format!("  sent {:?}", sway.commands()),
    )?;
    let image = Registry::builtin()
        .get("wallpaper.image")
        .ok_or_else(|| "  no wallpaper image".to_owned())?;
    let view = fixture
        .model
        .view(image, None)
        .map(|view| (view.source, view.value));
    ensure(
        matches!(&view, Some((Source::Stored { .. }, Value::Text(text))) if *text == original.display().to_string()),
        &format!("  the image is {view:?}"),
    )?;
    let use_default = button_labeled(&content, "Use Default")
        .ok_or_else(|| "  no Use Default button".to_owned())?;
    ensure(use_default.is_drawable(), "  Use Default isn't offered")?;
    use_default.emit_clicked();
    wait_for_model(&fixture.model)?;
    let users_line = format!("output * bg \"'{}'\" fill #102030", original.display());
    ensure(
        sway.commands().last() == Some(&users_line),
        &format!("  Use Default sent {:?}", sway.commands().last()),
    )?;
    window.destroy();
    Ok(())
}

/// A click on a collection shows it and stays with all of them. Its pen opens it: there, a click
/// on a picture shows that one, and only its mark removes it. The way back leads to the
/// collection it came from.
#[expect(
    clippy::too_many_lines,
    reason = "one visit to the collections, step after step"
)]
fn check_collections() -> Outcome {
    let pictures = tempfile::tempdir().map_err(|error| error.to_string())?;
    let mut paths = Vec::new();
    for name in ["a", "b", "c"] {
        let path = pictures.path().join(format!("{name}.png"));
        write_png(&path)?;
        paths.push(path.display().to_string());
    }
    let sway = with_outputs(&[LAPTOP_SCREEN]);
    let stored = format!(
        "{STORED}\n[collection.Evening]\npictures = [{:?}]\n[collection.Nature]\npictures = {paths:?}\n",
        paths[0]
    );
    let fixture = displays_fixture(&sway, &stored)?;
    let window = open(&fixture, Page::Wallpaper)?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let named = |tooltip: &str| -> Vec<gtk::Button> {
        all::<gtk::Button>(&content)
            .into_iter()
            .filter(|button| button.tooltip_text().as_deref() == Some(tooltip))
            .collect()
    };
    let card = |name: &str| {
        all::<gtk::FlowBoxChild>(&content)
            .into_iter()
            .find(|child| {
                all::<gtk::Label>(child.upcast_ref())
                    .iter()
                    .any(|label| label.text() == name)
            })
    };
    let entries = || {
        fixture.model.state().map(|state| {
            sway_things_core::wallpaper::Collection::load(&state, "Nature")
                .entries
                .len()
        })
    };
    let nature = card("Nature").ok_or("  no card of the collection")?;
    nature.emit_activate();
    wait_for_model(&fixture.model)?;
    settle(&window)?;
    let shown = fixture
        .model
        .state()
        .and_then(|state| state.get("wallpaper.collection", None).cloned());
    ensure(
        shown == Some(Value::Text("Nature".to_owned())),
        &format!("  a click on the collection shows {shown:?}"),
    )?;
    ensure(
        card("Nature").is_some_and(|card| tile::is_picked(&card))
            && card("Evening").is_some_and(|card| !tile::is_picked(&card)),
        "  the collection shown isn't the one marked",
    )?;

    named("Edit Collection")
        .last()
        .ok_or("  no pen on the collection")?
        .emit_clicked();
    settle(&window)?;
    ensure(card("Evening").is_none(), "  the other collections stay")?;
    let back = named("All Collections");
    let back = back.first().ok_or("  no way back")?;
    ensure(back.is_focus(), "  the focus isn't on the way back")?;
    let members = || -> Vec<gtk::FlowBoxChild> {
        named("Remove from Collection")
            .iter()
            .filter_map(|mark| mark.ancestor(gtk::FlowBoxChild::static_type()))
            .filter_map(|child| child.downcast().ok())
            .collect()
    };
    ensure(members().len() == 3, "  its pictures aren't there")?;
    members()[1].emit_activate();
    wait_for_model(&fixture.model)?;
    settle(&window)?;
    ensure(
        entries() == Some(3),
        "  a click on a picture takes it out of the collection",
    )?;
    ensure(
        run_until(Duration::from_secs(5), || {
            members().get(1).is_some_and(tile::is_picked)
        }),
        "  a click on a picture doesn't show it",
    )?;
    named("Remove from Collection")[2].emit_clicked();
    wait_for_model(&fixture.model)?;
    settle(&window)?;
    ensure(
        entries() == Some(2) && members().len() == 2,
        "  the mark doesn't remove the picture",
    )?;

    back.emit_clicked();
    settle(&window)?;
    ensure(
        card("Nature").is_some_and(|card| card.is_focus()),
        "  the way back doesn't lead to the collection",
    )?;
    window.destroy();
    Ok(())
}

/// The Wallpaper page of [`check_wallpaper_default`], with the user's picture.
struct DefaultPage<'a> {
    window: &'a Window,
    content: gtk::Widget,
    fixture: &'a Fixture,
    sway: &'a FakeSway,
    use_default: gtk::Button,
    reset_page: gtk::Button,
    /// The file name of the user's picture.
    name: String,
    /// The command of the user's `bg` line.
    users_line: String,
}

impl DefaultPage<'_> {
    /// The _Default_ tile of the grid.
    fn default_tile(&self) -> Option<gtk::FlowBoxChild> {
        all::<gtk::FlowBoxChild>(&self.content)
            .into_iter()
            .find(|child| child.widget_name() == DEFAULT_TILE)
    }

    /// The texts of the labels shown with `class`.
    fn labeled(&self, class: &str) -> Vec<String> {
        all::<gtk::Label>(&self.content)
            .into_iter()
            .filter(|label| label.has_css_class(class) && label.is_drawable())
            .map(|label| label.text().into())
            .collect()
    }

    /// The user's picture shows, from their config, with the _Default_ tile selected.
    fn shows_default(&self, step: &str) -> Outcome {
        settle(self.window)?;
        let image = Registry::builtin()
            .get("wallpaper.image")
            .ok_or_else(|| "  no wallpaper image".to_owned())?;
        let source = self.fixture.model.view(image, None).map(|view| view.source);
        ensure(
            matches!(source, Some(Source::Config { .. })),
            &format!("  {step}: the image comes from {source:?}"),
        )?;
        let title = self.labeled("st-wallpaper-title");
        ensure(
            title == [self.name.as_str()],
            &format!("  {step}: the title is {title:?}"),
        )?;
        let origin = self
            .labeled("st-dim")
            .iter()
            .any(|text| text.starts_with("Default · from your config, "));
        ensure(
            origin,
            &format!("  {step}: nothing says where it comes from"),
        )?;
        ensure(
            self.default_tile()
                .is_some_and(|tile| tile::is_picked(&tile))
                && !self.use_default.is_drawable(),
            &format!("  {step}: the Default tile isn't selected, or Use Default shows"),
        )?;
        // The folder of the pictures is stored on this page until _Reset Page_ resets it too.
        let folder_stored = self
            .fixture
            .model
            .state()
            .is_some_and(|state| state.get(FOLDER, None).is_some());
        ensure(
            self.reset_page.is_sensitive() == folder_stored,
            &format!(
                "  {step}: Reset page can be pressed: {}, the folder is stored: {folder_stored}",
                self.reset_page.is_sensitive()
            ),
        )
    }

    /// Picks the second picture of the folder, b.jpg.
    fn pick_another(&self, step: &str) -> Outcome {
        let second = pictures_of(&self.content)
            .into_iter()
            .nth(1)
            .ok_or_else(|| "  no second picture".to_owned())?;
        second.emit_activate();
        wait_for_model(&self.fixture.model)?;
        settle(self.window)?;
        let title = self.labeled("st-wallpaper-title");
        ensure(
            title == ["b.jpg"] && self.use_default.is_drawable() && self.reset_page.is_sensitive(),
            &format!("  {step}: after picking b.jpg the title is {title:?}"),
        )?;
        ensure(
            !self
                .default_tile()
                .is_some_and(|tile| tile::is_picked(&tile)),
            &format!("  {step}: the Default tile stays selected"),
        )
    }

    /// After `step`, the user's picture is back, and their line was sent.
    fn back(&self, step: &str) -> Outcome {
        wait_for_model(&self.fixture.model)?;
        self.shows_default(&format!("after {step}"))?;
        let last = self.sway.commands().last().cloned();
        ensure(
            last.as_ref() == Some(&self.users_line),
            &format!("  {step}: sent {last:?}"),
        )
    }
}

/// A wallpaper tool that the user's config starts is named with its line.
fn check_wallpaper_notice() -> Outcome {
    let users = format!("{USERS}exec swww-daemon\n");
    let fixture = fixture(SWAY, STORED, &users, true)?;
    let window = open(&fixture, Page::Wallpaper)?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let notice = all::<gtk::Label>(&content)
        .into_iter()
        .find(|label| label.text().starts_with("Your config starts swww-daemon ("));
    ensure(
        notice.is_some_and(|label| label.is_drawable() && label.text().contains(":3)")),
        "  no notice about swww-daemon at line 3",
    )?;
    window.destroy();
    Ok(())
}
