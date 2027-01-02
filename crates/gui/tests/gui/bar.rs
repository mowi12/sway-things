// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Bar page with Waybar: the preview and its summary, the lanes moved with the keyboard,
//! the menu and a drop, a removal undone, the picker, an item's basic settings, a command of
//! the user's with its test run, the looks and the switch to swaybar, the handover of a waybar
//! the user's sway config starts; screenshots of each part in light and dark.

use super::*;
use sway_things_ui::PictureRow;

/// The open window titled `title`, waited for.
fn window_titled(title: &str) -> Result<gtk::Window, String> {
    let mut found = None;
    run_until(Duration::from_secs(3), || {
        found = gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|window| window.downcast::<gtk::Window>().ok())
            .find(|window| window.title().as_deref() == Some(title) && window.is_visible());
        found.is_some()
    });
    found.ok_or_else(|| format!("  no window \"{title}\""))
}

/// The button in `widget` whose label or texts say `label`.
fn button_with(widget: &gtk::Widget, label: &str) -> Result<gtk::Button, String> {
    all::<gtk::Button>(widget)
        .into_iter()
        .find(|button| {
            button.label().as_deref() == Some(label)
                || all_texts(button.upcast_ref())
                    .iter()
                    .any(|text| text == label)
        })
        .ok_or_else(|| format!("  no button \"{label}\""))
}

/// The three lanes of the open Bar page.
fn lanes(window: &Window) -> Result<Vec<gtk::ListBox>, String> {
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let lanes: Vec<gtk::ListBox> = all::<gtk::ListBox>(&content)
        .into_iter()
        .filter(|list| list.has_css_class("st-bar-lane-list"))
        .collect();
    ensure(lanes.len() == 3, &format!("  {} lanes", lanes.len()))?;
    Ok(lanes)
}

/// The rows of `lane`.
fn rows_of(lane: &gtk::ListBox) -> Vec<gtk::ListBoxRow> {
    all::<gtk::ListBoxRow>(lane.upcast_ref())
}

/// The box of `lane`, with its heading and _Add Item…_.
fn lane_box(lane: &gtk::ListBox) -> Result<gtk::Widget, String> {
    lane.parent()
        .ok_or_else(|| "  a lane has no box".to_owned())
}

/// Presses `key` with `modifiers` on `row`: each of its key controllers in turn, until one
/// handles it.
fn press(row: &gtk::ListBoxRow, key: gtk::gdk::Key, modifiers: gtk::gdk::ModifierType) -> Outcome {
    use gtk::glib::translate::IntoGlib as _;
    let controllers: Vec<gtk::EventControllerKey> = row
        .observe_controllers()
        .into_iter()
        .filter_map(Result::ok)
        .filter_map(|controller| controller.downcast::<gtk::EventControllerKey>().ok())
        .collect();
    ensure(!controllers.is_empty(), "  a row doesn't listen to keys")?;
    let handled = controllers.iter().any(|controller| {
        controller.emit_by_name::<bool>("key-pressed", &[&key.into_glib(), &0u32, &modifiers])
    });
    ensure(handled, &format!("  {key:?} isn't handled"))
}

/// The value of the list setting `key` in `model`.
pub(crate) fn list_value(model: &Model, key: &str) -> Result<Vec<String>, String> {
    match model.view(setting(key)?, None).map(|view| view.value) {
        Some(Value::List(list)) => Ok(list),
        other => Err(format!("  {key} is {other:?}")),
    }
}

/// The value of setting `key` in `model`.
fn value(model: &Model, key: &str) -> Result<Option<Value>, String> {
    Ok(model.view(setting(key)?, None).map(|view| view.value))
}

/// Scrolls the page of `window` so `widget` shows.
fn scroll_to(window: &Window, widget: &impl IsA<gtk::Widget>) -> Outcome {
    let viewport = window
        .content()
        .and_then(|content| find::<gtk::Viewport>(&content))
        .ok_or_else(|| "  the page doesn't scroll".to_owned())?;
    viewport.scroll_to(widget, None);
    settle(window)
}

/// The checks of the Bar page, each with its name.
pub(crate) fn check_bar_pages() -> Vec<(String, Outcome)> {
    vec![
        (
            "bar: the lanes, the picker, an item, a command with its test, the looks, the program"
                .to_owned(),
            check_bar(),
        ),
        (
            "bar: the preview draws waybar's widgets with the user's own stylesheet".to_owned(),
            check_bar_preview(),
        ),
        (
            "bar: the user's own bar is taken over and given back".to_owned(),
            check_bar_takeover(),
        ),
        (
            "bar: a new bar that runs is kept, and one that ends goes back".to_owned(),
            check_bar_kept(),
        ),
        (
            "bar: another program asks to be kept, and goes back without an answer".to_owned(),
            check_bar_program_kept(),
        ),
        (
            "bar: a new bar nobody kept is taken back when the app starts again".to_owned(),
            check_bar_after_crash(),
        ),
        (
            "bar: Earlier Bars restores the bar picked, with its program and items".to_owned(),
            check_earlier_bars(),
        ),
        (
            "bar: rows show while they change something, the preview while the page scrolls"
                .to_owned(),
            check_bar_rows(),
        ),
        (
            "bar: a new bar's preview shows its icons, and a click opens the item it hits"
                .to_owned(),
            check_bar_clicks(),
        ),
        (
            "bar: a bar at the left or right edge shows its items below each other".to_owned(),
            check_bar_sides(),
        ),
        (
            "bar: what an item shows is offered with its icon".to_owned(),
            check_bar_choices(),
        ),
        (
            "bar: a wide preview pans with a drag and the wheel".to_owned(),
            check_bar_pan(),
        ),
        (
            "bar: the looks' cards are drawn as the preview is".to_owned(),
            check_bar_looks(),
        ),
        (
            "bar: items become groups in the lanes, by a drop, the keyboard and the menus"
                .to_owned(),
            check_bar_groups(),
        ),
        (
            "bar: the user's own style is a look, and other looks turn it off".to_owned(),
            check_bar_own_style(),
        ),
        (
            "bar: the lanes run from the right in a right-to-left language".to_owned(),
            check_bar_rtl(),
        ),
        (
            "bar: lanes and groups fold, a drag opens them, Find an Item finds".to_owned(),
            check_bar_fold(),
        ),
        (
            "bar: a drop leaves a group folded, a move from a menu opens that group only"
                .to_owned(),
            check_bar_fold_drop(),
        ),
        (
            "bar: the page with groups fits a third of a laptop screen".to_owned(),
            check_bar_group_width(),
        ),
        (
            "bar: a group from another lane lands beside a group, not in it".to_owned(),
            check_bar_group_drop(),
        ),
        (
            "bar: a change to what Find an Item opened stores no fold as open".to_owned(),
            check_bar_fold_find(),
        ),
        (
            "bar: a renamed group keeps its own fold".to_owned(),
            check_bar_fold_rename(),
        ),
    ]
}

/// The list of group `name`'s items in `lane`.
fn group_list(lane: &gtk::ListBox, name: &str) -> Result<gtk::ListBox, String> {
    all::<gtk::ListBox>(row_named(lane, name)?.upcast_ref())
        .into_iter()
        .find(|list| list.has_css_class("st-bar-group-list"))
        .ok_or_else(|| format!("  group {name} has no list"))
}

/// Whether `ui.toml` of `fixture` comes to hold what `holds` wants within 2 s: it is written off
/// the main context.
fn ui_comes_to(fixture: &Fixture, holds: impl Fn(&str) -> bool) -> bool {
    run_until(Duration::from_secs(2), || {
        std::fs::read_to_string(&fixture.ui).is_ok_and(|text| holds(&text))
    })
}

/// A page with the groups Audio (sound, brightness) and System (CPU, memory) and, before them in
/// the End lane, the clock and the battery. The Start lane has the group Net (network, tray).
fn two_groups() -> Result<(Fixture, Window), String> {
    let fixture = fixture(
        SWAY,
        "version = 1\n\n[bar]\nbackend = \"waybar\"\nmodules_left = [\"group/net\"]\n\
         modules_right = [\"clock\", \"battery\", \"group/audio\", \"group/system\"]\n",
        USERS,
        true,
    )?;
    let mut modules = sway_things_core::bar::Modules::default();
    for (name, members) in [
        ("group/net", ["network", "tray"]),
        ("group/audio", ["pulseaudio", "backlight"]),
        ("group/system", ["cpu", "memory"]),
    ] {
        if let Some(definition) = serde_json::json!({ "modules": members }).as_object() {
            modules.set(name, definition.clone());
        }
    }
    fixture.model.bar().set_modules(modules);
    wait_for_model(&fixture.model)?;
    let window = open(&fixture, Page::Bar)?;
    Ok((fixture, window))
}

/// A point on `row`, a bit below its middle, in the box of `lane`.
fn place_in(lane: &gtk::ListBox, row: &gtk::ListBoxRow) -> Result<(f64, f64), String> {
    let bounds = row
        .compute_bounds(&lane_box(lane)?)
        .ok_or_else(|| "  the row has no place".to_owned())?;
    Ok((
        f64::from(bounds.x() + bounds.width() / 2.0),
        f64::from(bounds.y() + bounds.height() * 0.6),
    ))
}

/// Drops the item `payload` names onto `row` in `lane`, a bit below its middle.
fn drop_on(lane: &gtk::ListBox, row: &gtk::ListBoxRow, payload: &str) -> Outcome {
    let lane_root = lane_box(lane)?;
    let (x, y) = place_in(lane, row)?;
    let payload = gtk::glib::value::BoxedValue(Dragged(payload.to_owned()).to_value());
    let dropped: bool =
        controller_of::<gtk::DropTarget>(&lane_root)?.emit_by_name("drop", &[&payload, &x, &y]);
    ensure(dropped, "  the drop wasn't taken")
}

/// Folds group `name` in `lane` with − on its card.
fn fold_group(window: &Window, lane: &gtk::ListBox, name: &str) -> Outcome {
    let card = row_named(lane, name)?;
    card.grab_focus();
    press(&card, gtk::gdk::Key::minus, gtk::gdk::ModifierType::empty())?;
    settle(window)?;
    ensure(
        !group_list(lane, name)?.is_visible(),
        &format!("  − doesn't fold {name}"),
    )
}

/// The clock dropped onto the folded group Audio goes to its end, and Audio stays folded with the
/// focus on its card, also if the drag had opened it. The battery added to System from its menu
/// opens System and has the focus there. Audio before it stays folded, although System's new place
/// was Audio's until the lane was stored.
fn check_bar_fold_drop() -> Outcome {
    let (fixture, window) = two_groups()?;
    let lane = &lanes(&window)?[2];
    scroll_to(&window, lane)?;
    fold_group(&window, lane, "group/audio")?;
    fold_group(&window, lane, "group/system")?;
    let audio_folded = |after: &str| -> Outcome {
        ensure(
            !group_list(lane, "group/audio")?.is_visible()
                && fixture.model.is_collapsed(Page::Bar, "group/audio"),
            &format!("  {after} opened the group Audio"),
        )
    };
    drop_on(lane, &row_named(lane, "group/audio")?, "2\n0")?;
    wait_for_model(&fixture.model)?;
    settle(&window)?;
    ensure(
        members(&fixture.model, "group/audio")? == strings(&["pulseaudio", "backlight", "clock"]),
        "  the clock isn't at the end of the group",
    )?;
    audio_folded("the drop")?;
    ensure(
        row_named(lane, "group/audio")?.is_focus(),
        "  the group's card doesn't have the focus after the drop",
    )?;
    // The group's menu: the battery, now first in the lane, goes into System.
    let menu = all::<gtk::MenuButton>(row_named(lane, "battery")?.upcast_ref())
        .into_iter()
        .next()
        .ok_or_else(|| "  the battery has no menu".to_owned())?;
    menu_entry(&menu, "Group With…")?;
    button_with(menu.upcast_ref(), "Add to System")?.emit_clicked();
    // Something else changes while the groups are stored but not the lane yet: it draws now.
    fixture.model.emit_changed();
    wait_for_model(&fixture.model)?;
    settle(&window)?;
    ensure(
        group_list(lane, "group/system")?.is_visible() && row_named(lane, "battery")?.is_focus(),
        "  the group doesn't open to show the battery with the focus",
    )?;
    audio_folded("the move into System")?;
    // A drag that rests on Audio opens it; the memory dropped inside leaves it stored as folded.
    let drop = controller_of::<gtk::DropTarget>(&lane_box(lane)?)?;
    let card = row_named(lane, "group/audio")?;
    let (x, y) = place_in(lane, &card)?;
    let _: gtk::gdk::DragAction = drop.emit_by_name("motion", &[&x, &y]);
    let opened = group_list(lane, "group/audio")?;
    ensure(
        run_until(Duration::from_secs(3), || opened.is_visible()),
        "  a drag that rests on the folded group doesn't open it",
    )?;
    settle(&window)?;
    drop_on(lane, &row_named(lane, "backlight")?, "2\n1\n1")?;
    wait_for_model(&fixture.model)?;
    settle(&window)?;
    ensure(
        members(&fixture.model, "group/audio")?
            == strings(&["pulseaudio", "backlight", "memory", "clock"]),
        "  the memory isn't where it was dropped",
    )?;
    audio_folded("the drop inside")?;
    ensure(
        row_named(lane, "group/audio")?.is_focus(),
        "  the group's card doesn't have the focus after the drop inside",
    )
}

/// The page fits a third of a laptop screen with a group in every lane: a drawer, a long name, a
/// group in a group, an empty one, and members that can't work here. So it does with the groups
/// folded and while an item is dragged onto another. There the count and the menu of a group are
/// below its name, and the shortened name is whole in its accessible label.
fn check_bar_group_width() -> Outcome {
    let fixture = fixture(
        SWAY,
        "version = 1\n\n[bar]\nbackend = \"waybar\"\nmodules_left = [\"clock\", \"cpu\", \
         \"group/system\"]\nmodules_center = [\"group/network-sound-and-everything-else\"]\n\
         modules_right = [\"group/outer\", \"group/empty\"]\n",
        USERS,
        true,
    )?;
    let mut modules = sway_things_core::bar::Modules::default();
    for (name, definition) in [
        (
            "group/system",
            serde_json::json!({"modules": ["mpd", "memory", "disk"], "drawer": {}}),
        ),
        (
            "group/network-sound-and-everything-else",
            serde_json::json!({"modules": ["network", "pulseaudio", "backlight", "battery#two"]}),
        ),
        (
            "group/outer",
            serde_json::json!({"modules": ["group/inner", "tray"]}),
        ),
        (
            "group/inner",
            serde_json::json!({"modules": ["cpu#two", "memory#two"]}),
        ),
        ("group/empty", serde_json::json!({"modules": []})),
    ] {
        if let Some(definition) = definition.as_object() {
            modules.set(name, definition.clone());
        }
    }
    fixture.model.bar().set_modules(modules);
    wait_for_model(&fixture.model)?;
    let window = open(&fixture, Page::Bar)?;
    let view = page_view(&window).ok_or("  no page view")?;
    let content = window.content().ok_or("  no content pane")?;
    let fits = |when: &str| -> Outcome {
        let (content, _, _, _) = view.content().measure(gtk::Orientation::Horizontal, -1);
        println!("bar with groups, {when}: {} px", view.width_for(content));
        ensure(
            view.fits(TILE_WIDTH),
            &format!(
                "  {when}, the page needs {} px, more than {TILE_WIDTH} px",
                view.width_for(content)
            ),
        )
    };
    // mpd isn't installed: its row has a warning once that was checked.
    ensure(
        run_until(Duration::from_secs(5), || {
            all_texts(&content)
                .iter()
                .any(|text| text == "Needs a program that isn't installed")
        }),
        "  no warning on the item that can't work",
    )?;
    fits("unfolded")?;
    let lane = lanes(&window)?;
    // Over the middle of an item, its row shows the hint of what a drop does.
    let cpu = row_named(&lane[0], "cpu")?;
    let drop = controller_of::<gtk::DropTarget>(&lane_box(&lane[0])?)?;
    let (x, y) = place_in(&lane[0], &cpu)?;
    let _: gtk::gdk::DragAction = drop.emit_by_name("motion", &[&x, &y]);
    ensure(
        cpu.has_css_class("st-drop-combine"),
        "  the middle of an item doesn't offer to group",
    )?;
    fits("with the hint of a drop")?;
    drop.emit_by_name::<()>("leave", &[]);
    // A header as narrow as it gets: the count and the menu go below the name.
    let long = row_named(&lane[1], "group/network-sound-and-everything-else")?;
    let header = all::<gtk::Box>(long.upcast_ref())
        .into_iter()
        .find(|part| part.has_css_class("st-bar-group-header"))
        .ok_or_else(|| "  the group has no header".to_owned())?;
    let height = |width: i32| header.measure(gtk::Orientation::Vertical, width).0;
    let (narrowest, natural, _, _) = header.measure(gtk::Orientation::Horizontal, -1);
    ensure(
        height(narrowest) > height(natural),
        "  the count and the menu aren't below the name in a narrow header",
    )?;
    let name = all::<gtk::EditableLabel>(long.upcast_ref())
        .into_iter()
        .next()
        .ok_or_else(|| "  the group has no name".to_owned())?;
    ensure(
        gtk::test_accessible_has_property(&name, gtk::AccessibleProperty::Label),
        "  the name has no accessible label",
    )?;
    for (lane, group) in [
        (&lane[0], "group/system"),
        (&lane[1], "group/network-sound-and-everything-else"),
        (&lane[2], "group/outer"),
        (&lane[2], "group/empty"),
    ] {
        fold_group(&window, lane, group)?;
    }
    fits("folded")
}

/// A group dropped onto a group in another lane goes after it: no group goes into a group.
fn check_bar_group_drop() -> Outcome {
    use sway_things_core::registry::bar as keys;
    let (fixture, window) = two_groups()?;
    let lane = &lanes(&window)?[2];
    scroll_to(&window, lane)?;
    fold_group(&window, lane, "group/audio")?;
    drop_on(lane, &row_named(lane, "group/audio")?, "0\n0")?;
    wait_for_model(&fixture.model)?;
    settle(&window)?;
    let right = list_value(&fixture.model, keys::MODULES_RIGHT)?;
    ensure(
        right
            == strings(&[
                "clock",
                "battery",
                "group/audio",
                "group/net",
                "group/system",
            ]),
        &format!("  the drop gave {right:?}"),
    )
}

/// An item removed from a folded group that _Find an Item_ opened leaves the group stored as
/// folded, so it folds again once the field is empty.
fn check_bar_fold_find() -> Outcome {
    let (fixture, window) = two_groups()?;
    let lane = &lanes(&window)?[2];
    scroll_to(&window, lane)?;
    fold_group(&window, lane, "group/system")?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let find = all::<gtk::SearchEntry>(&content)
        .into_iter()
        .find(|entry| entry.placeholder_text().as_deref() == Some("Find an Item"))
        .ok_or_else(|| "  no Find an Item".to_owned())?;
    find.set_text("memory");
    let opened = group_list(lane, "group/system")?;
    ensure(
        run_until(Duration::from_secs(2), || opened.is_visible()),
        "  Find an Item doesn't open the group",
    )?;
    press(
        &row_named(lane, "cpu")?,
        gtk::gdk::Key::Delete,
        gtk::gdk::ModifierType::empty(),
    )?;
    wait_for_model(&fixture.model)?;
    settle(&window)?;
    ensure(
        members(&fixture.model, "group/system")? == strings(&["memory"]),
        "  Delete doesn't remove the item",
    )?;
    ensure(
        group_list(lane, "group/system")?.is_visible(),
        "  the group folds although Find an Item finds something in it",
    )?;
    find.emit_stop_search();
    let list = group_list(lane, "group/system")?;
    ensure(
        find.text().is_empty() && run_until(Duration::from_secs(2), || !list.is_visible()),
        "  the group stays open once Escape emptied Find an Item",
    )
}

/// A folded group stays folded under its new name. An open one stays open, also under a name whose
/// fold a group left that is gone.
fn check_bar_fold_rename() -> Outcome {
    let (fixture, window) = two_groups()?;
    let lane = &lanes(&window)?[2];
    scroll_to(&window, lane)?;
    let rename = |from: &str, to: &str| -> Outcome {
        let editable = all::<gtk::EditableLabel>(row_named(lane, from)?.upcast_ref())
            .into_iter()
            .next()
            .ok_or_else(|| "  the card has no name to edit".to_owned())?;
        editable.start_editing();
        editable.set_text(to);
        editable.stop_editing(true);
        wait_for_model(&fixture.model)?;
        settle(&window)
    };
    fold_group(&window, lane, "group/audio")?;
    rename("group/audio", "Sound")?;
    ensure(
        !group_list(lane, "group/sound")?.is_visible()
            && !fixture.model.is_collapsed(Page::Bar, "group/audio"),
        "  the folded group doesn't stay folded under its new name",
    )?;
    fixture.model.set_collapsed(Page::Bar, "group/load", true);
    rename("group/system", "Load")?;
    ensure(
        group_list(lane, "group/load")?.is_visible(),
        "  the open group folds under its new name",
    )
}

/// A group folds with ← on its card and is remembered; a drag that rests on it opens it, and
/// it folds again once the drag leaves; a drop onto it puts the item at its end and leaves
/// it folded; a lane folds by its heading; _Find an Item_ opens the lane and the
/// group of the item it finds and dims the others, a group folded by hand meanwhile folds at once,
/// and they fold again once it is emptied; _Unfold All_ opens everything. With a screenshot of the
/// folded lane.
#[expect(clippy::too_many_lines, reason = "one user's way through the folds")]
fn check_bar_fold() -> Outcome {
    use gtk::gdk::{Key, ModifierType};
    use sway_things_core::registry::bar as keys;
    let fixture = fixture(
        SWAY,
        "version = 1\n\n[bar]\nbackend = \"waybar\"\nmodules_right = [\"group/audio\", \
         \"clock\", \"battery\"]\n",
        USERS,
        true,
    )?;
    let model = &fixture.model;
    let mut modules = sway_things_core::bar::Modules::default();
    if let Some(definition) =
        serde_json::json!({"modules": ["pulseaudio", "backlight"]}).as_object()
    {
        modules.set("group/audio", definition.clone());
    }
    model.bar().set_modules(modules);
    wait_for_model(model)?;
    let window = open(&fixture, Page::Bar)?;
    let lane = lanes(&window)?;
    scroll_to(&window, &lane[2])?;
    let inner = group_list(&lane[2], "group/audio")?;
    ensure(inner.is_visible(), "  the group starts folded")?;
    // ← on the card folds it, and it is remembered.
    let card = row_named(&lane[2], "group/audio")?;
    card.grab_focus();
    press(&card, Key::Left, ModifierType::empty())?;
    settle(&window)?;
    ensure(!inner.is_visible(), "  ← doesn't fold the group")?;
    ensure(
        all_texts(card.upcast_ref())
            .iter()
            .any(|text| text == "2 items"),
        "  the folded card doesn't count its items",
    )?;
    ensure(
        ui_comes_to(&fixture, |text| text.contains("\"group/audio\"")),
        "  the fold isn't remembered in ui.toml",
    )?;
    // A drag that rests on the folded group opens it, and folds it again once it leaves.
    let lane_root = lane_box(&lane[2])?;
    let drop = controller_of::<gtk::DropTarget>(&lane_root)?;
    let middle = |row: &gtk::ListBoxRow| -> Result<(f64, f64), String> {
        let bounds = row
            .compute_bounds(&lane_root)
            .ok_or_else(|| "  the row has no place".to_owned())?;
        Ok((
            f64::from(bounds.x() + bounds.width() / 2.0),
            f64::from(bounds.y() + bounds.height() / 2.0),
        ))
    };
    let (x, y) = middle(&card)?;
    let _: gtk::gdk::DragAction = drop.emit_by_name("motion", &[&x, &y]);
    ensure(
        run_until(Duration::from_secs(3), || inner.is_visible()),
        "  a drag that rests on the folded group doesn't open it",
    )?;
    drop.emit_by_name::<()>("leave", &[]);
    settle(&window)?;
    ensure(
        !inner.is_visible(),
        "  the group stays open after the drag left",
    )?;
    // A drop onto the folded group puts the item at its end, and it stays folded.
    let (x, y) = middle(&card)?;
    let _: gtk::gdk::DragAction = drop.emit_by_name("motion", &[&x, &y]);
    let payload = gtk::glib::value::BoxedValue(Dragged("2\n1".to_owned()).to_value());
    let dropped: bool = drop.emit_by_name("drop", &[&payload, &x, &y]);
    ensure(dropped, "  the drop wasn't taken")?;
    wait_for_model(model)?;
    settle(&window)?;
    ensure(
        members(model, "group/audio")? == strings(&["pulseaudio", "backlight", "clock"]),
        &format!(
            "  the drop gave the group {:?}",
            members(model, "group/audio")?
        ),
    )?;
    ensure(
        list_value(model, keys::MODULES_RIGHT)? == strings(&["group/audio", "battery"]),
        "  the clock is still in the lane",
    )?;
    let inner = group_list(&lane[2], "group/audio")?;
    ensure(!inner.is_visible(), "  the drop opens the folded group")?;
    let card = row_named(&lane[2], "group/audio")?;
    card.grab_focus();
    press(&card, Key::plus, ModifierType::empty())?;
    settle(&window)?;
    ensure(inner.is_visible(), "  + doesn't unfold the group")?;
    press(&card, Key::minus, ModifierType::empty())?;
    settle(&window)?;
    ensure(!inner.is_visible(), "  − doesn't fold the group")?;
    // The lane folds by its heading.
    let heading = all::<gtk::Button>(&lane_root)
        .into_iter()
        .find(|button| button.has_css_class("st-bar-lane-heading"))
        .ok_or_else(|| "  the lane has no heading to fold it".to_owned())?;
    heading.emit_clicked();
    settle(&window)?;
    ensure(!lane[2].is_visible(), "  the heading doesn't fold the lane")?;
    shoot_both(&window, "bar-fold")?;
    // Find an Item opens the lane and the group of the clock and dims the others.
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let find = all::<gtk::SearchEntry>(&content)
        .into_iter()
        .find(|entry| entry.placeholder_text().as_deref() == Some("Find an Item"))
        .ok_or_else(|| "  no Find an Item".to_owned())?;
    find.set_text("clock");
    ensure(
        run_until(Duration::from_secs(2), || {
            lane[2].is_visible() && inner.is_visible()
        }),
        "  Find an Item doesn't open the lane and group of what it finds",
    )?;
    ensure(
        row_named(&lane[2], "pulseaudio")?.has_css_class("st-bar-unfound")
            && !row_named(&lane[2], "clock")?.has_css_class("st-bar-unfound"),
        "  Find an Item doesn't dim what it doesn't find",
    )?;
    // A group folded by hand while Find an Item finds something in it folds at once.
    let card = row_named(&lane[2], "group/audio")?;
    card.grab_focus();
    press(&card, Key::minus, ModifierType::empty())?;
    settle(&window)?;
    ensure(
        !inner.is_visible(),
        "  − doesn't fold the group while Find an Item finds in it",
    )?;
    find.set_text("");
    ensure(
        run_until(Duration::from_secs(2), || !lane[2].is_visible()),
        "  the lane stays open once Find an Item is empty",
    )?;
    // Unfold All opens everything, and that is remembered.
    let menu = all::<gtk::MenuButton>(&content)
        .into_iter()
        .find(|button| button.tooltip_text().as_deref() == Some("Menu of the lanes"))
        .ok_or_else(|| "  no menu of the lanes".to_owned())?;
    menu_entry(&menu, "Unfold All")?;
    settle(&window)?;
    ensure(
        lane[2].is_visible() && inner.is_visible(),
        "  Unfold All doesn't open the lane and the group",
    )?;
    ensure(
        ui_comes_to(&fixture, |text| {
            !text.contains("group/audio") && !text.contains("lane/end")
        }),
        "  ui.toml still holds the folds after Unfold All",
    )
}

/// In a right-to-left language the lanes run from the right: Start is on the right of the page
/// and of Waybar's preview (GTK mirrors Waybar's boxes too), and Alt with an arrow goes to the
/// lane on that side of the screen. swaybar's preview keeps the workspaces on the left, as
/// swaybar draws them in any language.
fn check_bar_rtl() -> Outcome {
    let before = gtk::Widget::default_direction();
    gtk::Widget::set_default_direction(gtk::TextDirection::Rtl);
    let result = check_bar_rtl_parts();
    gtk::Widget::set_default_direction(before);
    result
}

/// The parts of [`check_bar_rtl`], with the default direction right-to-left.
fn check_bar_rtl_parts() -> Outcome {
    use gtk::gdk::{Key, ModifierType};
    use sway_things_core::registry::bar as keys;
    let waybar = fixture(
        SWAY,
        "version = 1\n\n[bar]\nbackend = \"waybar\"\n",
        USERS,
        true,
    )?;
    let model = &waybar.model;
    let window = open(&waybar, Page::Bar)?;
    settle(&window)?;
    let x = |widget: &gtk::Widget| {
        widget
            .compute_bounds(&window)
            .map(|bounds| bounds.x())
            .ok_or_else(|| format!("  {} isn't placed", widget.type_().name()))
    };
    let lane = lanes(&window)?;
    let (start, end) = (x(&lane_box(&lane[0])?)?, x(&lane_box(&lane[2])?)?);
    ensure(
        start > end,
        &format!("  Start is at {start}, End at {end}: not mirrored"),
    )?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let lane_of = |class: &str| {
        all::<gtk::Box>(&content)
            .into_iter()
            .find(|widget| widget.has_css_class(class))
            .ok_or_else(|| format!("  no .{class} in the preview"))
    };
    let (start, end) = (
        x(lane_of("modules-left")?.upcast_ref())?,
        x(lane_of("modules-right")?.upcast_ref())?,
    );
    ensure(
        start > end,
        &format!("  Waybar's preview has modules-left at {start}, modules-right at {end}"),
    )?;
    // Alt+Left goes left on the screen: from Start, on the right, to Center.
    let first = rows_of(&lane[0])
        .into_iter()
        .next()
        .ok_or_else(|| "  the start lane is empty".to_owned())?;
    let name = first.widget_name().to_string();
    press(&first, Key::Left, ModifierType::ALT_MASK)?;
    wait_for_model(model)?;
    let center = list_value(model, keys::MODULES_CENTER)?;
    ensure(
        center.last() == Some(&name),
        &format!("  Alt+Left moved {name} to give a center of {center:?}"),
    )?;
    window.destroy();

    let swaybar = fixture(
        SWAY,
        "version = 1\n\n[bar]\nbackend = \"swaybar\"\n",
        USERS,
        true,
    )?;
    let window = open(&swaybar, Page::Bar)?;
    settle(&window)?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let strip = all::<gtk::CenterBox>(&content)
        .into_iter()
        .find(|widget| widget.has_css_class("st-bar-strip"))
        .ok_or_else(|| "  no swaybar preview".to_owned())?;
    let side = |widget: Option<gtk::Widget>| {
        let widget = widget.ok_or_else(|| "  swaybar's preview lacks a lane".to_owned())?;
        widget
            .compute_bounds(&window)
            .map(|bounds| bounds.x())
            .ok_or_else(|| "  a lane of swaybar's preview isn't placed".to_owned())
    };
    let (start, end) = (side(strip.start_widget())?, side(strip.end_widget())?);
    window.destroy();
    ensure(
        start < end,
        &format!("  swaybar's preview has its workspaces at {start}, its status at {end}"),
    )
}

/// The Bar page with Waybar: every part, used as a user would, and its screenshots.
fn check_bar() -> Outcome {
    let settings = gtk::Settings::default().ok_or_else(|| "  no GTK settings".to_owned())?;
    check_bar_parts()?;
    for dark in [false, true] {
        set_dark(&settings, dark);
        let scheme = if dark { "dark" } else { "light" };
        let result = shoot_bar(scheme).and_then(|()| check_handover(scheme));
        if result.is_err() {
            set_dark(&settings, false);
            return result;
        }
    }
    set_dark(&settings, false);
    Ok(())
}

/// The interactions of the Bar page.
#[expect(clippy::too_many_lines, reason = "one user's way through the page")]
fn check_bar_parts() -> Outcome {
    use gtk::gdk::{Key, ModifierType};
    use sway_things_core::registry::bar as keys;
    let fixture = fixture(
        SWAY,
        "version = 1\n\n[bar]\nbackend = \"waybar\"\n",
        USERS,
        true,
    )?;
    let model = &fixture.model;
    let window = open(&fixture, Page::Bar)?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    // The preview says the bar in words.
    let summary = all::<gtk::Label>(&content)
        .into_iter()
        .find(|label| label.has_css_class("st-bar-summary"))
        .ok_or_else(|| "  no summary of the bar".to_owned())?;
    ensure(
        summary
            .text()
            .starts_with("Start: Workspaces, Binding mode (resize)")
            && summary
                .text()
                .contains("Center: Window title (Sway Things).")
            && summary.text().contains("Clock (")
            && !summary
                .text()
                .chars()
                .any(|char| ('\u{e000}'..='\u{f8ff}').contains(&char)),
        &format!("  the summary says {:?}", summary.text()),
    )?;
    let lane = lanes(&window)?;
    let names: Vec<String> = rows_of(&lane[0])
        .iter()
        .map(|row| row.widget_name().to_string())
        .collect();
    ensure(
        names == keys::DEFAULT_LEFT,
        &format!("  the left lane shows {names:?}"),
    )?;
    // Alt+Down moves an item down its lane, Alt+Right to the next lane.
    press(&rows_of(&lane[0])[0], Key::Down, ModifierType::ALT_MASK)?;
    wait_for_model(model)?;
    let left = list_value(model, keys::MODULES_LEFT)?;
    ensure(
        left.get(..2) == Some(&strings(&["sway/mode", "sway/workspaces"])[..]),
        &format!("  Alt+Down gave {left:?}"),
    )?;
    settle(&window)?;
    let focused = rows_of(&lane[0])
        .iter()
        .position(gtk::prelude::WidgetExt::is_focus)
        .ok_or_else(|| "  no row of the left lane has the focus after the move".to_owned())?;
    ensure(
        focused == 1,
        &format!("  row {focused} has the focus, not the moved one"),
    )?;
    press(&rows_of(&lane[1])[0], Key::Right, ModifierType::ALT_MASK)?;
    wait_for_model(model)?;
    let center = list_value(model, keys::MODULES_CENTER)?;
    let right = list_value(model, keys::MODULES_RIGHT)?;
    ensure(
        center.is_empty() && right.last().map(String::as_str) == Some("sway/window"),
        &format!("  Alt+Right gave {center:?} and {right:?}"),
    )?;
    settle(&window)?;
    // Ctrl+Z on the page takes the move back.
    let body = page_view(&window)
        .ok_or_else(|| "  no page".to_owned())?
        .content();
    let undo = all::<gtk::Widget>(body.upcast_ref())
        .into_iter()
        .flat_map(|widget| {
            widget
                .observe_controllers()
                .into_iter()
                .filter_map(Result::ok)
                .collect::<Vec<_>>()
        })
        .filter_map(|controller| controller.downcast::<gtk::ShortcutController>().ok())
        .find_map(|controller| {
            let shortcut = controller.item(0).and_downcast::<gtk::Shortcut>()?;
            let trigger = shortcut.trigger()?.to_str();
            (trigger == "<Control>z")
                .then(|| shortcut.action())
                .flatten()
        })
        .ok_or_else(|| "  no Ctrl+Z on the page".to_owned())?;
    undo.activate(gtk::ShortcutActionFlags::empty(), &body, None);
    wait_for_model(model)?;
    ensure(
        list_value(model, keys::MODULES_CENTER)? == strings(&["sway/window"]),
        "  Ctrl+Z didn't bring the window title back to the center",
    )?;
    settle(&window)?;
    // The menu moves an item to another lane.
    let row = rows_of(&lane[1])
        .into_iter()
        .next()
        .ok_or_else(|| "  the center lane is empty".to_owned())?;
    let menu = all::<gtk::MenuButton>(row.upcast_ref())
        .into_iter()
        .next()
        .ok_or_else(|| "  a row has no menu".to_owned())?;
    let popover = menu
        .popover()
        .ok_or_else(|| "  the menu has no popover".to_owned())?;
    button_with(popover.upcast_ref(), "Move to Start")?.emit_clicked();
    wait_for_model(model)?;
    ensure(
        list_value(model, keys::MODULES_LEFT)?
            .last()
            .map(String::as_str)
            == Some("sway/window"),
        "  the menu didn't move the window title to the start",
    )?;
    settle(&window)?;
    // A drop puts an item where it lands; the center lane is empty, so at its end.
    let drop = lane_box(&lane[1])?
        .observe_controllers()
        .into_iter()
        .filter_map(Result::ok)
        .find_map(|controller| controller.downcast::<gtk::DropTarget>().ok())
        .ok_or_else(|| "  the center lane takes no drops".to_owned())?;
    let left = list_value(model, keys::MODULES_LEFT)?;
    // The signal takes the dropped value as a boxed GValue.
    let payload =
        gtk::glib::value::BoxedValue(Dragged(format!("0\n{}", left.len() - 1)).to_value());
    let dropped: bool = drop.emit_by_name("drop", &[&payload, &10.0f64, &60.0f64]);
    ensure(dropped, "  the drop wasn't taken")?;
    wait_for_model(model)?;
    ensure(
        list_value(model, keys::MODULES_CENTER)? == strings(&["sway/window"]),
        "  the drop didn't put the window title in the center",
    )?;
    settle(&window)?;
    // Delete removes an item, and the note's Undo brings it back.
    let last = rows_of(&lane[2])
        .pop()
        .ok_or_else(|| "  the right lane has no rows".to_owned())?;
    let removed = last.widget_name().to_string();
    press(&last, Key::Delete, ModifierType::empty())?;
    wait_for_model(model)?;
    ensure(
        !list_value(model, keys::MODULES_RIGHT)?.contains(&removed),
        &format!("  Delete left {removed}"),
    )?;
    let note = open_note(&content).ok_or_else(|| "  no note after the removal".to_owned())?;
    ensure(
        all_texts(note.upcast_ref())
            .iter()
            .any(|text| text.starts_with("Removed ")),
        "  the note doesn't say what was removed",
    )?;
    button_with(note.upcast_ref(), "Undo")?.emit_clicked();
    wait_for_model(model)?;
    ensure(
        list_value(model, keys::MODULES_RIGHT)?.last() == Some(&removed),
        "  Undo didn't bring the item back",
    )?;
    settle(&window)?;
    check_picker(&fixture, &window)?;
    check_item_dialog(&fixture, &window)?;
    check_command(&fixture, &window)?;
    check_presets(&fixture, &window)?;
    check_switch(&fixture, &window)?;
    window.destroy();
    Ok(())
}

/// _Add Item…_ in the center opens the picker; its search finds the keyboard layout, Enter
/// adds the first match.
fn check_picker(fixture: &Fixture, window: &Window) -> Outcome {
    use sway_things_core::registry::bar as keys;
    let lane = lanes(window)?;
    button_with(&lane_box(&lane[1])?, "Add Item…")?.emit_clicked();
    let picker = window_titled("Add an Item to the Center")?;
    let search = all::<gtk::SearchEntry>(picker.upcast_ref())
        .into_iter()
        .next()
        .ok_or_else(|| "  the picker has no search".to_owned())?;
    let rows = all::<gtk::ListBoxRow>(picker.upcast_ref());
    ensure(
        rows.len() > 20,
        &format!("  the picker offers {} items", rows.len()),
    )?;
    search.set_text("keyboard layout");
    let shown = |rows: &[gtk::ListBoxRow]| rows.iter().filter(|row| row.is_visible()).count();
    run_until(Duration::from_secs(2), || shown(&rows) < 4);
    ensure(
        shown(&rows) >= 1 && shown(&rows) < 4,
        &format!("  the search shows {} items", shown(&rows)),
    )?;
    search.emit_by_name::<()>("activate", &[]);
    wait_for_model(&fixture.model)?;
    let center = list_value(&fixture.model, keys::MODULES_CENTER)?;
    ensure(
        center.iter().any(|name| name.starts_with("sway/language")),
        &format!("  the picker added nothing to the center: {center:?}"),
    )?;
    ensure(!picker.is_visible(), "  the picker stays open")?;
    settle(window)
}

/// The clock's settings: a format picked from the examples; seconds update every second.
fn check_item_dialog(fixture: &Fixture, window: &Window) -> Outcome {
    let lane = lanes(window)?;
    let clock = rows_of(&lane[2])
        .into_iter()
        .find(|row| row.widget_name() == "clock")
        .ok_or_else(|| "  no clock on the right".to_owned())?;
    lane[2].emit_by_name::<()>("row-activated", &[&clock]);
    let dialog = window_titled("Clock")?;
    let formats = all::<gtk::CheckButton>(dialog.upcast_ref());
    ensure(
        formats.len() >= 6,
        &format!("  {} clock formats", formats.len()),
    )?;
    ensure(formats[0].is_active(), "  waybar's own format isn't picked")?;
    formats[2].set_active(true);
    button_with(dialog.upcast_ref(), "Save")?.emit_clicked();
    wait_for_model(&fixture.model)?;
    let definition = fixture
        .model
        .bar()
        .modules()
        .and_then(Result::ok)
        .and_then(|modules| modules.definition("clock"))
        .unwrap_or_default();
    ensure(
        definition.get("format") == Some(&serde_json::json!("{:%H:%M:%S}"))
            && definition.get("interval") == Some(&serde_json::json!(1))
            && definition.contains_key("tooltip-format"),
        &format!("  the clock stores {definition:?}"),
    )?;
    settle(window)
}

/// A command of the user's: its program and arguments, JSON output, a test run without a shell,
/// and the quoted `exec` it stores.
fn check_command(fixture: &Fixture, window: &Window) -> Outcome {
    use sway_things_core::registry::bar as keys;
    let lane = lanes(window)?;
    button_with(&lane_box(&lane[2])?, "Add Item…")?.emit_clicked();
    let picker = window_titled("Add an Item to the End")?;
    let search = all::<gtk::SearchEntry>(picker.upcast_ref())
        .into_iter()
        .next()
        .ok_or_else(|| "  the picker has no search".to_owned())?;
    search.set_text("your own command");
    let rows = all::<gtk::ListBoxRow>(picker.upcast_ref());
    run_until(Duration::from_secs(2), || {
        rows.iter().filter(|row| row.is_visible()).count() == 1
    });
    search.emit_by_name::<()>("activate", &[]);
    let dialog = window_titled("Your Own Command")?;
    let entries = all::<gtk::Entry>(dialog.upcast_ref());
    let by_placeholder = |placeholder: &str| {
        entries
            .iter()
            .find(|entry| entry.placeholder_text().as_deref() == Some(placeholder))
            .cloned()
            .ok_or_else(|| format!("  no field \"{placeholder}\""))
    };
    by_placeholder("updates")?.set_text("hello");
    by_placeholder("A program or the path of a script")?.set_text("printf");
    let arguments = all::<gtk::TextView>(dialog.upcast_ref())
        .into_iter()
        .next()
        .ok_or_else(|| "  no field for the arguments".to_owned())?;
    arguments
        .buffer()
        .set_text("{\"text\": \"hi $USER\", \"class\": \"ok\"}\\n");
    let output = all::<gtk::DropDown>(dialog.upcast_ref())
        .into_iter()
        .find(|dropdown| {
            dropdown
                .model()
                .and_downcast::<gtk::StringList>()
                .and_then(|list| list.string(0))
                .as_deref()
                == Some("Plain text")
        })
        .ok_or_else(|| "  no choice of the output".to_owned())?;
    output.set_selected(1);
    button_with(dialog.upcast_ref(), "Test")?.emit_clicked();
    let result = all::<sway_things_ui::Code>(dialog.upcast_ref())
        .into_iter()
        .next()
        .ok_or_else(|| "  no result of the test".to_owned())?;
    run_until(Duration::from_secs(10), || {
        result.text().contains("Exit code")
    });
    let shown = result.text();
    ensure(
        shown.contains("Exit code 0") && shown.contains("text = hi $USER"),
        &format!("  the test says {shown:?}"),
    )?;
    shoot(&dialog, "bar-command")?;
    button_with(dialog.upcast_ref(), "Add")?.emit_clicked();
    wait_for_model(&fixture.model)?;
    let definition = fixture
        .model
        .bar()
        .modules()
        .and_then(Result::ok)
        .and_then(|modules| modules.definition("custom/hello"))
        .unwrap_or_default();
    ensure(
        definition.get("exec")
            == Some(&serde_json::json!(
                "printf '{\"text\": \"hi $USER\", \"class\": \"ok\"}\\n'"
            ))
            && definition.get("return-type") == Some(&serde_json::json!("json"))
            && definition.get("interval") == Some(&serde_json::json!(10)),
        &format!("  the command stores {definition:?}"),
    )?;
    ensure(
        list_value(&fixture.model, keys::MODULES_RIGHT)?.contains(&"custom/hello".to_owned()),
        "  the command isn't on the right",
    )?;
    settle(window)
}

/// A look's card sets the style and leaves the items; _Undo_ takes it back.
fn check_presets(fixture: &Fixture, window: &Window) -> Outcome {
    use sway_things_core::registry::bar as keys;
    let model = &fixture.model;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let before = list_value(model, keys::MODULES_RIGHT)?;
    let card = all::<gtk::Button>(&content)
        .into_iter()
        .find(|button| {
            button.has_css_class("st-bar-preset")
                && all_texts(button.upcast_ref())
                    .iter()
                    .any(|text| text == "Floating islands")
        })
        .ok_or_else(|| "  no card Floating islands".to_owned())?;
    card.emit_clicked();
    wait_for_model(model)?;
    ensure(
        value(model, keys::THEME)? == Some(Value::Choice("custom".to_owned()))
            && value(model, keys::SHAPE)? == Some(Value::Choice("pills".to_owned())),
        "  the card didn't set the look",
    )?;
    ensure(
        list_value(model, keys::MODULES_RIGHT)? == before,
        "  the card changed the items",
    )?;
    settle(window)?;
    ensure(
        card.has_css_class("st-current"),
        "  the card isn't marked as in use",
    )?;
    let note = open_note(&content).ok_or_else(|| "  no note after the look".to_owned())?;
    button_with(note.upcast_ref(), "Undo")?.emit_clicked();
    wait_for_model(model)?;
    ensure(
        value(model, keys::THEME)? == Some(Value::Choice("waybar".to_owned())),
        "  Undo didn't take the look back",
    )?;
    settle(window)
}

/// The title of the dialog that sets up a bar.
const SET_UP: &str = "Set Up a Bar";

/// The radio button of the choice called `title` in `dialog`.
fn radio(dialog: &gtk::Window, title: &str) -> Result<gtk::CheckButton, String> {
    all::<gtk::Box>(dialog.upcast_ref())
        .into_iter()
        .filter(|line| line.has_css_class("st-bar-choice"))
        .find(|line| all_texts(line.upcast_ref()).first().map(String::as_str) == Some(title))
        .and_then(|line| line.first_child().and_downcast())
        .ok_or_else(|| format!("  no choice {title}"))
}

/// Picks the choice called `title` in `dialog`.
fn choose(dialog: &gtk::Window, title: &str) -> Outcome {
    radio(dialog, title)?.set_active(true);
    Ok(())
}

/// _Change…_ switches to swaybar after saying what it can't show; the lanes stay, greyed.
fn check_switch(fixture: &Fixture, window: &Window) -> Outcome {
    use sway_things_core::registry::bar as keys;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    button_with(&content, "Change…")?.emit_clicked();
    let dialog = window_titled(SET_UP)?;
    // The bar as it is now changes nothing.
    button_with(dialog.upcast_ref(), "Keep")?;
    ensure(
        all_text(dialog.upcast_ref()).contains("This bar is set up now"),
        "  the dialog doesn't start with the bar set up now",
    )?;
    choose(&dialog, "Your own bar")?;
    button_with(dialog.upcast_ref(), "Use My Own Bar")?;
    choose(&dialog, "swaybar")?;
    ensure(
        !radio(&dialog, "A new bar")?.is_mapped(),
        "  swaybar offers what Waybar starts with",
    )?;
    let said = all_texts(dialog.upcast_ref()).join("\n");
    ensure(
        said.contains("Not shown by swaybar") && said.contains("stay saved"),
        &format!("  the dialog says {said:?}"),
    )?;
    shoot(&dialog, "bar-switch")?;
    button_with(dialog.upcast_ref(), "Use swaybar")?.emit_clicked();
    wait_for_model(&fixture.model)?;
    ensure(
        value(&fixture.model, keys::BACKEND)? == Some(Value::Choice("swaybar".to_owned())),
        "  the program didn't change",
    )?;
    settle(window)?;
    let lane = lanes(window)?;
    ensure(
        !lane[0].is_sensitive() && !rows_of(&lane[0]).is_empty(),
        "  the lanes aren't kept, greyed, with swaybar",
    )
}

/// With `bar { swaybar_command waybar }` in the user's sway config, the details point at
/// _Change…_, which needs no edit. With `exec_always waybar`, which can't be taken over,
/// they say how the user changes that file themselves (Sway Things never writes it): a command
/// for a terminal that keeps a copy and comments the line out, the one that takes it back, or the
/// file opened at the line; then a reload of sway. _Reload waybar_ can't be used while no
/// waybar of Sway Things runs, and says why. Once the line is gone, Sway Things starts waybar
/// itself.
fn check_handover(scheme: &str) -> Outcome {
    let block = "set $mod Mod4\nbar {\n    swaybar_command waybar\n    position top\n}\n";
    let fixture = fixture(
        SWAY,
        "version = 1\n\n[bar]\nbackend = \"waybar\"\n",
        block,
        true,
    )?;
    // Which bar block a line is in is read from the file itself.
    let on_disk = |text: &str| -> Outcome {
        if let Some(parent) = fixture.main.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        std::fs::write(&fixture.main, format!("{text}{}", fixture.include_line()))
            .map_err(|error| error.to_string())
    };
    on_disk(block)?;
    let window = open(&fixture, Page::Bar)?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let details = all::<sway_things_ui::Folding>(&content)
        .into_iter()
        .find(|folding| folding.has_css_class("st-bar-details"))
        .ok_or_else(|| "  no details".to_owned())?;
    ensure(details.is_open(), "  the details didn't open")?;
    let said = all_texts(details.upcast_ref()).join("\n");
    ensure(
        said.contains("“Change…” above")
            && !said.contains("Remove that whole bar")
            && !said.contains("starts swaybar too"),
        &format!("  with a bar block the details say {said:?}"),
    )?;
    ensure(
        button_with(&content, "Change…")?.has_css_class("suggested-action"),
        "  setting the bar up again isn't suggested",
    )?;
    // A line that can't be taken over: the steps in the file.
    let exec = "set $mod Mod4\nexec_always waybar\n";
    on_disk(exec)?;
    fixture.model.set_status(fixture.status(exec, true));
    settle(&window)?;
    let said = all_texts(details.upcast_ref()).join("\n");
    for step in [
        "Sway Things never changes your files",
        "1.\nRun this in a terminal.",
        ".bak-sway-things",
        "sed -i '2s/^/# /'",
        "To take it back later",
        "sed -i '2s/^# //'",
        "2.\nOr open the file and put # in front of line 2 yourself.",
        "3.\nReload sway",
        "Nothing to reload",
    ] {
        ensure(
            said.contains(step),
            &format!("  {step:?} isn't in {said:?}"),
        )?;
    }
    let reload = button_with(details.upcast_ref(), "Reload waybar")?;
    ensure(
        !reload.is_sensitive(),
        "  Reload waybar can be used without a waybar of Sway Things",
    )?;
    button_with(details.upcast_ref(), "Open in Editor")?;
    button_with(details.upcast_ref(), "Reload Sway")?;
    scroll_to(&window, &details)?;
    shoot(window.upcast_ref(), &format!("bar-handover-steps-{scheme}"))?;
    // The user removes the line; the watch of their config tells the model.
    on_disk("set $mod Mod4\n")?;
    fixture
        .model
        .set_status(fixture.status("set $mod Mod4\n", true));
    settle(&window)?;
    let said = all_texts(details.upcast_ref()).join("\n");
    ensure(
        said.contains("Sway Things starts waybar with its own config when sway starts")
            && !said.contains("Run this in a terminal"),
        &format!("  without the line the details say {said:?}"),
    )?;
    shoot(
        window.upcast_ref(),
        &format!("bar-handover-removed-{scheme}"),
    )
}

/// Screenshots of the page's parts in `scheme`, each checked for contrast. On SwayFX, so the
/// looks include Glass.
fn shoot_bar(scheme: &str) -> Outcome {
    let fixture = fixture(
        SWAYFX,
        "version = 1\n\n[bar]\nbackend = \"waybar\"\n",
        USERS,
        true,
    )?;
    let window = open(&fixture, Page::Bar)?;
    shoot(window.upcast_ref(), &format!("bar-top-{scheme}"))?;
    let lane = lanes(&window)?;
    scroll_to(&window, &lane[0])?;
    shoot(window.upcast_ref(), &format!("bar-lanes-{scheme}"))?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let presets = all::<gtk::Box>(&content)
        .into_iter()
        .find(|widget| widget.has_css_class("st-bar-presets"))
        .ok_or_else(|| "  no looks".to_owned())?;
    scroll_to(&window, &presets)?;
    shoot(window.upcast_ref(), &format!("bar-presets-{scheme}"))?;
    button_with(&lane_box(&lane[1])?, "Add Item…")?.emit_clicked();
    let picker = window_titled("Add an Item to the Center")?;
    shoot(&picker, &format!("bar-picker-{scheme}"))?;
    picker.close();
    let clock = rows_of(&lane[2])
        .into_iter()
        .find(|row| row.widget_name() == "clock")
        .ok_or_else(|| "  no clock on the right".to_owned())?;
    lane[2].emit_by_name::<()>("row-activated", &[&clock]);
    let dialog = window_titled("Clock")?;
    shoot(&dialog, &format!("bar-clock-{scheme}"))?;
    dialog.close();
    button_with(&content, "Change…")?.emit_clicked();
    let program = window_titled(SET_UP)?;
    shoot(&program, &format!("bar-program-{scheme}"))?;
    program.close();
    window.destroy();
    Ok(())
}

/// The widget named `name` in `widget` and below it.
fn named(widget: &gtk::Widget, name: &str) -> Result<gtk::Widget, String> {
    all::<gtk::Widget>(widget)
        .into_iter()
        .find(|widget| widget.widget_name() == name)
        .ok_or_else(|| format!("  no widget #{name} in the preview"))
}

/// The children of `widget`.
fn children(widget: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut children = Vec::new();
    let mut child = widget.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        children.push(widget);
    }
    children
}

/// Whether `widget`'s text color is `rgb(red, green, blue)`.
fn colored(widget: &gtk::Widget, [red, green, blue]: [u8; 3]) -> bool {
    let color = widget.color();
    let near = |channel: f32, wanted: u8| (channel * 255.0 - f32::from(wanted)).abs() < 1.0;
    near(color.red(), red) && near(color.green(), green) && near(color.blue(), blue)
}

/// The preview of waybar: waybar's widgets with its names and classes, a drawer as its first
/// member and a group as all of them, a command of the user's as its format without running it,
/// drawn with the user's own stylesheet, which reaches nothing else of the app; what can't be
/// parsed or would be fetched is left out.
#[expect(clippy::too_many_lines, reason = "one picture, checked part by part")]
fn check_bar_preview() -> Outcome {
    let dir = tempfile::tempdir().map_err(|error| error.to_string())?;
    let extra = dir.path().join("style.css");
    std::fs::write(
        &extra,
        "@define-color accent #b162d5;\n\
         @import url(\"https://example.com/remote.css\");\n\
         window#waybar { background: transparent; }\n\
         label { color: rgb(10, 20, 30); }\n\
         #workspaces button.focused { background: @accent; }\n\
         #clock { color: rgb(1, 2, 3); -gtk-icon-effect: dim; }\n\
         #custom-media { background-image: url(\"https://example.com/a.png\"); \
         color: rgb(7, 8, 9); }\n\
         #cpu { color: nonsense(; }\n\
         this is { not css\n",
    )
    .map_err(|error| error.to_string())?;
    let stored = format!(
        "version = 1\n\n[bar]\nbackend = \"waybar\"\nmodules_left = [\"sway/workspaces\"]\n\
         modules_center = [\"group/time\"]\nmodules_right = [\"group/info\", \"custom/media\"]\n\n\
         [bar.style]\ntheme = \"plain\"\nextra_css = {:?}\n",
        extra.to_string_lossy()
    );
    let fixture = fixture(SWAY, &stored, USERS, true)?;
    let model = &fixture.model;
    let mut modules = sway_things_core::bar::Modules::default();
    for (name, definition) in [
        (
            "group/time",
            serde_json::json!({"modules": ["clock", "custom/pomodoro"]}),
        ),
        (
            "group/info",
            serde_json::json!({"drawer": {}, "modules": ["cpu", "memory"]}),
        ),
        (
            "custom/media",
            serde_json::json!({"exec": "touch /nonexistent/ran", "format": "♪ {}"}),
        ),
    ] {
        if let Some(definition) = definition.as_object() {
            modules.set(name, definition.clone());
        }
    }
    model.bar().set_modules(modules);
    wait_for_model(model)?;
    let window = open(&fixture, Page::Bar)?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let bar = all::<gtk::Box>(&content)
        .into_iter()
        .find(|widget| {
            widget
                .css_classes()
                .iter()
                .any(|class| class.starts_with("st-wb-"))
        })
        .ok_or_else(|| "  no waybar window in the preview".to_owned())?;
    let bar: &gtk::Widget = bar.upcast_ref();
    ensure(
        bar.has_css_class("top"),
        "  the bar has no class for its position",
    )?;
    // The lanes, each module in a `widget`.
    for lane in ["modules-left", "modules-center", "modules-right"] {
        let found = all::<gtk::Box>(bar)
            .into_iter()
            .any(|widget| widget.has_css_class(lane));
        ensure(found, &format!("  no .{lane}"))?;
    }
    let workspaces = named(bar, "workspaces")?;
    ensure(
        workspaces
            .parent()
            .is_some_and(|parent| parent.css_name() == "widget"),
        "  the workspaces aren't in a `widget`",
    )?;
    let buttons = all::<gtk::Button>(&workspaces);
    ensure(
        buttons.len() == 3
            && buttons[0].has_css_class("focused")
            && !buttons[1].has_css_class("focused"),
        "  the workspaces aren't three buttons with the first focused",
    )?;
    // A group shows its members; a drawer only its first.
    let time = children(&named(bar, "time")?);
    let names: Vec<String> = time
        .iter()
        .flat_map(children)
        .map(|widget| widget.widget_name().to_string())
        .collect();
    ensure(
        names == strings(&["clock", "custom-pomodoro"]),
        &format!("  the group shows {names:?}"),
    )?;
    // A drawer: its first member, then the others in a closed revealer with the drawer's class.
    let info = children(&named(bar, "info")?);
    let names: Vec<String> = info
        .iter()
        .filter(|widget| widget.css_name() == "widget")
        .flat_map(children)
        .map(|widget| widget.widget_name().to_string())
        .collect();
    ensure(
        names == strings(&["cpu"]),
        &format!("  the drawer shows {names:?}"),
    )?;
    let drawer = info
        .iter()
        .find_map(|widget| widget.clone().downcast::<gtk::Revealer>().ok())
        .ok_or_else(|| "  the drawer has no revealer".to_owned())?;
    let hidden: Vec<gtk::Widget> = all::<gtk::Widget>(drawer.upcast_ref())
        .into_iter()
        .filter(|widget| widget.css_name() == "widget")
        .collect();
    ensure(
        !drawer.reveals_child()
            && drawer.has_css_class("drawer")
            && hidden.len() == 1
            && hidden[0].has_css_class("drawer-child")
            && named(&hidden[0], "memory").is_ok(),
        "  the drawer's other members aren't in a closed revealer as drawer children",
    )?;
    // A command of the user's shows its format with its name, and never ran.
    let media = named(bar, "custom-media")?
        .downcast::<gtk::Label>()
        .map_err(|_| "  the command isn't a label".to_owned())?;
    ensure(
        media.text() == "♪ media",
        &format!("  the command shows {:?}", media.text()),
    )?;
    ensure(!Path::new("/nonexistent/ran").exists(), "  the command ran")?;
    // The user's stylesheet draws the preview, rule by rule, and nothing else.
    settle(&window)?;
    ensure(
        colored(&named(bar, "clock")?, [1, 2, 3]),
        "  #clock isn't in the color of the user's stylesheet",
    )?;
    ensure(
        colored(media.upcast_ref(), [7, 8, 9]),
        "  a rule with a remote picture lost its other declarations",
    )?;
    ensure(
        colored(&named(bar, "custom-pomodoro")?, [10, 20, 30]),
        "  the user's `label` rule doesn't reach the preview's labels",
    )?;
    // The cards of the looks are pictures of the bar too, with the user's stylesheet.
    let outside = all::<gtk::Label>(&content)
        .into_iter()
        .filter(|label| {
            let mut parent = label.parent();
            while let Some(widget) = parent {
                if widget.has_css_class("st-bar-picture") {
                    return false;
                }
                parent = widget.parent();
            }
            true
        })
        .filter(|label| colored(label.upcast_ref(), [10, 20, 30]))
        .map(|label| label.text().to_string())
        .collect::<Vec<_>>();
    ensure(
        outside.is_empty(),
        &format!("  the user's stylesheet reaches the app: {outside:?}"),
    )?;
    // The caption says that commands don't run here.
    let caption = all::<gtk::Label>(&content)
        .into_iter()
        .map(|label| label.text().to_string())
        .find(|text| text.starts_with("Sample values"))
        .ok_or_else(|| "  no caption".to_owned())?;
    ensure(
        caption.contains("Your scripts don't run here"),
        &format!("  the caption says {caption:?}"),
    )?;
    shoot(window.upcast_ref(), "bar-preview-extra-css")?;
    window.destroy();
    Ok(())
}

/// The labels' texts in `widget` and below it, joined.
fn all_text(widget: &gtk::Widget) -> String {
    all_texts(widget).join("\n")
}

/// The button `label` of the banner that asks whether to keep a new bar.
fn banner_button(window: &Window, label: &str) -> Result<gtk::Button, String> {
    let banner = window.bar_banner();
    ensure(
        banner.open(),
        &format!("  no banner with {label}: {:?}", banner.text()),
    )?;
    button_with(banner.upcast_ref(), label)
}

/// Where the user's sway config starts their own waybar in a `bar` block, _Set Up a Bar…_ takes
/// it over by its ID, and the window's banner asks to keep the new bar, on every page. _Revert_
/// brings back the bar and everything set up before, and so does a waybar that doesn't start,
/// with the reason on the page. _Your own bar_ gives it back later. Screenshots of each state.
#[expect(
    clippy::too_many_lines,
    reason = "one user's way to a new bar and back"
)]
fn check_bar_takeover() -> Outcome {
    use sway_things_core::registry::bar as keys;
    let users = "bar {\n    swaybar_command waybar\n}\n";
    let fixture = fixture(SWAY, "version = 1\n", users, true)?;
    let model = &fixture.model;
    // Hard rule 1: the user's config stays as it is, byte for byte and with its time.
    if let Some(parent) = fixture.main.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(&fixture.main, format!("{users}{}", fixture.include_line()))
        .map_err(|error| error.to_string())?;
    let untouched = || -> Result<(Vec<u8>, std::time::SystemTime), String> {
        let bytes = std::fs::read(&fixture.main).map_err(|error| error.to_string())?;
        let modified = std::fs::metadata(&fixture.main)
            .and_then(|meta| meta.modified())
            .map_err(|error| error.to_string())?;
        Ok((bytes, modified))
    };
    let before = untouched()?;
    let window = open(&fixture, Page::Bar)?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let card = all::<gtk::Box>(&content)
        .into_iter()
        .find(|widget| widget.has_css_class("st-bar-program"))
        .ok_or_else(|| "  no card of the bar program".to_owned())?;
    let card: &gtk::Widget = card.upcast_ref();
    // While none is set up, the page shows the bar a user would start with.
    ensure(
        model.bar().preset() == Some("simple"),
        &format!("  the page shows another bar: {:?}", model.bar().preset()),
    )?;
    shoot(window.upcast_ref(), "bar-takeover-offer")?;
    // One way to set up a bar: one dialog, with the program and what to start with.
    let set_up = |start: &str| -> Result<gtk::Window, String> {
        let button = button_with(card, "Set Up a Bar…")?;
        ensure(
            button.has_css_class("suggested-action"),
            "  setting up a bar isn't suggested",
        )?;
        button.emit_clicked();
        let dialog = window_titled(SET_UP)?;
        ensure(
            radio(&dialog, "Your own bar").is_err(),
            "  the user's own bar is offered while it shows",
        )?;
        choose(&dialog, "Waybar")?;
        choose(&dialog, start)?;
        Ok(dialog)
    };
    let dialog = set_up("A new bar")?;
    let said = all_text(dialog.upcast_ref());
    ensure(
        said.contains("It shows in place of your own bar.")
            && said.contains("If you don't choose “Keep” within 15 seconds, your own bar comes"),
        &format!("  the dialog says {said:?}"),
    )?;
    shoot(&dialog, "bar-set-up")?;
    let use_waybar = button_with(dialog.upcast_ref(), "Use Waybar")?;
    if !sway_things_core::bar::process::installed() {
        // Without waybar, nothing to switch to.
        ensure(
            !use_waybar.is_sensitive() && said.contains("Not installed"),
            &format!("  without waybar the button works or the dialog says {said:?}"),
        )?;
        dialog.close();
        window.destroy();
        return Ok(());
    }
    // An item list of an earlier bar, which reverting has to bring back.
    let earlier = strings(&["clock"]);
    model.set(keys::MODULES_LEFT, None, Value::List(earlier.clone()));
    wait_for_model(model)?;
    use_waybar.emit_clicked();
    let taken = run_until(Duration::from_secs(5), || model.bar().trial().is_some());
    ensure(taken, "  the new bar doesn't wait to be kept")?;
    wait_for_model(model)?;
    ensure(
        value(model, keys::BACKEND)? == Some(Value::Choice("waybar".to_owned()))
            && list_value(model, keys::TAKE_OVER)? == strings(&["bar-0"])
            && list_value(model, keys::MODULES_CENTER)? == strings(&["clock"])
            && list_value(model, keys::MODULES_RIGHT)?
                == strings(&["group/controls", "group/session"]),
        "  the new bar didn't take bar-0 over",
    )?;
    // Until Sway Things' waybar runs, it can't be kept yet, only reverted. On every page.
    window.show_page(Page::Sound);
    settle(&window)?;
    ensure(
        window.bar_banner().text() == "Starting the new bar…"
            && !banner_button(&window, "Keep")?.is_sensitive()
            && !button_with(card, "Change…").is_ok_and(|button| button.is_sensitive()),
        &format!("  the banner says {:?}", window.bar_banner().text()),
    )?;
    // Nothing of the bar changes meanwhile, and nothing else offers to undo itself.
    ensure(
        !card.is_sensitive() && model.asks_to_keep(),
        "  the page of the bar can be changed while the new bar waits",
    )?;
    shoot(window.upcast_ref(), "bar-takeover-trial")?;
    banner_button(&window, "Revert")?.emit_clicked();
    wait_for_model(model)?;
    settle(&window)?;
    ensure(
        value(model, keys::BACKEND)? == Some(Value::Choice("none".to_owned()))
            && list_value(model, keys::TAKE_OVER)?.is_empty()
            && list_value(model, keys::MODULES_LEFT)? == earlier
            && !window.bar_banner().open(),
        "  Revert didn't give the bar back as it was",
    )?;
    // The stand-in runs no waybar: it goes back by itself and says why.
    window.show_page(Page::Bar);
    settle(&window)?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    ensure(
        card.is_sensitive() && !model.asks_to_keep(),
        "  the page of the bar stays greyed out after Revert",
    )?;
    let dialog = set_up("The bar set up here")?;
    button_with(dialog.upcast_ref(), "Use Waybar")?.emit_clicked();
    let said = run_until(Duration::from_secs(15), || {
        all_text(&content).contains("Sway Things' Waybar didn't start")
    });
    wait_for_model(model)?;
    ensure(
        said && list_value(model, keys::TAKE_OVER)?.is_empty(),
        &format!("  without a waybar: {:?}", all_text(card)),
    )?;
    shoot(window.upcast_ref(), "bar-takeover-failed")?;
    // While it shows in place of theirs, theirs is a choice of the dialog.
    model.set(keys::TAKE_OVER, None, Value::List(strings(&["bar-0"])));
    model.set(keys::BACKEND, None, Value::Choice("waybar".to_owned()));
    wait_for_model(model)?;
    settle(&window)?;
    button_with(card, "Change…")?.emit_clicked();
    let dialog = window_titled(SET_UP)?;
    choose(&dialog, "Your own bar")?;
    shoot(&dialog, "bar-takeover-back")?;
    button_with(dialog.upcast_ref(), "Use My Own Bar")?.emit_clicked();
    wait_for_model(model)?;
    settle(&window)?;
    ensure(
        list_value(model, keys::TAKE_OVER)?.is_empty()
            && value(model, keys::BACKEND)? == Some(Value::Choice("none".to_owned()))
            && !window.bar_banner().open(),
        "  the user's own bar isn't back",
    )?;
    ensure(
        untouched()? == before,
        "  the user's sway config changed while their bar was taken over and given back",
    )?;
    window.destroy();
    Ok(())
}

/// The preview of a vertical bar stands at its edge, stacks short texts, turns long ones, and is
/// narrow.
fn check_bar_sides() -> Outcome {
    for side in ["left", "right"] {
        let stored = format!(
            "version = 1\n\n[bar]\nbackend = \"waybar\"\nposition = \"{side}\"\n\
             modules_left = [\"sway/workspaces\", \"sway/window\"]\nmodules_center = [\"clock\"]\n\
             modules_right = [\"group/controls\", \"custom/song\"]\n\n\
             [bar.style]\ntheme = \"custom\"\npadding = 10\n"
        );
        let fixture = fixture(SWAY, &stored, USERS, true)?;
        let model = &fixture.model;
        let mut modules = sway_things_core::bar::Modules::default();
        for (name, definition) in [
            (
                "group/controls",
                serde_json::json!({"modules": ["pulseaudio", "memory"]}),
            ),
            (
                "pulseaudio",
                serde_json::json!({"format": "{icon} {volume}%", "format-icons": ["V"]}),
            ),
            (
                "custom/song",
                serde_json::json!({"exec": "true", "format": "S {}"}),
            ),
        ] {
            if let Some(definition) = definition.as_object() {
                modules.set(name, definition.clone());
            }
        }
        model.bar().set_modules(modules);
        wait_for_model(model)?;
        let window = open(&fixture, Page::Bar)?;
        settle(&window)?;
        let content = window
            .content()
            .ok_or_else(|| "  no content pane".to_owned())?;
        let bar = all::<gtk::Box>(&content)
            .into_iter()
            .find(|widget| {
                widget.has_css_class(side)
                    && widget
                        .css_classes()
                        .iter()
                        .any(|class| class.starts_with("st-wb-"))
            })
            .ok_or_else(|| "  no waybar window in the preview".to_owned())?;
        let bar: &gtk::Widget = bar.upcast_ref();
        let texts = all_texts(bar);
        ensure(
            texts.iter().any(|text| text == "V\n64%"),
            &format!("  the volume isn't stacked: {texts:?}"),
        )?;
        ensure(
            bar.width() < 80 && bar.height() >= 240,
            &format!("  the bar is {} by {} px", bar.width(), bar.height()),
        )?;
        for id in ["window", "custom-song"] {
            let text = named(bar, id)?;
            ensure(
                text.width() > 0 && text.height() > text.width(),
                &format!(
                    "  #{id} isn't turned: {} by {}",
                    text.width(),
                    text.height()
                ),
            )?;
        }
        let page = page_view(&window).ok_or_else(|| "  no page".to_owned())?;
        let bounds = bar
            .compute_bounds(&page)
            .ok_or_else(|| "  the bar has no place".to_owned())?;
        #[expect(clippy::cast_precision_loss, reason = "the width of a window")]
        let middle = page.width() as f32 / 2.0;
        ensure(
            (bounds.x() > middle) == (side == "right"),
            &format!("  the bar at the {side} is at {}", bounds.x()),
        )?;
        shoot(window.upcast_ref(), &format!("bar-{side}"))?;
        window.destroy();
    }
    Ok(())
}

/// The basic rows offer what an item shows with the icon it has, the format in use picked: none
/// of a new bar's is called the user's own.
fn check_bar_choices() -> Outcome {
    let stored = "version = 1\n\n[bar]\nbackend = \"waybar\"\nmodules_left = []\n\
                  modules_center = []\nmodules_right = [\"network\", \"pulseaudio\"]\n";
    let fixture = fixture(SWAY, stored, USERS, true)?;
    let model = &fixture.model;
    let mut modules = sway_things_core::bar::Modules::default();
    for (name, definition) in [
        ("network", serde_json::json!({"format-wifi": "\u{f1eb}"})),
        (
            "pulseaudio",
            serde_json::json!({"format": "{icon} {volume}%",
                "format-icons": {"default": ["\u{f026}", "\u{f027}", "\u{f028}"]}}),
        ),
    ] {
        if let Some(definition) = definition.as_object() {
            modules.set(name, definition.clone());
        }
    }
    model.bar().set_modules(modules);
    wait_for_model(model)?;
    let window = open(&fixture, Page::Bar)?;
    settle(&window)?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    for (id, title, shown) in [
        ("network", "Network", "\u{f1eb}"),
        ("pulseaudio", "Volume (PulseAudio)", "\u{f027} 64%"),
    ] {
        let item = all::<gtk::Box>(&content)
            .into_iter()
            .find(|item| item.css_name() == "widget" && named(item.upcast_ref(), id).is_ok())
            .ok_or_else(|| format!("  no {id} in the preview"))?;
        let click = controller_of::<gtk::GestureClick>(item.upcast_ref())?;
        click.emit_by_name::<()>("released", &[&1_i32, &1.0_f64, &1.0_f64]);
        let dialog = window_titled(title)?;
        let picked = all::<gtk::DropDown>(dialog.upcast_ref())
            .into_iter()
            .next()
            .and_then(|dropdown| dropdown.selected_item())
            .and_downcast::<gtk::StringObject>()
            .map(|text| text.string());
        ensure(
            picked.as_deref() == Some(shown),
            &format!("  {id} is offered as {picked:?}"),
        )?;
        shoot(&dialog, &format!("bar-item-{id}"))?;
        dialog.close();
        settle(&window)?;
    }
    window.destroy();
    Ok(())
}

/// The preview draws the items of a group with the icons of their definitions, and a click on
/// one opens its settings, not those of the group; between them it opens those of the group.
fn check_bar_clicks() -> Outcome {
    let stored = "version = 1\n\n[bar]\nbackend = \"waybar\"\nmodules_left = []\n\
                  modules_center = []\nmodules_right = [\"group/controls\"]\n\n\
                  [bar.style]\ntheme = \"custom\"\npadding = 10\n";
    let fixture = fixture(SWAY, stored, USERS, true)?;
    let model = &fixture.model;
    let mut modules = sway_things_core::bar::Modules::default();
    for (name, definition) in [
        (
            "group/controls",
            serde_json::json!({"modules": ["pulseaudio", "memory"]}),
        ),
        (
            "pulseaudio",
            serde_json::json!({"format": "{icon} {volume}%",
                "format-icons": {"default": ["low", "middle", "high"]}}),
        ),
        ("memory", serde_json::json!({"format": "{percentage}%"})),
    ] {
        if let Some(definition) = definition.as_object() {
            modules.set(name, definition.clone());
        }
    }
    model.bar().set_modules(modules);
    wait_for_model(model)?;
    let window = open(&fixture, Page::Bar)?;
    settle(&window)?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let items = || -> Vec<gtk::Box> {
        all::<gtk::Box>(&content)
            .into_iter()
            .filter(|item| item.css_name() == "widget" && item.has_tooltip())
            .collect()
    };
    let showing = |text: &str| {
        items()
            .into_iter()
            .rfind(|item| {
                all_texts(item.upcast_ref())
                    .iter()
                    .any(|shown| shown == text)
            })
            .ok_or_else(|| format!("  no item shows {text:?}: {:?}", all_text(&content)))
    };
    let group = items()
        .into_iter()
        .next()
        .ok_or_else(|| "  no item in the preview".to_owned())?;
    let click = group
        .observe_controllers()
        .into_iter()
        .filter_map(Result::ok)
        .find_map(|controller| controller.downcast::<gtk::GestureClick>().ok())
        .ok_or_else(|| "  the group takes no click".to_owned())?;
    for (text, title) in [("middle 64%", "Volume (PulseAudio)"), ("38%", "Memory")] {
        let item = showing(text)?;
        ensure(
            item.is_focusable() && !group.is_focusable(),
            "  the keyboard reaches the group instead of its items",
        )?;
        #[expect(clippy::cast_precision_loss, reason = "a few hundred pixels")]
        let middle =
            gtk::graphene::Point::new(item.width() as f32 / 2.0, item.height() as f32 / 2.0);
        let at = item
            .compute_point(&group, &middle)
            .ok_or_else(|| format!("  {text} isn't in the group"))?;
        click.emit_by_name::<()>(
            "released",
            &[&1_i32, &f64::from(at.x()), &f64::from(at.y())],
        );
        window_titled(title)?.close();
        settle(&window)?;
    }
    click.emit_by_name::<()>("released", &[&1_i32, &-1.0_f64, &-1.0_f64]);
    window_titled("Controls")?.close();
    settle(&window)?;
    window.destroy();
    Ok(())
}

/// Ends the process it holds.
struct Ends(std::process::Child);

impl Drop for Ends {
    fn drop(&mut self) {
        // It may have ended before.
        drop(self.0.kill());
        drop(self.0.wait());
    }
}

/// Once Sway Things' waybar runs, the window's banner counts down and _Keep_ works. If it ends
/// before, the bar before comes back and the page says why; once kept, nothing goes back.
fn check_bar_kept() -> Outcome {
    use std::os::unix::process::CommandExt as _;
    use sway_things_core::registry::bar as keys;
    use sway_things_gui::model::BarChange;
    let users = "bar {\n    swaybar_command waybar\n}\n";
    let fixture = fixture(SWAY, "version = 1\n", users, true)?;
    let model = &fixture.model;
    if let Some(parent) = fixture.main.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(&fixture.main, format!("{users}{}", fixture.include_line()))
        .map_err(|error| error.to_string())?;
    let window = open(&fixture, Page::Bar)?;
    let config = model
        .bar()
        .waybar_files()
        .ok_or_else(|| "  no files for waybar".to_owned())?
        .config();
    // A process called waybar with our config that waits for its input: a shell, which leaves the
    // arguments after its command to it.
    let waybar = || {
        std::process::Command::new("sh")
            .arg0("waybar")
            .args(["-c", "read -r line", "waybar", "-c"])
            .arg(&config)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .map(Ends)
            .map_err(|error| format!("  no stand-in for waybar: {error}"))
    };
    let try_out = || -> Outcome {
        let to = |bars: &[&str], program: &str| BarChange {
            values: vec![
                (keys::TAKE_OVER, Some(Value::List(strings(bars)))),
                (keys::BACKEND, Some(Value::Choice(program.to_owned()))),
            ],
            modules: None,
        };
        model
            .bar()
            .try_out(to(&["bar-0"], "waybar"), to(&[], "none"));
        let asks = run_until(Duration::from_secs(5), || {
            window
                .bar_banner()
                .text()
                .starts_with("Keep this bar? Reverting in ")
        });
        ensure(
            asks,
            &format!("  the banner says {:?}", window.bar_banner().text()),
        )
    };
    let backend = || value(model, keys::BACKEND);

    let running = waybar()?;
    try_out()?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let said = run_until(Duration::from_secs(5), || {
        all_text(&content).contains("Shows now. Keep it at the top of the window.")
    });
    ensure(said, "  the card doesn't say that the bar waits to be kept")?;
    shoot(window.upcast_ref(), "bar-keep")?;
    drop(running);
    let back = run_until(Duration::from_secs(5), || model.bar().trial().is_none());
    wait_for_model(model)?;
    settle(&window)?;
    ensure(
        back && backend()? == Some(Value::Choice("none".to_owned()))
            && !window.bar_banner().open()
            && all_text(&content).contains("Your own bar is back. The new one ended."),
        "  the bar before isn't back after waybar ended",
    )?;

    let running = waybar()?;
    try_out()?;
    let keep = banner_button(&window, "Keep")?;
    ensure(keep.is_sensitive(), "  a bar that runs can't be kept")?;
    keep.emit_clicked();
    drop(running);
    // Longer than it takes to look at what runs.
    run_until(Duration::from_secs(1), || false);
    wait_for_model(model)?;
    ensure(
        backend()? == Some(Value::Choice("waybar".to_owned()))
            && list_value(model, keys::TAKE_OVER)? == strings(&["bar-0"])
            && !window.bar_banner().open()
            && model.bar().switched_back().is_none(),
        "  the bar wasn't kept",
    )?;
    window.destroy();
    Ok(())
}

/// Another program waits to be kept too, where it shows at once: without an answer, the bar before
/// is back when the time of the safety net is up. Kept, Ctrl+Z still takes it back.
fn check_bar_program_kept() -> Outcome {
    use sway_things_core::registry::bar as keys;
    let sway = with_bar(SWAY_1_10, sway_things_core::command::bar::ID);
    let stored = "version = 1\n[app]\nsafety_net_timeout = 5\n";
    let fixture = live_autosaving_fixture(&sway, stored)?;
    let model = &fixture.model;
    let window = open(&fixture, Page::Bar)?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let set_up = || -> Outcome {
        button_with(&content, "Set Up a Bar…")?.emit_clicked();
        let dialog = window_titled(SET_UP)?;
        choose(&dialog, "swaybar")?;
        let said = all_text(dialog.upcast_ref());
        ensure(
            said.contains("If you don't choose “Keep” within 5 seconds, it goes away again."),
            &format!("  the dialog says {said:?}"),
        )?;
        button_with(dialog.upcast_ref(), "Use swaybar")?.emit_clicked();
        let asks = run_until(Duration::from_secs(10), || {
            let text = window.bar_banner().text();
            text.starts_with("Keep this bar? Reverting in ")
        });
        ensure(
            asks && value(model, keys::BACKEND)? == Some(Value::Choice("swaybar".to_owned())),
            &format!("  the banner says {:?}", window.bar_banner().text()),
        )
    };
    // The note that has the next start take the bar back, if the app ended now.
    let noted = || {
        let note = model.with_state(|state| state.paths().bar_trial().exists());
        note == Some(true)
    };
    let has_none = || -> Result<bool, String> {
        Ok(matches!(value(model, keys::BACKEND)?, Some(Value::Choice(id)) if id == "none"))
    };
    set_up()?;
    ensure(noted(), "  nothing notes the bar that waits")?;
    let back = run_until(Duration::from_secs(10), || model.bar().trial().is_none());
    wait_for_model(model)?;
    settle(&window)?;
    ensure(
        back && has_none()?
            && !window.bar_banner().open()
            && all_text(&content).contains("The new bar is gone again. The new one wasn't kept."),
        "  the bar before isn't back without an answer",
    )?;
    ensure(!noted(), "  the note stays after the bar before is back")?;
    set_up()?;
    banner_button(&window, "Keep")?.emit_clicked();
    let kept = run_until(Duration::from_secs(5), || model.bar().trial().is_none());
    ensure(
        kept && !noted(),
        "  a kept bar would be taken back at the next start",
    )?;
    // Longer than it waited to be kept.
    run_until(Duration::from_secs(6), || false);
    wait_for_model(model)?;
    ensure(
        value(model, keys::BACKEND)? == Some(Value::Choice("swaybar".to_owned()))
            && model.bar().switched_back().is_none()
            && !model.asks_to_keep(),
        "  the bar wasn't kept",
    )?;
    window.destroy();
    Ok(())
}

/// The app ended while a new bar waited to be kept: the next start brings the one before back, says
/// so on the page and removes the note.
fn check_bar_after_crash() -> Outcome {
    use sway_things_core::bar::trial;
    use sway_things_core::registry::bar as keys;
    use sway_things_core::state::StoredBar;
    let program = |id: &str| Value::Choice(id.to_owned());
    let stored = "version = 1\n[bar]\nbackend = \"waybar\"\nheight = 40\n";
    let (mut fixture, applier, status) = unstarted(SWAY, stored, USERS, true, None, None, None)?;
    let before = StoredBar {
        values: [(keys::BACKEND, program("swaybar"))].into(),
        items: Some(String::new()),
    };
    let change = [
        (keys::BACKEND, Some(program("waybar"))),
        (keys::HEIGHT, Some(Value::Integer(40))),
    ];
    trial::begin(applier.state(), &before, &change, None).map_err(|error| error.to_string())?;
    let note = applier.state().paths().bar_trial().to_owned();
    fixture.model = Model::with_autosave(applier, status);
    let model = &fixture.model;
    let window = open(&fixture, Page::Bar)?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let ended = run_until(Duration::from_secs(10), || !note.exists());
    wait_for_model(model)?;
    settle(&window)?;
    ensure(
        ended
            && value(model, keys::BACKEND)? == Some(program("swaybar"))
            && model.with_state(|state| state.get(keys::HEIGHT, None).is_none()) == Some(true),
        "  the bar before isn't back",
    )?;
    ensure(
        all_text(&content).contains(
            "The bar from before is back. Sway Things ended before you kept the new one.",
        ),
        "  the page doesn't say why",
    )?;
    window.destroy();
    Ok(())
}

/// _Earlier Bars…_ says when there is none, lists those of the history with a picture each, the
/// newest first, and _Restore_ brings back the one of its row, which waits to be kept.
#[expect(
    clippy::too_many_lines,
    reason = "one bar restored, from the list to Keep"
)]
fn check_earlier_bars() -> Outcome {
    use sway_things_core::registry::bar as keys;
    let text = |error: std::io::Error| error.to_string();
    let sway = with_bar(SWAY_1_10, sway_things_core::command::bar::ID);
    let fixture = live_autosaving_fixture(&sway, "version = 1\n[app]\nsafety_net_timeout = 5\n")?;
    let model = &fixture.model;
    let window = open(&fixture, Page::Bar)?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let show = || -> Result<gtk::Window, String> {
        button_with(&content, "Earlier Bars…")?.emit_clicked();
        window_titled("Earlier Bars")
    };
    let empty = show()?;
    let said = run_until(Duration::from_secs(5), || {
        all_text(empty.upcast_ref()).contains("No earlier bars yet")
    });
    ensure(said, "  an empty history isn't said")?;
    empty.close();

    let history = model
        .with_state(|state| state.paths().history().to_owned())
        .ok_or_else(|| "  no state".to_owned())?;
    let clock = serde_json::json!({"format": "{:%H:%M:%S}"});
    let mut items = sway_things_core::bar::Modules::default();
    items.set("clock#mine", clock.as_object().cloned().unwrap_or_default());
    let bars = [
        (
            "20261201T120000Z",
            "backend = \"waybar\"\nheight = 51\nmodules_left = []\nmodules_center = []\n\
             modules_right = [\"clock\"]\n",
            String::new(),
        ),
        (
            "20261202T120000Z",
            "backend = \"swaybar\"\nheight = 44\nmodules_right = [\"clock#mine\"]\n\
             [bar.swaybar]\nstatus_command = \"i3status\"\n",
            items.text(),
        ),
        (
            "20261203T120000Z",
            "backend = \"swaybar\"\nheight = 33\n",
            String::new(),
        ),
    ];
    for (id, settings, items) in &bars {
        let snapshot = history.join(id);
        std::fs::create_dir_all(&snapshot).map_err(text)?;
        let settings = format!("version = 1\n[bar]\n{settings}");
        std::fs::write(snapshot.join("settings.toml"), settings).map_err(text)?;
        std::fs::write(snapshot.join("bar-since"), "1\n").map_err(text)?;
        if !items.is_empty() {
            std::fs::write(snapshot.join("bar.jsonc"), items).map_err(text)?;
        }
    }
    let rows_in = |dialog: &gtk::Window| all::<PictureRow>(dialog.upcast_ref());
    let listed = || -> Result<(gtk::Window, Vec<PictureRow>), String> {
        let dialog = show()?;
        // Their pictures come after the rows.
        let drawn = run_until(Duration::from_secs(10), || {
            let rows = rows_in(&dialog);
            rows.len() == 3
                && rows
                    .iter()
                    .all(|row| find::<gtk::DrawingArea>(row.upcast_ref()).is_some())
        });
        let rows = rows_in(&dialog);
        ensure(
            drawn,
            &format!("  {} earlier bars with a picture each", rows.len()),
        )?;
        Ok((dialog, rows))
    };
    let (dialog, rows) = listed()?;
    let texts: Vec<String> = rows.iter().map(|row| all_text(row.upcast_ref())).collect();
    ensure(
        texts[0].contains("Until 2026-12-03")
            && texts[1].contains("Until 2026-12-02")
            && texts[2].contains("Until 2026-12-01")
            && texts[1].contains("swaybar")
            && texts[2].contains("Waybar, 1 item"),
        &format!("  the earlier bars are {texts:?}"),
    )?;
    // Without Waybar its bar can't be used, and says so.
    let installed = model.bar().installed();
    ensure(
        rows[2].is_sensitive() == installed
            && texts[2].contains("Install Waybar to use this bar again.") != installed,
        &format!(
            "  with Waybar installed: {installed}, its bar says {:?}",
            texts[2]
        ),
    )?;
    let restore = |dialog: &gtk::Window, row: &PictureRow| -> Outcome {
        button_with(row.upcast_ref(), "Restore")?.emit_clicked();
        let asks = run_until(Duration::from_secs(10), || {
            let asked = window.bar_banner().text();
            !dialog.is_visible() && asked.starts_with("Keep this bar? Reverting in ")
        });
        ensure(
            asks,
            &format!("  the banner says {:?}", window.bar_banner().text()),
        )?;
        let defined = model.bar().modules().and_then(Result::ok);
        ensure(
            value(model, keys::BACKEND)? == Some(Value::Choice("swaybar".to_owned()))
                && value(model, keys::HEIGHT)? == Some(Value::Integer(44))
                && value(model, keys::STATUS_COMMAND)? == Some(Value::Text("i3status".to_owned()))
                && list_value(model, keys::MODULES_RIGHT)? == ["clock#mine"]
                && defined.and_then(|all| all.definition("clock#mine"))
                    == clock.as_object().cloned(),
            "  another bar than the one picked is back",
        )
    };
    restore(&dialog, &rows[1])?;
    banner_button(&window, "Revert")?.emit_clicked();
    run_until(Duration::from_secs(5), || model.bar().trial().is_none());
    wait_for_model(model)?;
    settle(&window)?;
    ensure(
        value(model, keys::BACKEND)? == Some(Value::Choice("none".to_owned()))
            && model.with_state(|state| state.get(keys::HEIGHT, None).is_none()) == Some(true),
        "  Revert doesn't bring back what was before",
    )?;
    let (dialog, rows) = listed()?;
    restore(&dialog, &rows[1])?;
    banner_button(&window, "Keep")?.emit_clicked();
    let kept = run_until(Duration::from_secs(5), || model.bar().trial().is_none());
    wait_for_model(model)?;
    ensure(
        kept && value(model, keys::HEIGHT)? == Some(Value::Integer(44)),
        "  the restored bar wasn't kept",
    )?;
    window.destroy();
    Ok(())
}

/// The controller named `name` of `widget`.
fn controller_named<T: IsA<gtk::EventController> + IsA<gtk::glib::Object>>(
    widget: &gtk::Widget,
    name: &str,
) -> Result<T, String> {
    widget
        .observe_controllers()
        .into_iter()
        .filter_map(Result::ok)
        .filter_map(|controller| controller.downcast::<T>().ok())
        .find(|controller| controller.name().as_deref() == Some(name))
        .ok_or_else(|| format!("  no controller {name}"))
}

/// A row shows only while its setting changes the bar that is set up, a link to a hidden one goes to
/// the row that decides it, and the preview stays in view at the end of the page.
fn check_bar_rows() -> Outcome {
    use sway_things_core::registry::bar as keys;
    let choice = |id: &str| Value::Choice(id.to_owned());
    let fixture = fixture(SWAYFX, "version = 1\n", USERS, true)?;
    let model = &fixture.model;
    let window = open(&fixture, Page::Bar)?;
    let view = page_view(&window).ok_or_else(|| "  no page".to_owned())?;
    let shown = |key: &str| view.row(key).is_some_and(|row| row.is_mapped());
    let expect = |when: &str, there: &[&str], gone: &[&str]| -> Outcome {
        settle(&window)?;
        for key in there {
            ensure(shown(key), &format!("  {when}: no row of {key}"))?;
        }
        for key in gone {
            ensure(!shown(key), &format!("  {when}: a row of {key}"))?;
        }
        Ok(())
    };
    expect(
        "without a bar",
        &[keys::LAYER, keys::STATUS_COMMAND, keys::BLUR],
        &[keys::BACKGROUND, keys::MODIFIER],
    )?;
    model.set(keys::BACKEND, None, choice("waybar"));
    expect(
        "Waybar's own look",
        &[keys::LAYER, keys::FONT, keys::BLUR, keys::SPACING],
        &[
            keys::BACKGROUND,
            keys::RADIUS,
            keys::MODIFIER,
            keys::EXTRA_CSS_ON,
            keys::STATUS_COMMAND,
        ],
    )?;
    let link = |key: &str| -> Result<Option<String>, String> {
        let setting = Registry::builtin()
            .get(key)
            .ok_or_else(|| format!("  no setting {key}"))?;
        Ok(view
            .row_or_cause(setting.key())
            .and_then(|row| row.setting().map(|setting| setting.key().to_owned())))
    };
    ensure(
        link(keys::BACKGROUND)?.as_deref() == Some(keys::THEME),
        "  a link to a hidden color doesn't go to the look",
    )?;
    ensure(
        link(keys::MARGIN_LEFT)?.as_deref() == Some(keys::MARGIN_LEFT),
        "  a link to a margin doesn't go to it",
    )?;
    model.set(keys::THEME, None, choice("custom"));
    model.set(keys::VISIBILITY, None, choice("hold"));
    expect(
        "colors of the user's own",
        &[keys::BACKGROUND, keys::RADIUS, keys::MODIFIER],
        &[keys::STATUS_COMMAND],
    )?;
    let scroller = all::<gtk::ScrolledWindow>(view.upcast_ref())
        .into_iter()
        .next()
        .ok_or_else(|| "  the page doesn't scroll".to_owned())?;
    let end = scroller.vadjustment();
    end.set_value(end.upper());
    let place = || {
        all::<gtk::Box>(view.upcast_ref())
            .into_iter()
            .find(|widget| widget.has_css_class("st-bar-preview"))
            .and_then(|preview| preview.compute_bounds(&scroller))
            .map(|bounds| bounds.y())
    };
    ensure(
        end.value() > 200.0
            && run_until(Duration::from_secs(5), || {
                place().is_some_and(|y| (0.0..40.0).contains(&y))
            }),
        &format!(
            "  the preview is at {:?} with the page scrolled by {}",
            place(),
            end.value()
        ),
    )?;
    model.set(keys::BACKEND, None, choice("swaybar"));
    expect(
        "swaybar",
        &[keys::STATUS_COMMAND, keys::BACKGROUND, keys::HEIGHT],
        &[keys::LAYER, keys::SPACING, keys::EXTRA_CSS],
    )?;
    ensure(
        view.group("bar.margins")
            .is_some_and(|group| !group.button().is_mapped()),
        "  swaybar: a row of the margins",
    )
}

/// A bar wider than the preview pans sideways: a drag beyond a few pixels moves it (a smaller
/// one stays a click), a vertical wheel scrolls it across, and the scrollbar shows at the
/// bottom edge of the preview, below the bar.
fn check_bar_pan() -> Outcome {
    let items: Vec<String> = (0..30)
        .map(|at| format!("\"custom/item{at:02}\""))
        .collect();
    let stored = format!(
        "version = 1\n\n[bar]\nbackend = \"waybar\"\nmodules_right = [{}]\n",
        items.join(", ")
    );
    let fixture = fixture(SWAY, &stored, USERS, true)?;
    let window = open(&fixture, Page::Bar)?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let bar = all::<gtk::Box>(&content)
        .into_iter()
        .find(|widget| widget.has_css_class("st-bar-picture"))
        .ok_or_else(|| "  no waybar window in the preview".to_owned())?;
    let scroller = bar
        .ancestor(gtk::ScrolledWindow::static_type())
        .and_downcast::<gtk::ScrolledWindow>()
        .ok_or_else(|| "  the preview doesn't scroll".to_owned())?;
    settle(&window)?;
    let adjustment = scroller.hadjustment();
    ensure(
        adjustment.upper() > adjustment.page_size() + 1.0,
        "  30 items fit the preview",
    )?;
    let scrollbar = all::<gtk::Scrollbar>(&content)
        .into_iter()
        .find(|widget| widget.has_css_class("st-bar-scrollbar"))
        .ok_or_else(|| "  no scrollbar".to_owned())?;
    ensure(
        scrollbar.is_visible()
            && scrollbar.next_sibling().is_none()
            && scroller.hscrollbar_policy() == gtk::PolicyType::External,
        "  the scrollbar isn't the preview's own at its bottom edge",
    )?;
    shoot(window.upcast_ref(), "bar-preview-scroll-start")?;
    // The item with the keyboard focus scrolls into view, also when Tab gets there.
    let chips: Vec<gtk::Widget> = all::<gtk::Widget>(bar.upcast_ref())
        .into_iter()
        .filter(|widget| widget.css_name() == "widget" && widget.is_focusable())
        .collect();
    let last = chips.last().ok_or_else(|| "  no items".to_owned())?;
    ensure(
        chips.len() >= 30,
        &format!("  {} items to focus", chips.len()),
    )?;
    let grabbed = chips[chips.len() - 2].grab_focus();
    settle(&window)?;
    window.child_focus(gtk::DirectionType::TabForward);
    settle(&window)?;
    let now = gtk::prelude::GtkWindowExt::focus(&window).map(|widget| {
        format!(
            "{} {:?} {}",
            widget.css_name(),
            widget.css_classes(),
            widget.widget_name()
        )
    });
    ensure(
        last.is_focus(),
        &format!("  Tab doesn't go from item to item (grabbed {grabbed}, now {now:?})"),
    )?;
    ensure(
        adjustment.value() + adjustment.page_size() >= adjustment.upper() - 1.0,
        &format!(
            "  the last item has the focus, but the bar shows {}..{} of {}",
            adjustment.value(),
            adjustment.value() + adjustment.page_size(),
            adjustment.upper()
        ),
    )?;
    shoot(window.upcast_ref(), "bar-preview-scroll-end")?;
    adjustment.set_value(0.0);
    let scroller: &gtk::Widget = scroller.upcast_ref();
    // A vertical wheel scrolls across.
    let wheel = controller_named::<gtk::EventControllerScroll>(scroller, "st-bar-wheel")?;
    let _: bool = wheel.emit_by_name("scroll", &[&0.0f64, &2.0f64]);
    let after_wheel = adjustment.value();
    ensure(after_wheel > 0.0, "  the wheel didn't move the bar")?;
    // A small move stays a click; a drag pans.
    let drag = controller_named::<gtk::GestureDrag>(scroller, "st-bar-pan")?;
    drag.emit_by_name::<()>("drag-begin", &[&100.0f64, &10.0f64]);
    drag.emit_by_name::<()>("drag-update", &[&-3.0f64, &0.0f64]);
    ensure(
        (adjustment.value() - after_wheel).abs() < f64::EPSILON,
        "  a press that hardly moved panned the bar",
    )?;
    drag.emit_by_name::<()>("drag-update", &[&-80.0f64, &0.0f64]);
    ensure(
        (adjustment.value() - (after_wheel + 80.0)).abs() < 1.0,
        &format!(
            "  a drag of 80 px moved the bar from {after_wheel} to {}",
            adjustment.value()
        ),
    )?;
    window.destroy();
    Ok(())
}

/// The cards of the looks show the user's own items as the preview builds them (waybar's
/// widgets, names and lanes), each with a stylesheet of its own; on SwayFX Glass too.
fn check_bar_looks() -> Outcome {
    let fixture = fixture(
        SWAYFX,
        "version = 1\n\n[bar]\nbackend = \"waybar\"\n",
        USERS,
        true,
    )?;
    let window = open(&fixture, Page::Bar)?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let cards = all::<gtk::Button>(&content)
        .into_iter()
        .filter(|button| button.has_css_class("st-bar-preset"))
        .collect::<Vec<_>>();
    ensure(
        cards.iter().filter(|card| card.is_visible()).count()
            == sway_things_core::bar::style::PRESETS.len(),
        &format!("  {} cards, Glass included?", cards.len()),
    )?;
    let mut classes = Vec::new();
    for card in &cards {
        let bar = all::<gtk::Box>(card.upcast_ref())
            .into_iter()
            .find(|widget| widget.has_css_class("st-bar-picture"))
            .ok_or_else(|| "  a card has no waybar window".to_owned())?;
        let class = bar
            .css_classes()
            .iter()
            .find(|class| class.starts_with("st-wb-look"))
            .map(ToString::to_string)
            .ok_or_else(|| "  a card's bar has no class of its own".to_owned())?;
        classes.push(class);
        let bar: &gtk::Widget = bar.upcast_ref();
        ensure(
            all::<gtk::Box>(bar)
                .iter()
                .any(|lane| lane.has_css_class("modules-left"))
                && named(bar, "workspaces").is_ok_and(|widget| {
                    widget
                        .parent()
                        .is_some_and(|parent| parent.css_name() == "widget")
                }),
            "  a card's bar isn't built as the preview builds it",
        )?;
        // As waybar does, so the stylesheet gives the last icon its space to the edge.
        ensure(
            named(bar, "tray").is_ok_and(|tray| tray.has_css_class("module")),
            "  a card's tray isn't a module",
        )?;
    }
    classes.sort();
    classes.dedup();
    ensure(classes.len() == cards.len(), "  cards share a stylesheet")?;
    check_bar_sizes(&fixture, &window, &content)?;
    check_bar_files(&window, &content)?;
    // How the bar runs is looked at again every three seconds; its lines stay the same widgets,
    // or the focus would move and the page scroll to it.
    let status = all::<gtk::Box>(&content)
        .into_iter()
        .find(|widget| widget.has_css_class("st-bar-status"))
        .ok_or_else(|| "  no details".to_owned())?;
    let button = all::<gtk::Button>(status.upcast_ref())
        .into_iter()
        .next()
        .ok_or_else(|| "  no button in the details".to_owned())?;
    run_until(Duration::from_millis(3500), || {
        button.ancestor(gtk::Window::static_type()).is_none()
    });
    ensure(
        button.ancestor(gtk::Window::static_type()).is_some(),
        "  the details were built again though nothing changed",
    )?;
    window.destroy();
    Ok(())
}

/// A bar whose font names no size is a medium one, and so are the looks close to it.
fn check_bar_sizes(fixture: &Fixture, window: &Window, content: &gtk::Widget) -> Outcome {
    use sway_things_core::registry::bar as keys;
    let line = all::<gtk::Box>(content)
        .into_iter()
        .find(|widget| widget.has_css_class("st-bar-sizes"))
        .ok_or_else(|| "  no sizes".to_owned())?;
    let sizes = all::<sway_things_ui::Segments>(line.upcast_ref())
        .into_iter()
        .next()
        .ok_or_else(|| "  no sizes to pick".to_owned())?;
    ensure(
        sizes.picked() == Some(1),
        &format!("  a new bar has the size {:?}", sizes.picked()),
    )?;
    for (height, picked) in [(32, Some(1)), (24, Some(0)), (60, None), (30, Some(1))] {
        fixture
            .model
            .set(keys::HEIGHT, None, Value::Integer(height));
        wait_for_model(&fixture.model)?;
        settle(window)?;
        ensure(
            sizes.picked() == picked,
            &format!("  at {height} px the size is {:?}", sizes.picked()),
        )?;
    }
    Ok(())
}

/// _Show Files…_ shows a file in the height of its window.
fn check_bar_files(window: &Window, content: &gtk::Widget) -> Outcome {
    button_with(content, "Show Files…")?.emit_clicked();
    let files = window_titled("Waybar's Files")?;
    settle(window)?;
    let code = all::<sway_things_ui::Code>(files.upcast_ref())
        .into_iter()
        .find(WidgetExt::is_mapped)
        .ok_or_else(|| "  no file".to_owned())?;
    ensure(
        code.height() > files.height() / 2,
        &format!(
            "  a file {} px high in {} px",
            code.height(),
            files.height()
        ),
    )?;
    shoot(&files, "bar-files")?;
    files.destroy();
    Ok(())
}

/// Screenshots of `window` as `name-light` and `name-dark`.
fn shoot_both(window: &Window, name: &str) -> Outcome {
    let settings = gtk::Settings::default().ok_or_else(|| "  no GTK settings".to_owned())?;
    for dark in [false, true] {
        set_dark(&settings, dark);
        settle(window)?;
        let scheme = if dark { "dark" } else { "light" };
        let shot = shoot(window.upcast_ref(), &format!("{name}-{scheme}"));
        if shot.is_err() {
            set_dark(&settings, false);
            return shot;
        }
    }
    set_dark(&settings, false);
    settle(window)
}

/// The card of the looks named `title`.
fn look_card(content: &gtk::Widget, title: &str) -> Result<gtk::Button, String> {
    all::<gtk::Button>(content)
        .into_iter()
        .filter(|button| button.has_css_class("st-bar-preset"))
        .find(|button| {
            all_texts(button.upcast_ref())
                .iter()
                .any(|text| text == title)
        })
        .ok_or_else(|| format!("  no look {title:?}"))
}

/// The user's own stylesheet is a look of its own, _Your style_, in use while it is on; any other
/// look turns it off, so that look shows in the preview and the bar, with a note and _Undo_;
/// _Your style_ turns it on again. The look in use is marked unmistakably.
fn check_bar_own_style() -> Outcome {
    use sway_things_core::registry::bar as keys;
    let dir = tempfile::tempdir().map_err(|error| error.to_string())?;
    let extra = dir.path().join("style.css");
    std::fs::write(&extra, "#clock { color: rgb(1, 2, 3); }").map_err(|error| error.to_string())?;
    let stored = format!(
        "version = 1\n\n[bar]\nbackend = \"waybar\"\nmodules_center = [\"clock\"]\n\n\
         [bar.style]\ntheme = \"plain\"\nextra_css = {:?}\n",
        extra.to_string_lossy()
    );
    let fixture = fixture(SWAYFX, &stored, USERS, true)?;
    let model = &fixture.model;
    // Alone on the screen, so its screenshots show the page wide.
    for other in gtk::Window::list_toplevels() {
        if let Ok(other) = other.downcast::<gtk::Window>() {
            other.close();
        }
    }
    let window = open(&fixture, Page::Bar)?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    let preview_clock = || -> Result<gtk::Widget, String> {
        let bar = all::<gtk::Box>(&content)
            .into_iter()
            .find(|widget| widget.has_css_class("st-bar-picture"))
            .ok_or_else(|| "  no preview".to_owned())?;
        named(bar.upcast_ref(), "clock")
    };
    let own = look_card(&content, "Your style")?;
    ensure(
        own.is_visible()
            && own.has_css_class("st-current")
            && all_texts(own.upcast_ref())
                .iter()
                .any(|text| text == "style.css"),
        "  Your style isn't the look in use, with its file named",
    )?;
    ensure(
        colored(&preview_clock()?, [1, 2, 3]),
        "  the preview doesn't draw the user's stylesheet",
    )?;
    let presets = all::<gtk::Box>(&content)
        .into_iter()
        .find(|widget| widget.has_css_class("st-bar-presets"))
        .ok_or_else(|| "  no looks".to_owned())?;
    scroll_to(&window, &presets)?;
    shoot_both(&window, "looks-selected-own")?;
    // Another look turns it off, and that look shows.
    look_card(&content, "Glass")?.emit_clicked();
    wait_for_model(model)?;
    settle(&window)?;
    ensure(
        value(model, keys::EXTRA_CSS_ON)? == Some(Value::Bool(false))
            && value(model, keys::EXTRA_CSS)?
                == Some(Value::Text(extra.to_string_lossy().into_owned())),
        "  Glass didn't turn the user's stylesheet off, keeping its path",
    )?;
    let glass = look_card(&content, "Glass")?;
    ensure(
        glass.has_css_class("st-current") && !own.has_css_class("st-current"),
        "  Glass isn't marked as the look in use",
    )?;
    ensure(
        !colored(&preview_clock()?, [1, 2, 3]),
        "  the preview still draws the user's stylesheet over the look",
    )?;
    ensure(
        all_text(&content).contains("Your own stylesheet is off now, so this look shows."),
        "  no note that the user's stylesheet is off",
    )?;
    shoot_both(&window, "looks-selected-glass")?;
    // Undo brings it back.
    button_with(&content, "Undo")?.emit_clicked();
    wait_for_model(model)?;
    ensure(
        value(model, keys::EXTRA_CSS_ON)? == Some(Value::Bool(true)),
        "  Undo didn't turn the user's stylesheet on again",
    )?;
    // Simple, then Your style again.
    look_card(&content, "Simple")?.emit_clicked();
    wait_for_model(model)?;
    look_card(&content, "Your style")?.emit_clicked();
    wait_for_model(model)?;
    settle(&window)?;
    ensure(
        value(model, keys::EXTRA_CSS_ON)? == Some(Value::Bool(true))
            && value(model, keys::THEME)? == Some(Value::Choice("plain".to_owned()))
            && colored(&preview_clock()?, [1, 2, 3]),
        "  Your style didn't bring the user's stylesheet back",
    )?;
    window.destroy();
    Ok(())
}

/// The first controller of type `T` of `widget`.
fn controller_of<T: IsA<gtk::EventController> + IsA<gtk::glib::Object>>(
    widget: &gtk::Widget,
) -> Result<T, String> {
    widget
        .observe_controllers()
        .into_iter()
        .filter_map(Result::ok)
        .find_map(|controller| controller.downcast::<T>().ok())
        .ok_or_else(|| "  no such controller".to_owned())
}

/// The row named `name` in `lane`, at any depth.
fn row_named(lane: &gtk::ListBox, name: &str) -> Result<gtk::ListBoxRow, String> {
    rows_of(lane)
        .into_iter()
        .find(|row| row.widget_name() == name)
        .ok_or_else(|| format!("  no row {name}"))
}

/// Clicks the entry `label` of the menu button `menu`.
fn menu_entry(menu: &gtk::MenuButton, label: &str) -> Outcome {
    let popover = menu
        .popover()
        .ok_or_else(|| "  the menu has no popover".to_owned())?;
    button_with(popover.upcast_ref(), label)?.emit_clicked();
    Ok(())
}

/// The members of group `name`, as `bar.jsonc` holds them.
fn members(model: &Model, name: &str) -> Result<Vec<String>, String> {
    let modules = model
        .bar()
        .modules()
        .and_then(Result::ok)
        .ok_or_else(|| "  bar.jsonc can't be read".to_owned())?;
    Ok(sway_things_core::bar::groups::members_of(&modules, name))
}

/// Groups as a newcomer meets them: a tip; an item dragged onto the middle of another shows
/// "Drop to group" and makes one group of both, whose name is edited at once; the group is a
/// card with its items inside; its menu makes it a drawer, which marks the first item _Always
/// shown_; Alt+Up moves an item into the group, the item's menu makes it the first and moves it
/// out; pointing at the group marks its pill in the preview and opens the drawer there;
/// _Ungroup_ puts the items back. With screenshots of each.
#[expect(clippy::too_many_lines, reason = "one user's way through groups")]
fn check_bar_groups() -> Outcome {
    use gtk::gdk::{Key, ModifierType};
    use sway_things_core::registry::bar as keys;
    let fixture = fixture(
        SWAY,
        "version = 1\n\n[bar]\nbackend = \"waybar\"\nmodules_right = [\"pulseaudio\", \
         \"backlight\", \"battery\", \"clock\"]\nspacing = 0\n\n[bar.style]\ntheme = \"custom\"\n\
         shape = \"pills\"\npadding = 10\nradius = 999\nopacity = 0.45\nbackground = \"#121216\"\n\
         text = \"#d4d4d8\"\nhover = \"#00000059\"\nfocused = \"#a74ed0\"\n",
        USERS,
        true,
    )?;
    let model = &fixture.model;
    let window = open(&fixture, Page::Bar)?;
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    ensure(
        all_texts(&content)
            .iter()
            .any(|text| text.starts_with("Tip: drag an item onto another")),
        "  no tip about groups",
    )?;
    let lane = lanes(&window)?;
    scroll_to(&window, &lane[2])?;
    let lane_root = lane_box(&lane[2])?;
    let drop = controller_of::<gtk::DropTarget>(&lane_root)?;
    let target = row_named(&lane[2], "pulseaudio")?;
    let bounds = target
        .compute_bounds(&lane_root)
        .ok_or_else(|| "  the row has no place".to_owned())?;
    let (x, y) = (
        f64::from(bounds.x() + bounds.width() / 2.0),
        f64::from(bounds.y() + bounds.height() / 2.0),
    );
    // Over the middle of an item, the drop says it makes a group.
    let _: gtk::gdk::DragAction = drop.emit_by_name("motion", &[&x, &y]);
    let hint = all::<gtk::Label>(target.upcast_ref())
        .into_iter()
        .find(|label| label.text() == "Drop to group")
        .ok_or_else(|| "  no hint on the row".to_owned())?;
    ensure(
        target.has_css_class("st-drop-combine") && hint.is_visible(),
        "  the middle of an item doesn't offer to group",
    )?;
    let payload = gtk::glib::value::BoxedValue(Dragged("2\n1".to_owned()).to_value());
    let dropped: bool = drop.emit_by_name("drop", &[&payload, &x, &y]);
    ensure(dropped, "  the drop wasn't taken")?;
    wait_for_model(model)?;
    settle(&window)?;
    let right = list_value(model, keys::MODULES_RIGHT)?;
    ensure(
        right.len() == 3
            && right[0].starts_with("group/")
            && right[1..] == strings(&["battery", "clock"])[..],
        &format!("  the drop gave {right:?}"),
    )?;
    ensure(
        members(model, &right[0])? == strings(&["pulseaudio", "backlight"]),
        "  the group doesn't hold the two items",
    )?;
    // Its name is edited at once.
    let editable = all::<gtk::EditableLabel>(&content)
        .into_iter()
        .find(gtk::EditableLabel::is_editing)
        .ok_or_else(|| "  the new group's name isn't being edited".to_owned())?;
    editable.set_text("Audio");
    editable.stop_editing(true);
    wait_for_model(model)?;
    settle(&window)?;
    ensure(
        list_value(model, keys::MODULES_RIGHT)?
            .first()
            .map(String::as_str)
            == Some("group/audio"),
        "  renaming didn't name the group",
    )?;
    let card = row_named(&lane[2], "group/audio")?;
    ensure(
        all_texts(card.upcast_ref())
            .iter()
            .any(|text| text == "2 items"),
        "  the card doesn't count its items",
    )?;
    // The group's menu makes it a drawer.
    let menu = all::<gtk::MenuButton>(card.upcast_ref())
        .into_iter()
        .next()
        .ok_or_else(|| "  the card has no menu".to_owned())?;
    menu_entry(&menu, "Show the Others Only on Hover")?;
    wait_for_model(model)?;
    settle(&window)?;
    let modules = model
        .bar()
        .modules()
        .and_then(Result::ok)
        .ok_or_else(|| "  bar.jsonc can't be read".to_owned())?;
    ensure(
        modules
            .definition("group/audio")
            .as_ref()
            .and_then(sway_things_core::bar::groups::drawer)
            .is_some(),
        "  the menu didn't make a drawer",
    )?;
    let card = row_named(&lane[2], "group/audio")?;
    let said = all_texts(card.upcast_ref());
    ensure(
        said.iter().any(|text| text == "Always shown")
            && said.iter().any(|text| text == "Shown on hover"),
        &format!("  the drawer's members aren't marked: {said:?}"),
    )?;
    // Alt+Up moves the item below the group into it, at its end.
    press(
        &row_named(&lane[2], "battery")?,
        Key::Up,
        ModifierType::ALT_MASK,
    )?;
    wait_for_model(model)?;
    settle(&window)?;
    ensure(
        members(model, "group/audio")? == strings(&["pulseaudio", "backlight", "battery"]),
        &format!(
            "  Alt+Up gave the members {:?}",
            members(model, "group/audio")?
        ),
    )?;
    let battery = row_named(&lane[2], "battery")?;
    ensure(
        battery.is_focus(),
        "  the focus didn't follow the item into the group",
    )?;
    // Its menu makes it the one always shown, then moves it out again.
    let item_menu = all::<gtk::MenuButton>(battery.upcast_ref())
        .into_iter()
        .next()
        .ok_or_else(|| "  a member has no menu".to_owned())?;
    menu_entry(&item_menu, "Make Always Shown")?;
    wait_for_model(model)?;
    settle(&window)?;
    ensure(
        members(model, "group/audio")?.first().map(String::as_str) == Some("battery"),
        "  Make Always Shown didn't put the item first",
    )?;
    scroll_to(&window, &lane[2])?;
    shoot_both(&window, "groups-ux-lanes")?;
    // The same hint over the clock, for its picture.
    let clock = row_named(&lane[2], "clock")?;
    let bounds = clock
        .compute_bounds(&lane_root)
        .ok_or_else(|| "  the row has no place".to_owned())?;
    let _: gtk::gdk::DragAction = drop.emit_by_name(
        "motion",
        &[
            &f64::from(bounds.x() + bounds.width() / 2.0),
            &f64::from(bounds.y() + bounds.height() / 2.0),
        ],
    );
    settle(&window)?;
    shoot(window.upcast_ref(), "groups-ux-drop-light")?;
    drop.emit_by_name::<()>("leave", &[]);
    let card = row_named(&lane[2], "group/audio")?;
    let menu = all::<gtk::MenuButton>(card.upcast_ref())
        .into_iter()
        .next()
        .ok_or_else(|| "  the card has no menu".to_owned())?;
    // A popover is a surface of its own: its entries are shown in a window for the picture.
    let popover = menu
        .popover()
        .ok_or_else(|| "  the menu has no popover".to_owned())?;
    let entries = popover
        .child()
        .ok_or_else(|| "  the menu is empty".to_owned())?;
    popover.set_child(None::<&gtk::Widget>);
    let shown = gtk::Window::new();
    shown.set_title(Some("Group menu"));
    shown.set_child(Some(&entries));
    shown.present();
    settle(&shown)?;
    shoot(&shown, "groups-ux-menu-light")?;
    shown.set_child(None::<&gtk::Widget>);
    shown.destroy();
    popover.set_child(Some(&entries));
    ensure(
        all_texts(&entries)
            .iter()
            .any(|text| text == "Open Toward the Left")
            && all_texts(&entries).iter().any(|text| text == "Ungroup"),
        "  the group's menu lacks the drawer's direction or Ungroup",
    )?;
    let battery = row_named(&lane[2], "battery")?;
    let item_menu = all::<gtk::MenuButton>(battery.upcast_ref())
        .into_iter()
        .next()
        .ok_or_else(|| "  a member has no menu".to_owned())?;
    menu_entry(&item_menu, "Move Out of the Group")?;
    wait_for_model(model)?;
    settle(&window)?;
    ensure(
        list_value(model, keys::MODULES_RIGHT)? == strings(&["group/audio", "battery", "clock"])
            && members(model, "group/audio")? == strings(&["pulseaudio", "backlight"]),
        "  Move Out of the Group didn't put the item after the group",
    )?;
    // Pointing at the group marks its pill in the preview and opens its drawer there.
    let card = row_named(&lane[2], "group/audio")?;
    let motion = controller_of::<gtk::EventControllerMotion>(card.upcast_ref())?;
    motion.emit_by_name::<()>("enter", &[&1.0f64, &1.0f64]);
    let bar = all::<gtk::Box>(&content)
        .into_iter()
        .find(|widget| {
            widget
                .css_classes()
                .iter()
                .any(|class| class.starts_with("st-wb-"))
        })
        .ok_or_else(|| "  no waybar window in the preview".to_owned())?;
    let pill = named(bar.upcast_ref(), "audio")?;
    let outer = pill
        .parent()
        .ok_or_else(|| "  the group's pill has no `widget`".to_owned())?;
    let drawer = all::<gtk::Revealer>(&pill)
        .into_iter()
        .next()
        .ok_or_else(|| "  the drawer has no revealer in the preview".to_owned())?;
    ensure(
        outer.has_css_class("st-bar-marked") && drawer.reveals_child(),
        "  pointing at the group doesn't mark its pill and open its drawer",
    )?;
    let page = page_view(&window).ok_or_else(|| "  no page".to_owned())?;
    let viewport = find::<gtk::Viewport>(page.upcast_ref());
    if let Some(viewport) = viewport {
        viewport.scroll_to(&bar, None);
    }
    run_until(Duration::from_millis(600), || false);
    shoot_both(&window, "groups-ux-preview")?;
    motion.emit_by_name::<()>("leave", &[]);
    ensure(
        !outer.has_css_class("st-bar-marked"),
        "  the mark stays after the pointer left",
    )?;
    // A click on the group's pill beside its items opens its settings: its items and the drawer.
    let pill_click = controller_of::<gtk::GestureClick>(&outer)?;
    pill_click.emit_by_name::<()>("released", &[&1i32, &-1.0f64, &-1.0f64]);
    let dialog = window_titled("Audio")?;
    let said = all_texts(dialog.upcast_ref());
    ensure(
        said.iter()
            .any(|text| text == "Show the others only on hover")
            && said.iter().any(|text| text.contains("Volume")),
        &format!("  the group's settings say {said:?}"),
    )?;
    shoot(&dialog, "groups-ux-settings-light")?;
    dialog.close();
    // Ungroup puts the items back into the lane.
    let card = row_named(&lane[2], "group/audio")?;
    let menu = all::<gtk::MenuButton>(card.upcast_ref())
        .into_iter()
        .next()
        .ok_or_else(|| "  the card has no menu".to_owned())?;
    menu_entry(&menu, "Ungroup")?;
    wait_for_model(model)?;
    ensure(
        list_value(model, keys::MODULES_RIGHT)?
            == strings(&["pulseaudio", "backlight", "battery", "clock"]),
        "  Ungroup didn't put the items back",
    )?;
    window.destroy();
    Ok(())
}
