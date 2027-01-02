// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Buttons that do something again or take it back, rows that change their places, choices with a
//! picture, and options that come and go.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, glib, graphene};
use sway_things_core::theme::Rgb;
use sway_things_ui::choices::{previews, side_by_side, width_of};
use sway_things_ui::places::Thing;
use sway_things_ui::reorder::drag_picture;
use sway_things_ui::small_desktop::{
    PanelButton, PanelColors, PanelLook, PanelPart, PanelTexts, Side,
};
use sway_things_ui::{
    Checklist, Pages, PictureRow, Places, Reorder, Room, Segments, Slider, SmallDesktop, Switch,
    TurnButton, choices, fades_in,
};

use super::item::{card, label, row, section};

/// How long the made-up search takes.
const SEARCH: Duration = Duration::from_secs(4);

fn named(button: TurnButton, name: &str) -> TurnButton {
    button.set_tooltip_text(Some(name));
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    button
}

/// A value with its way back to the default beside the title, once it isn't the default.
fn way_back() -> gtk::Box {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let title = label("Natural scrolling", "st-name");
    let reset = named(TurnButton::back(), "Reset to default");
    reset.add_css_class("flat");
    reset.set_visible(false);
    fades_in(&reset);
    let switch = Switch::new();
    switch.set_valign(gtk::Align::Center);
    switch.update_property(&[gtk::accessible::Property::Label("Natural scrolling")]);
    switch.connect_active_notify(glib::clone!(
        #[weak]
        reset,
        move |switch| reset.set_there(switch.active())
    ));
    reset.connect_clicked(glib::clone!(
        #[weak]
        switch,
        move |_| switch.set_active(false)
    ));
    line.append(&title);
    line.append(&reset);
    line.set_hexpand(true);
    let whole = gtk::Box::new(gtk::Orientation::Horizontal, 24);
    whole.add_css_class("st-row");
    whole.append(&line);
    whole.append(&switch);
    let item = gtk::Box::new(gtk::Orientation::Vertical, 0);
    item.add_css_class("st-item");
    item.append(&whole);
    item
}

/// A search that is started and stopped with the same button.
fn search() -> TurnButton {
    let button = TurnButton::again("Search");
    button.add_css_class("st-heading-button");
    let show = |button: &TurnButton, works: bool| {
        button.set_works(works);
        button.set_text(if works { "Stop" } else { "Search" });
    };
    button.connect_clicked(move |button| {
        let works = !button.works();
        show(button, works);
        if works {
            glib::timeout_add_local_once(
                SEARCH,
                glib::clone!(
                    #[weak]
                    button,
                    move || show(&button, false)
                ),
            );
        }
    });
    button
}

/// The button whose arrow turns, in all its forms.
pub fn turns() -> gtk::Box {
    card(&[
        way_back(),
        row(
            "Take back",
            "It turns back once",
            "",
            &named(TurnButton::back(), "Take Back"),
        ),
        row(
            "Again",
            "The same button without a text",
            "",
            &named(TurnButton::default(), "Search Again"),
        ),
        row(
            "Again, with a text",
            "It turns once with each click",
            "",
            &TurnButton::again("Search Again"),
        ),
        row(
            "Search",
            "It turns as long as the search goes on",
            "",
            &search(),
        ),
    ])
}

fn handle() -> gtk::Image {
    let handle = gtk::Image::from_icon_name("list-drag-handle-symbolic");
    handle.add_css_class("st-dim");
    handle
}

/// Rows that are dragged to another place, one of them higher than the others.
pub fn layouts() -> gtk::Box {
    let list = Reorder::default();
    list.update_property(&[gtk::accessible::Property::Label("Layouts")]);
    for (name, hint) in [
        ("German", ""),
        ("English (US)", ""),
        ("French", "A row with a second line is higher"),
        ("Greek", ""),
    ] {
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        line.set_focusable(true);
        let texts = gtk::Box::new(gtk::Orientation::Vertical, 2);
        texts.set_hexpand(true);
        texts.set_valign(gtk::Align::Center);
        let title = label(name, "st-name");
        title.set_xalign(0.0);
        texts.append(&title);
        if !hint.is_empty() {
            let hint = label(hint, "st-dim");
            hint.set_xalign(0.0);
            texts.append(&hint);
        }
        let variants = gtk::DropDown::from_strings(&["Standard", "No dead keys"]);
        choices(&variants);
        let handle = handle();
        line.append(&handle);
        line.append(&texts);
        line.append(&variants);
        list.append(&line, &handle);
    }
    let card = card(&[]);
    card.add_css_class("sample-movables");
    card.append(&list);
    card
}

/// Two lists with rows that go from one to the other. The others make room while one is dragged.
pub fn between() -> gtk::Box {
    let whole = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    whole.set_homogeneous(true);
    let room = Room::default();
    for (title, names) in [
        ("Left", &["Workspaces", "Window", "Keyboard layout"][..]),
        ("Right", &["Clock", "Battery"]),
    ] {
        let lane = gtk::Box::new(gtk::Orientation::Vertical, 6);
        lane.add_css_class("st-card");
        lane.add_css_class("sample-lane");
        let heading = label(title, "st-dim");
        heading.set_xalign(0.0);
        lane.append(&heading);
        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::None);
        list.update_property(&[gtk::accessible::Property::Label(title)]);
        for name in names {
            list.append(&movable(name, &room));
        }
        lane.append(&list);
        takes_rows(&lane, &list, &room);
        whole.append(&lane);
    }
    whole
}

/// A row that can be dragged to another list.
fn movable(name: &str, room: &Room) -> gtk::ListBoxRow {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    content.append(&handle());
    let title = label(name, "st-name");
    title.set_hexpand(true);
    title.set_xalign(0.0);
    content.append(&title);
    let row = gtk::ListBoxRow::builder().child(&content).build();
    row.add_css_class("st-movable");
    let source = gtk::DragSource::new();
    source.set_actions(gdk::DragAction::MOVE);
    source.connect_prepare(glib::clone!(
        #[weak]
        row,
        #[upgrade_or]
        None,
        move |_, _, _| Some(gdk::ContentProvider::for_value(&row.to_value()))
    ));
    drag_picture(&source, &row);
    room.follow(&source, &row);
    row.add_controller(source);
    row
}

/// Lets rows be dropped onto `lane`, into its `list`.
fn takes_rows(lane: &gtk::Box, list: &gtk::ListBox, room: &Room) {
    let target = gtk::DropTarget::new(gtk::ListBoxRow::static_type(), gdk::DragAction::MOVE);
    target.connect_motion(glib::clone!(
        #[weak]
        lane,
        #[weak]
        list,
        #[strong]
        room,
        #[upgrade_or]
        gdk::DragAction::empty(),
        move |_, x, y| {
            if !room.is_at(&lane, x, y) {
                #[expect(clippy::cast_possible_truncation, reason = "a place in pixels")]
                let point = graphene::Point::new(x as f32, y as f32);
                let middle = lane.compute_point(&list, &point).map(|point| point.y());
                let row = middle.and_then(|y| {
                    #[expect(clippy::cast_possible_truncation, reason = "a place in pixels")]
                    let row = list.row_at_y(y as i32)?;
                    let area = row.compute_bounds(&list)?;
                    Some(row.index() + i32::from(y > area.center().y()))
                });
                room.open(&list, row);
            }
            gdk::DragAction::MOVE
        }
    ));
    target.connect_leave(glib::clone!(
        #[strong]
        room,
        move |_| room.close()
    ));
    target.connect_drop(glib::clone!(
        #[strong]
        room,
        move |_, value, _, _| {
            let Ok(row) = value.get::<gtk::ListBoxRow>() else {
                return false;
            };
            let Some((list, next)) = room.place() else {
                return false;
            };
            if let Some(before) = row.parent().and_downcast::<gtk::ListBox>() {
                before.remove(&row);
            }
            list.insert(&row, next.map_or(-1, |next| next.index()));
            true
        }
    ));
    lane.add_controller(target);
}

/// Choices with one picture and with several.
fn pictures() -> gtk::Box {
    let draw = |names: &'static [(&str, &[&str])]| {
        let titles: Vec<&str> = names.iter().map(|(title, _)| *title).collect();
        let choice = gtk::DropDown::from_strings(&titles);
        choices(&choice);
        let most = names.iter().map(|(_, icons)| icons.len()).max();
        let wide = width_of(most.unwrap_or_default(), 20);
        previews(&choice, wide, move |title| {
            let icons = names.iter().find(|(name, _)| *name == title)?.1;
            let theme = gtk::IconTheme::for_display(&gdk::Display::default()?);
            let icons: Vec<gdk::Paintable> = icons
                .iter()
                .map(|icon| {
                    let direction = gtk::TextDirection::None;
                    let flags = gtk::IconLookupFlags::empty();
                    theme
                        .lookup_icon(icon, &[], 20, 1, direction, flags)
                        .upcast()
                })
                .collect();
            side_by_side(&icons, 20)
        });
        choice
    };
    let one = draw(&[
        ("Folder", &["folder"]),
        ("Text", &["text-x-generic"]),
        ("Without a picture", &[]),
    ]);
    let several = draw(&[
        ("Files", &["folder", "text-x-generic", "user-trash"]),
        ("Places", &["user-home", "user-desktop", "folder"]),
    ]);
    card(&[
        row("Cursor", "A picture before each choice", "", &one),
        row("Icons", "Several of them", "", &several),
    ])
}

/// Values that are longer and shorter than the handle of a slider.
fn numbers() -> gtk::Box {
    let slider = |high: f64, value: f64, unit: &'static str| {
        let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, high, 1.0);
        scale.set_width_request(260);
        scale.set_value(value);
        Slider::new(&scale, move |value| format!("{value:.0}{unit}"))
    };
    card(&[
        row("Opacity", "", "", &slider(100.0, 100.0, " %")),
        row("Delay", "", "", &slider(2000.0, 600.0, " ms")),
        row("Gap", "", "", &slider(20.0, 4.0, "")),
    ])
}

/// Tabs for things that come and go, more than there is room for: the others are in the menu at the
/// end. The page stays the same, only what it says changes.
pub fn many_tabs() -> gtk::Box {
    let names = [
        "All",
        "Laptop keyboard",
        "Extra buttons",
        "Logitech K380",
        "Keyboard with quite a long name",
        "Keypad",
        "Remote control",
        "Sleep button",
        "Video bus",
    ];
    let tabs = Segments::tabs(&names[..1]);
    tabs.set_more("More");
    tabs.set_names(&names, 0);
    let text = label("All", "st-dim");
    text.set_xalign(0.0);
    text.set_margin_top(12);
    let pages = Pages::new(&[text.upcast_ref()]);
    let before = Cell::new(0);
    tabs.connect_picked(glib::clone!(
        #[weak]
        pages,
        move |_, index| {
            let forward = index > before.replace(index);
            pages.renew(forward, || text.set_text(names[index as usize]));
        }
    ));
    let whole = gtk::Box::new(gtk::Orientation::Vertical, 0);
    whole.set_halign(gtk::Align::Start);
    whole.set_size_request(480, -1);
    whole.append(&tabs);
    whole.append(&pages);
    whole
}

/// What a panel shows, in an order of one's own.
fn picked_in_order() -> gtk::Box {
    let offered = [
        ("title", "Title"),
        ("dnd", "Do Not Disturb"),
        ("notifications", "Notifications"),
        ("player", "Media player"),
        ("volume", "Volume"),
        ("brightness", "Brightness"),
    ]
    .map(|(id, name)| (id.to_owned(), name.to_owned()));
    let list = Checklist::new(&offered);
    list.show(&offered[..3]);
    let whole = card(&[]);
    whole.add_css_class("sample-movables");
    whole.append(&list);
    whole
}

/// The buttons of a panel: those below the line fold out.
fn picked_in_two_parts() -> gtk::Box {
    let offered = [
        ("wifi", "Wi-Fi"),
        ("bluetooth", "Bluetooth"),
        ("sound", "Sound"),
        ("dnd", "Do Not Disturb"),
        ("microphone", "Microphone"),
        ("awake", "Keep awake"),
        ("region", "Screenshot of an area"),
        ("display", "Screenshot of the screen"),
        ("settings", "Sway Things"),
    ]
    .map(|(id, name)| (id.to_owned(), name.to_owned()));
    let list = Checklist::divided(&offered, "more");
    let mut picked = offered[..7].to_vec();
    picked.insert(4, ("more".to_owned(), "More controls".to_owned()));
    list.show(&picked);
    let whole = card(&[]);
    whole.add_css_class("sample-movables");
    whole.append(&list);
    whole
}

/// The parts of the panel, with their names.
const PARTS: [(PanelPart, &str); 7] = [
    (PanelPart::Buttons, "Buttons"),
    (PanelPart::Title, "Title and Clear All"),
    (PanelPart::Notifications, "Notifications"),
    (PanelPart::Quiet, "Do Not Disturb"),
    (PanelPart::Player, "Media player"),
    (PanelPart::Volume, "Volume"),
    (PanelPart::Brightness, "Brightness"),
];

/// The look and the texts of the sample panel.
fn sample_panel() -> (PanelLook, PanelTexts) {
    let button = |icon: &'static str, name: &str, on: bool| PanelButton {
        icon: Some(icon),
        name: name.to_owned(),
        on,
    };
    let look = PanelLook {
        side: Side::Right,
        slides: true,
        width: 280,
        parts: vec![
            PanelPart::Buttons,
            PanelPart::Title,
            PanelPart::Notifications,
        ],
        first: vec![
            button("network-wireless-symbolic", "Wi-Fi", true),
            button("bluetooth-active-symbolic", "Bluetooth", true),
            button("audio-volume-high-symbolic", "Sound", true),
            button("notifications-disabled-symbolic", "Do Not Disturb", false),
        ],
        more: vec![
            button("audio-input-microphone-symbolic", "Microphone", true),
            button("weather-clear-symbolic", "Keep Awake", false),
            button("edit-cut-symbolic", "Screenshot Area", false),
        ],
        colors: PanelColors {
            background: Rgb::from_u8(0x20, 0x20, 0x24),
            text: Rgb::from_u8(0xf4, 0xf4, 0xf5),
            highlight: Rgb::from_u8(0x28, 0x55, 0x77),
        },
        corners: 10,
    };
    let words = PanelTexts {
        bell: "Open or close the panel".to_owned(),
        more: "More controls".to_owned(),
        title: "Notifications".to_owned(),
        clear: "Clear All".to_owned(),
        quiet: "Do Not Disturb".to_owned(),
        song: (
            "Moonlight Sonata".to_owned(),
            "Ludwig van Beethoven".to_owned(),
        ),
        notifications: [
            ("Backup finished", "All files are saved."),
            ("Lunch at 12:30", "In 10 minutes"),
        ]
        .map(|(title, text)| (title.to_owned(), text.to_owned()))
        .to_vec(),
    };
    (look, words)
}

/// The notification panel on a small desktop, with a switch for the slide, the sides, the width and
/// what is on it.
fn panel_on_a_desktop() -> gtk::Box {
    let (look, words) = sample_panel();
    let desktop = SmallDesktop::new("Tue 29 Dec, 14:20", words, &look);
    desktop.set_open(true);
    let open = gtk::Button::with_label("Close Panel");
    let say = |open: &gtk::Button, is_open: bool| {
        open.set_label(if is_open { "Close Panel" } else { "Open Panel" });
    };
    desktop.connect_asked(glib::clone!(
        #[weak]
        open,
        move |is_open| say(&open, is_open)
    ));
    open.connect_clicked(glib::clone!(
        #[weak]
        desktop,
        move |open| {
            desktop.set_open(!desktop.is_open());
            say(open, desktop.is_open());
        }
    ));
    let whole = panel_settings(&desktop, look, &open);
    let place = gtk::Box::new(gtk::Orientation::Vertical, 0);
    place.add_css_class("sample-places");
    place.append(&desktop);
    whole.prepend(&place);
    whole
}

/// The card below `desktop` that changes the `look` of its panel, with `open` in its first row.
fn panel_settings(desktop: &SmallDesktop, look: PanelLook, open: &gtk::Button) -> gtk::Box {
    let look = Rc::new(RefCell::new(look));
    let slides = Switch::new();
    slides.set_active(true);
    let places = Segments::new(&["Left", "Top", "Bottom", "Right"]);
    places.show(Some(3));
    slides.connect_active_notify(glib::clone!(
        #[weak]
        desktop,
        #[strong]
        look,
        move |slides| {
            look.borrow_mut().slides = slides.active();
            desktop.show_look(&look.borrow());
        }
    ));
    let widths = Segments::new(&["Narrow", "Usual", "Wide"]);
    widths.show(Some(1));
    widths.connect_picked(glib::clone!(
        #[weak]
        desktop,
        #[strong]
        look,
        move |_, at| {
            look.borrow_mut().width = [200, 280, 400].get(at as usize).copied().unwrap_or(280);
            desktop.show_look(&look.borrow());
        }
    ));
    let parts = Checklist::new(&PARTS.map(|(_, name)| (name.to_owned(), name.to_owned())));
    parts.show(
        &["Buttons", "Title and Clear All", "Notifications"]
            .map(|name| (name.to_owned(), name.to_owned())),
    );
    parts.connect_changed(glib::clone!(
        #[weak]
        desktop,
        #[strong]
        look,
        move |picked| {
            let part = |name: &String| PARTS.iter().find(|(_, one)| one == name);
            look.borrow_mut().parts = picked.iter().filter_map(part).map(|(id, _)| *id).collect();
            desktop.show_look(&look.borrow());
        }
    ));
    places.connect_picked(glib::clone!(
        #[weak]
        desktop,
        move |_, at| {
            let all = [Side::Left, Side::Top, Side::Bottom, Side::Right];
            look.borrow_mut().side = all.get(at as usize).copied().unwrap_or_default();
            desktop.show_look(&look.borrow());
        }
    ));
    let whole = card(&[
        row("This is how the panel looks and moves", "", "", open),
        row("Slides in and out", "From the side it is on", "", &slides),
        row("Position", "", "", &places),
        row("Width", "", "", &widths),
        row(
            "Widgets",
            "What the panel shows, from the top",
            "",
            &gtk::Box::default(),
        ),
    ]);
    whole.append(&parts);
    whole
}

/// An option that comes and goes, such as a mode that only the device can choose.
fn comes_and_goes() -> gtk::Box {
    let steps = Segments::new(&["Off", "Auto", "1", "2"]);
    steps.offer(1, false);
    let switch = Switch::new();
    switch.connect_active_notify(glib::clone!(
        #[weak]
        steps,
        move |switch| {
            steps.offer(1, switch.active());
            steps.show(Some(usize::from(switch.active())));
        }
    ));
    card(&[
        row("Keyboard light", "", "", &steps),
        row("Auto", "As if it was chosen on the keyboard", "", &switch),
    ])
}

/// Which workspace is on which display.
fn workspaces(displays: &[&str]) -> gtk::Box {
    let things: Vec<Thing> = (1..=10)
        .map(|number| Thing {
            id: number.to_string(),
            text: number.to_string(),
            detail: match number {
                1 if displays.len() > 2 => "web".to_owned(),
                5 if displays.len() > 2 => "mail".to_owned(),
                _ => String::new(),
            },
            label: format!("Workspace {number}"),
            place: (number - 1) % displays.len(),
        })
        .collect();
    let places = Places::new();
    places.set_hint("Click to send it to the next display, or drag it");
    let names: Vec<String> = displays.iter().map(|&name| name.to_owned()).collect();
    places.show(&names, &things);
    let whole = card(&[]);
    whole.add_css_class("sample-places");
    whole.append(&places);
    whole
}

/// A bar as a picture: `look` is the class of its colors, `parts` what it shows at the start, in the
/// center and at the end.
fn sample_bar(look: &str, parts: [&str; 3]) -> gtk::CenterBox {
    let [start, center, end] = parts.map(|text| gtk::Label::new(Some(text)));
    let bar = gtk::CenterBox::new();
    bar.add_css_class("sample-past");
    bar.add_css_class(look);
    bar.set_start_widget(Some(&start));
    bar.set_center_widget(Some(&center));
    bar.set_end_widget(Some(&end));
    bar
}

/// Bars used before, to go back to one: the usual ones, one with long texts, one whose picture isn't
/// there yet, and one that can't be used.
fn bars_used_before() -> gtk::Box {
    let list = card(&[]);
    let end = "Volume 42 %   Wi-Fi   Battery 87 %";
    let rows = [
        (
            "Until today, 14:05",
            "Waybar, 9 items",
            Some(sample_bar("dark", ["1  2  3", "Fri 1 Jan  14:05", end])),
        ),
        (
            "Until yesterday, 22:31",
            "Waybar, 12 items",
            Some(sample_bar("islands", ["1  2", "22:31", end])),
        ),
        (
            "Until December 24, 2026, 09:12",
            "swaybar",
            Some(sample_bar("light", ["1  2  3  4", "", "2026-12-24 09:12"])),
        ),
        (
            "Until Wednesday, December 23, 2026, 23:48, when the displays changed",
            "Waybar, 31 items, with a stylesheet of your own at the left edge of two displays",
            Some(sample_bar("dark", ["1", "A window title", end])),
        ),
        (
            "Until December 20, 2026, 17:40",
            "Its picture isn't there yet",
            None,
        ),
        (
            "Until December 18, 2026, 08:02",
            "Can't be used now",
            Some(sample_bar("dark", ["1  2  3", "08:02", end])),
        ),
    ];
    let usable = rows.len() - 1;
    for (index, (title, text, picture)) in rows.into_iter().enumerate() {
        let restore = gtk::Button::with_label("Restore");
        let row = PictureRow::new(title, text, &restore);
        if let Some(picture) = picture {
            row.set_picture(&picture);
        }
        row.set_sensitive(index < usable);
        list.append(&row);
    }
    list
}

/// The sections of the page of the controls.
pub fn sections() -> [gtk::Box; 12] {
    [
        section("Again, and back", &[turns().upcast_ref()]),
        section(
            "Workspaces on displays",
            &[
                workspaces(&["Samsung", "Built-in"]).upcast_ref(),
                workspaces(&["Samsung", "Dell", "Built-in"]).upcast_ref(),
            ],
        ),
        section("Rows in an order", &[layouts().upcast_ref()]),
        section("From one list to another", &[between().upcast_ref()]),
        section(
            "Some of several, in an order",
            &[picked_in_order().upcast_ref()],
        ),
        section(
            "Some of several, in two parts",
            &[picked_in_two_parts().upcast_ref()],
        ),
        section(
            "The notification panel on a small desktop",
            &[panel_on_a_desktop().upcast_ref()],
        ),
        section(
            "What is on the keys",
            &[super::keyboards::keyboards().upcast_ref()],
        ),
        section(
            "An option that comes and goes",
            &[comes_and_goes().upcast_ref()],
        ),
        section("Choices with pictures", &[pictures().upcast_ref()]),
        section(
            "Things known by how they look",
            &[bars_used_before().upcast_ref()],
        ),
        section("Long and short values", &[numbers().upcast_ref()]),
    ]
}
