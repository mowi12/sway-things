// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The components of `sway-things-ui`: a switch and a button that wait for an answer, whichever
//! way it goes and whenever it comes, and stylesheets without errors.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::*;
use gtk::gdk;
use gtk::glib::translate::IntoGlib as _;
use sway_things_core::command::Color;
use sway_things_ui::ask::{Question, Weight, ask, choose, tell};
use sway_things_ui::code::Language;
use sway_things_ui::color_code::Format;
use sway_things_ui::color_picker;
use sway_things_ui::date;
use sway_things_ui::font_picker;
use sway_things_ui::key_picture::{KeyText, PictureKey};
use sway_things_ui::loupe::{self, Loupe, Picture, Screen};
use sway_things_ui::message::{Kind, Placement};
use sway_things_ui::name;
use sway_things_ui::number::{Names, number};
use sway_things_ui::places::Thing;
use sway_things_ui::shelf;
use sway_things_ui::sidebar::Group;
use sway_things_ui::style::{ROOT, Sheet};
use sway_things_ui::tile;
use sway_things_ui::tokens::Wishes;
use sway_things_ui::{
    Check, Checklist, Code, ColorPicker, DatePicker, Field, Folding, FontPicker, Glyph, KeyPicture,
    Message, Meter, Pages, Password, PictureRow, Pinned, Places, Radio, Reorder, Room, Scene,
    Search, Segments, Shelf, Shortcut, Sidebar, Slider, Swap, TurnButton, Unfold, WaitButton,
    choices, copy_button, glyph, reveal, tabs,
};

/// Long enough for every movement to end.
const ARRIVES: Duration = Duration::from_secs(5);

/// A window with `child`, shown. The window is large, as sway makes it, and the child has the size
/// it asks for.
fn shown(child: &impl IsA<gtk::Widget>) -> Result<gtk::Window, String> {
    let window = gtk::Window::new();
    let corner = gtk::Box::new(gtk::Orientation::Vertical, 0);
    corner.set_halign(gtk::Align::Start);
    corner.set_valign(gtk::Align::Start);
    corner.append(child);
    window.set_child(Some(&corner));
    window.set_default_size(1200, 700);
    window.present();
    settle(&window)?;
    Ok(window)
}

/// Runs `check` with animations on, and switches them off again. Broadway without a browser draws
/// one frame a second, so nothing that moves can be checked there.
fn animated(check: impl FnOnce() -> Outcome) -> Outcome {
    let display = gtk::gdk::Display::default().ok_or("  no display")?;
    if display.type_().name() == "GdkBroadwayDisplay" {
        eprintln!("skipped on Broadway: a check of what moves");
        return Ok(());
    }
    let settings = gtk::Settings::default().ok_or("  no GTK settings")?;
    settings.set_gtk_enable_animations(true);
    let outcome = check();
    settings.set_gtk_enable_animations(false);
    outcome
}

/// Without an accessibility service (`GTK_A11Y=test`) an announcement is dropped. GTK's own
/// function ends the program then, once the widget's context is realized, as after a moment on
/// the screen.
fn check_announce() -> Outcome {
    let button = gtk::Button::with_label("Copy");
    let window = shown(&button)?;
    button.grab_focus();
    run_until(Duration::from_millis(700), || false);
    sway_things_ui::announce(
        &button,
        "Copied",
        gtk::AccessibleAnnouncementPriority::Medium,
    );
    window.destroy();
    Ok(())
}

/// What a switch says: wanted, confirmed, waiting.
fn says(switch: &Switch) -> (bool, bool, bool) {
    (switch.active(), switch.state(), switch.waiting())
}

fn is(switch: &Switch, expected: (bool, bool, bool), when: &str) -> Outcome {
    let found = says(switch);
    ensure(
        found == expected,
        &format!("{when}: (wanted, confirmed, waiting) is {found:?}, not {expected:?}"),
    )
}

/// A switch whose changes are answered by the test, with what it asked for.
fn asking() -> (Switch, Rc<RefCell<Vec<bool>>>) {
    let switch = Switch::new();
    let asked: Rc<RefCell<Vec<bool>>> = Rc::default();
    let list = Rc::clone(&asked);
    switch.connect_state_set(move |_, on| {
        list.borrow_mut().push(on);
        glib::Propagation::Stop
    });
    (switch, asked)
}

fn check_instant() -> Outcome {
    let switch = Switch::new();
    let window = shown(&switch)?;
    let role = gtk::test_accessible_has_role(&switch, gtk::AccessibleRole::Switch);
    ensure(role, "it isn't a switch for screen readers")?;
    ensure(switch.activate(), "it can't be activated")?;
    is(&switch, (true, true, false), "without a handler")?;
    ensure(
        switch.state_flags().contains(gtk::StateFlags::CHECKED),
        "it isn't :checked while it is on",
    )?;
    window.destroy();
    Ok(())
}

/// A change the system makes on its own: the switch waits for it without asking for it, and a
/// click asks for the opposite.
fn check_expected() -> Outcome {
    let (switch, asked) = asking();
    let window = shown(&switch)?;
    switch.expect(true);
    is(&switch, (true, false, true), "while the system turns it on")?;
    ensure(asked.borrow().is_empty(), "it asked for the change itself")?;
    switch.set_state(true);
    is(&switch, (true, true, false), "once it is on")?;
    switch.set_state(false);
    switch.expect(true);
    switch.activate();
    ensure(*asked.borrow() == [false], "a click didn't ask for off")?;
    window.destroy();
    Ok(())
}

fn check_answers() -> Outcome {
    let (switch, asked) = asking();
    let window = shown(&switch)?;
    switch.activate();
    is(&switch, (true, false, true), "after a click")?;
    ensure(
        switch.has_css_class("waiting"),
        "it doesn't look like it waits",
    )?;
    ensure(
        !switch.state_flags().contains(gtk::StateFlags::CHECKED),
        "it looks on before the system confirmed it",
    )?;
    switch.set_state(true);
    is(&switch, (true, true, false), "after the answer")?;
    // A failure answers with what it was before.
    switch.activate();
    switch.set_state(true);
    is(&switch, (true, true, false), "after a failure")?;
    // A second click takes it back, and the answer still counts.
    switch.activate();
    switch.activate();
    is(&switch, (true, true, true), "after a second click")?;
    switch.set_state(false);
    is(
        &switch,
        (false, false, false),
        "after an answer that came too late",
    )?;
    ensure(
        *asked.borrow() == [true, false, false, true],
        &format!("it asked for {:?}", asked.borrow()),
    )?;
    window.destroy();
    Ok(())
}

/// It moves while it waits, whatever is clicked meanwhile, and asks for no frame once it rests.
fn check_moves() -> Outcome {
    animated(|| {
        let (switch, _) = asking();
        let window = shown(&switch)?;
        ensure(
            !switch.is_moving(),
            "it asks for frames before anything happened",
        )?;
        switch.activate();
        ensure(switch.is_moving(), "it doesn't move after a click")?;
        run_until(Duration::from_millis(400), || false);
        ensure(switch.is_moving(), "the ring stands still")?;
        for _ in 0..7 {
            switch.activate();
            run_until(Duration::from_millis(30), || false);
        }
        switch.set_state(true);
        ensure(
            run_until(ARRIVES, || !switch.is_moving()),
            "it asks for frames without end after the answer",
        )?;
        is(&switch, (true, true, false), "at rest")?;
        // Away and back while it waits.
        switch.activate();
        window.set_visible(false);
        run_until(Duration::from_millis(50), || false);
        switch.set_state(false);
        window.set_visible(true);
        settle(&window)?;
        ensure(
            run_until(ARRIVES, || !switch.is_moving()),
            "it never rests after its window was hidden",
        )?;
        window.destroy();
        Ok(())
    })
}

fn check_button() -> Outcome {
    animated(|| {
        let button = WaitButton::new("Connect");
        let clicks = Rc::new(Cell::new(0));
        let count = Rc::clone(&clicks);
        button.connect_clicked(move |_| count.set(count.get() + 1));
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        row.append(&button);
        let window = shown(&row)?;
        let width = button.width();
        button.begin();
        run_until(Duration::from_millis(600), || false);
        ensure(
            button.width() == width,
            &format!(
                "its width went from {width} to {} while it waits",
                button.width()
            ),
        )?;
        ensure(button.is_moving(), "the ring stands still")?;
        button.emit_clicked();
        ensure(clicks.get() == 1, "it can't be clicked while it waits")?;
        button.finish("Disconnect");
        ensure(
            run_until(ARRIVES, || !button.is_moving()),
            "it asks for frames without end after the work",
        )?;
        settle(&window)?;
        ensure(
            button.width() > width,
            "it has no room for the longer label",
        )?;
        window.destroy();
        Ok(())
    })
}

/// A wait that began before the control was on screen shows once it is, like a VPN that already
/// connects when its page opens.
fn check_shown_later() -> Outcome {
    animated(|| {
        let (switch, _) = asking();
        switch.activate();
        let button = WaitButton::new("Connect");
        button.begin();
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.append(&switch);
        column.append(&button);
        let window = shown(&column)?;
        ensure(switch.is_moving(), "the switch doesn't show that it waits")?;
        ensure(button.is_moving(), "the button doesn't show that it waits")?;
        window.destroy();
        Ok(())
    })
}

/// A message unfolds below its control, can't be reached while it is folded away, and gives the
/// focus back when it is closed.
/// A long command breaks its lines and takes the height it needs from the start, also in a narrow
/// place, and asks for one line where there is room.
fn check_long_command() -> Outcome {
    let names = copy_button::Names {
        copy: "Copy".to_owned(),
        copied: "Copied".to_owned(),
    };
    let text = "sudo systemctl enable --now some-service.socket another-service.socket";
    let code = Code::new("Command", text, Language::Command, names);
    let window = gtk::Window::new();
    window.set_child(Some(&code));
    let high = |width| code.measure(gtk::Orientation::Vertical, width).0;
    let (_, wide, ..) = code.measure(gtk::Orientation::Horizontal, -1);
    ensure(high(wide) >= 32, &format!("  {} px high", high(wide)))?;
    ensure(
        high(wide / 3) > high(wide) + 20,
        &format!(
            "  {} px where it is narrow, {} px else",
            high(wide / 3),
            high(wide)
        ),
    )?;
    window.set_child(None::<&gtk::Widget>);
    window.destroy();
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    column.append(&code);
    column.set_size_request(wide / 3, -1);
    column.set_halign(gtk::Align::Start);
    code.set_hexpand(false);
    let window = shown(&column)?;
    ensure(
        code.height() >= high(code.width()),
        &format!("  gets {} px of {}", code.height(), high(code.width())),
    )?;
    let view = all::<gtk::TextView>(code.upcast_ref())
        .into_iter()
        .next()
        .ok_or("  no text")?;
    let last = view.iter_location(&view.buffer().end_iter());
    ensure(
        last.y() > 0 && last.y() + last.height() <= view.height(),
        &format!(
            "  the last line ends at {} of {} px",
            last.y() + last.height(),
            view.height()
        ),
    )?;
    window.destroy();
    Ok(())
}

/// A click on the title says that the user did it, and what is folded away can't be reached.
fn check_folding() -> Outcome {
    animated(|| {
        let inside = gtk::Button::with_label("Inside");
        let folding = Folding::new("Details", &inside);
        let turned = Rc::new(RefCell::new(Vec::new()));
        let heard = Rc::clone(&turned);
        folding.connect_turned(move |_, open, by_user| heard.borrow_mut().push((open, by_user)));
        let window = shown(&folding)?;
        ensure(!folding.is_open(), "  details start unfolded")?;
        ensure(!inside.is_mapped(), "  what is folded away can be reached")?;
        folding.head().emit_clicked();
        ensure(
            folding.is_open() && inside.is_mapped(),
            "  a click doesn't unfold it",
        )?;
        folding.set_open_at_once(false);
        ensure(
            !folding.is_open() && !inside.is_mapped(),
            "  it still folds, although it should be folded at once",
        )?;
        folding.set_open(false);
        ensure(
            *turned.borrow() == [(true, true), (false, false)],
            &format!("  it said {:?}", turned.borrow()),
        )?;
        ensure(
            Folding::section("Pointer", &gtk::Label::new(None)).is_open(),
            "  a section starts folded",
        )?;
        window.destroy();
        Ok(())
    })
}

/// A window that closes is freed with everything in it: no component holds on to it.
fn check_windows_go() -> Outcome {
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.1);
    let parts: [(&str, gtk::Widget); 6] = [
        (
            "a message",
            Message::new(Kind::Error, Placement::Row, "Gone").upcast(),
        ),
        ("a wait button", WaitButton::new("Connect").upcast()),
        (
            "a slider",
            Slider::new(&scale, |value| format!("{value:.2}")).upcast(),
        ),
        ("a password", Password::new().upcast()),
        (
            "an unfolding part",
            Unfold::new(&gtk::Label::new(Some("More"))).upcast(),
        ),
        (
            "a folding part",
            Folding::new("Details", &gtk::Label::new(Some("More"))).upcast(),
        ),
    ];
    drop(scale);
    for (name, part) in parts {
        let window = shown(&part)?;
        drop(part);
        let gone = window.downgrade();
        window.destroy();
        drop(window);
        ensure(
            run_until(ARRIVES, || gone.upgrade().is_none()),
            &format!("  a window with {name} stays after it closed"),
        )?;
    }
    Ok(())
}

fn check_message() -> Outcome {
    animated(|| {
        let button = gtk::Button::with_label("Connect");
        let message = Message::new(Kind::Error, Placement::Row, "");
        message.set_closable("Dismiss");
        message.set_about(&button);
        let dismissed = Rc::new(Cell::new(0));
        let count = Rc::clone(&dismissed);
        message.connect_dismissed(move |_| count.set(count.get() + 1));
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.append(&button);
        column.append(&message);
        column.set_valign(gtk::Align::Start);
        let window = shown(&column)?;
        button.grab_focus();
        ensure(message.height() == 0, "it takes room while it is closed")?;
        window.child_focus(gtk::DirectionType::TabForward);
        let inside = |window: &gtk::Window| {
            gtk::prelude::GtkWindowExt::focus(window)
                .is_some_and(|focus| focus.is_ancestor(&message))
        };
        ensure(!inside(&window), "Tab reaches it while it is closed")?;

        message.say(Kind::Warning, "The password is wrong.");
        ensure(message.is_moving(), "it doesn't unfold")?;
        ensure(
            run_until(ARRIVES, || !message.is_moving()),
            "it never ends to unfold",
        )?;
        settle(&window)?;
        ensure(message.height() > 0, "it has no height once it is open")?;
        ensure(
            message.has_css_class("warning") && !message.has_css_class("error"),
            "it keeps the class of its old kind",
        )?;

        button.grab_focus();
        window.child_focus(gtk::DirectionType::TabForward);
        ensure(inside(&window), "Tab doesn't reach its button")?;
        let close = gtk::prelude::GtkWindowExt::focus(&window).ok_or("  nothing has the focus")?;
        close.activate();
        ensure(
            run_until(ARRIVES, || !message.open() && !message.is_moving()),
            "its button doesn't close it",
        )?;
        settle(&window)?;
        ensure(dismissed.get() == 1, "it doesn't say that it was closed")?;
        ensure(message.height() == 0, "it keeps its room")?;
        ensure(button.is_focus(), "the focus is lost with it")?;
        window.destroy();
        Ok(())
    })
}

/// The highlight of the options reaches the picked one, also after the options were hidden.
fn check_segments() -> Outcome {
    animated(|| {
        let segments = Segments::new(&["Top", "Bottom", "Hidden"]);
        let heard = Rc::new(RefCell::new(Vec::new()));
        let list = Rc::clone(&heard);
        segments.connect_picked(move |_, index| list.borrow_mut().push(index));
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.append(&segments);
        let window = shown(&column)?;
        let highlight = segments.first_child().ok_or("  no highlight")?;
        let arrived = |button: Option<gtk::Widget>| {
            let button = button.and_then(|button| button.compute_bounds(&segments));
            let highlight = highlight.compute_bounds(&segments);
            button.zip(highlight).is_some_and(|(button, highlight)| {
                (button.x() - highlight.x()).abs() < 8.0
                    && (button.width() - highlight.width()).abs() < 16.0
            })
        };
        segments.pick(2);
        ensure(segments.is_moving(), "the highlight doesn't move")?;
        ensure(
            run_until(ARRIVES, || !segments.is_moving()),
            "the highlight never rests",
        )?;
        settle(&window)?;
        ensure(arrived(segments.last_child()), "it isn't at the last one")?;
        segments.set_visible(false);
        run_until(Duration::from_millis(50), || false);
        segments.set_visible(true);
        settle(&window)?;
        segments.pick(0);
        ensure(segments.is_moving(), "it doesn't move after it was hidden")?;
        ensure(
            run_until(ARRIVES, || !segments.is_moving()),
            "it never rests after it was hidden",
        )?;
        settle(&window)?;
        ensure(
            arrived(highlight.next_sibling()),
            "it isn't at the first one",
        )?;
        segments.pick(0);
        ensure(*heard.borrow() == [2, 0], "it doesn't say what is picked")?;
        // What is set is shown without telling anybody, also if it is none of them.
        segments.show(Some(1));
        ensure(segments.picked() == Some(1), "it doesn't show what is set")?;
        segments.show(None);
        ensure(segments.picked().is_none(), "one stays picked")?;
        ensure(
            all::<gtk::ToggleButton>(segments.upcast_ref())
                .iter()
                .all(|button| !button.is_active()),
            "one stays pressed",
        )?;
        run_until(ARRIVES, || !segments.is_moving());
        if let Some(first) = segments.option(0) {
            first.set_visible(false);
        }
        segments.show(Some(2));
        settle(&window)?;
        ensure(
            arrived(segments.last_child()),
            "it isn't at its place at once",
        )?;
        ensure(*heard.borrow() == [2, 0], "it says what it only shows")?;
        segments.pick(1);
        ensure(
            *heard.borrow() == [2, 0, 1],
            "it no longer says what is picked",
        )?;
        window.destroy();
        Ok(())
    })
}

/// The tag of a meter goes from edge to edge.
fn check_tag() -> Outcome {
    let meter = Meter::new();
    meter.set_width_request(300);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    column.append(&meter);
    let window = shown(&column)?;
    let mut before = -1.0;
    for part in [0.0, 0.5, 0.95, 1.0] {
        meter.set(part, "Photos");
        wait_for_paint(&window)?;
        let tag = meter
            .last_child()
            .and_then(|tag| tag.compute_bounds(&meter))
            .ok_or("  no tag")?;
        let way = f64::from(meter.width()) - f64::from(tag.width());
        ensure(
            (f64::from(tag.x()) - way * part).abs() <= 1.0 && tag.x() > before,
            &format!("at {part} the tag is at {} of {way}", tag.x()),
        )?;
        before = tag.x();
    }
    window.destroy();
    Ok(())
}

/// The buttons of a number change it, go on while they are held and stop at its limits.
fn check_number() -> Outcome {
    let field = gtk::SpinButton::with_range(0.0, 60.0, 1.0);
    field.set_value(58.0);
    let names = Names {
        less: "Less",
        more: "More",
    };
    let whole = number(&field, names);
    let window = shown(&whole)?;
    let more = whole.last_child().ok_or("  no button")?;
    let less = more.prev_sibling().ok_or("  no second button")?;
    ensure(more.activate(), "the button does nothing")?;
    ensure(
        run_until(ARRIVES, || field.value_as_int() == 59),
        "a click isn't one step",
    )?;
    less.set_state_flags(gtk::StateFlags::ACTIVE, false);
    ensure(
        run_until(ARRIVES, || field.value() < 56.0),
        "it doesn't go on while the button is held",
    )?;
    less.unset_state_flags(gtk::StateFlags::ACTIVE);
    let stopped = field.value_as_int();
    run_until(Duration::from_millis(300), || false);
    ensure(field.value_as_int() == stopped, "it goes on after that")?;
    field.set_value(60.0);
    ensure(!more.is_sensitive(), "there is more than the most")?;
    ensure(less.is_sensitive(), "there is no way back")?;
    window.destroy();
    Ok(())
}

/// The mark of a slider holds a handle that is dragged over it, and every step next to it can still
/// be reached. The keys don't feel it.
fn check_mark() -> Outcome {
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, -1.0, 1.0, 0.05);
    scale.set_width_request(200);
    let slider = Slider::new(&scale, |value| format!("{value:.2}"));
    slider.set_mark(0.0);
    let window = shown(&slider)?;
    for (scroll, to, expected) in [
        (gtk::ScrollType::Jump, 0.04, 0),
        (gtk::ScrollType::Jump, -0.04, 0),
        (gtk::ScrollType::Jump, 0.9, 90),
        (gtk::ScrollType::StepForward, 0.05, 5),
    ] {
        scale.set_value(0.8);
        scale.emit_by_name::<bool>("change-value", &[&scroll, &to]);
        let found = (scale.value() * 100.0).round();
        ensure(
            (found - f64::from(expected)).abs() < 0.5,
            &format!("{scroll:?} to {to} ends at {found} hundredths, not {expected}"),
        )?;
    }
    scale.set_value(0.5);
    let wheel =
        controller::<gtk::EventControllerScroll>(&slider).ok_or("  it doesn't hear the wheel")?;
    let notch = || wheel.emit_by_name::<bool>("scroll", &[&0.0_f64, &-1.0_f64]);
    let own = controller::<gtk::EventControllerScroll>(&scale);
    ensure(
        own.is_none_or(|own| own.propagation_phase() == gtk::PropagationPhase::None),
        "GTK's own handler hears the wheel",
    )?;
    // GTK gives a new window's focus to the first widget that takes it, here the slider.
    gtk::prelude::GtkWindowExt::set_focus(&window, gtk::Widget::NONE);
    ensure(!scale.is_focus(), "  it keeps the focus")?;
    ensure(
        !notch() && (scale.value() - 0.5).abs() < 1e-6,
        "without the focus, the wheel doesn't go on to the page",
    )?;
    scale.grab_focus();
    ensure(run_until(ARRIVES, || scale.is_focus()), "  it has no focus")?;
    notch();
    ensure(
        (scale.value() - 0.55).abs() < 1e-6,
        "a notch of the wheel isn't one step",
    )?;
    let mut reached = std::collections::BTreeSet::new();
    for thousandth in -1000..=1000 {
        let to = f64::from(thousandth) / 1000.0;
        scale.emit_by_name::<bool>("change-value", &[&gtk::ScrollType::Jump, &to]);
        reached.insert(format!("{:.2}", scale.value() + 0.0));
    }
    ensure(
        reached.len() == 41,
        &format!("dragging reaches {} of 41 steps", reached.len()),
    )?;
    window.destroy();
    Ok(())
}

/// The parts of a widget, with itself.
fn parts(widget: &impl IsA<gtk::Widget>) -> Vec<gtk::Widget> {
    let mut parts = vec![widget.clone().upcast()];
    let mut child = widget.as_ref().first_child();
    while let Some(part) = child {
        parts.extend(self::parts(&part));
        child = part.next_sibling();
    }
    parts
}

/// The parts of `widget` of one type, in their order.
fn with_type<T: IsA<gtk::Widget>>(widget: &impl IsA<gtk::Widget>) -> Vec<T> {
    let parts = parts(widget).into_iter();
    parts.filter_map(|part| part.downcast().ok()).collect()
}

/// The parts of `widget` of one type that have a class, in their order.
fn with_class<T: IsA<gtk::Widget>>(widget: &impl IsA<gtk::Widget>, class: &str) -> Vec<T> {
    parts(widget)
        .into_iter()
        .filter(|part| part.has_css_class(class))
        .filter_map(|part| part.downcast().ok())
        .collect()
}

/// A color is picked with a click or typed, what is no color changes nothing, and the one from
/// before is a click away.
fn check_color_picker() -> Outcome {
    let (red, blue) = (Color::rgb(0xd0, 0x20, 0x20), Color::rgb(0x20, 0x40, 0xd0));
    let names = color_picker::Names {
        shade: "Shade",
        hue: "Hue",
        opacity: "Opacity",
        code: "Code",
        before: "Before",
        copy: "Copy",
        copied: "Copied",
        format: "Format",
        screen: "From the Screen",
    };
    let picker = ColorPicker::new(names, &[("Red", red)], blue);
    let told: Rc<RefCell<Vec<Color>>> = Rc::default();
    let list = Rc::clone(&told);
    picker.connect_changed(move |color| list.borrow_mut().push(color));
    let button = color_picker::color_button(&picker, "Color");
    let window = shown(&button)?;
    button.popup();
    settle(&picker)?;
    let samples = with_class::<gtk::Button>(&picker, "st-sample");
    let [ready, before] = samples.as_slice() else {
        return Err(format!("  {} colors to click", samples.len()));
    };
    let code = with_class::<gtk::Entry>(&picker, "st-code");
    let code = code.first().ok_or("  no field for the code")?;
    let formats = parts(&picker)
        .into_iter()
        .find_map(|part| part.downcast::<Segments>().ok())
        .ok_or("  no choice of the format")?;
    formats.pick(1);
    ensure(code.text() == "rgb(32, 64, 208)", "it isn't written as RGB")?;
    let says = || with_type::<Swap>(&button).first().map(Swap::text);
    ensure(
        says().as_deref() == Some("rgb(32, 64, 208)"),
        "the button writes it in another way",
    )?;
    formats.pick(0);
    ensure(
        says().as_deref() == Some("#2040d0"),
        "the button stays at RGB",
    )?;
    settle(&picker)?;
    let popover = button.popover().ok_or("  no menu")?;
    let (points, end) = popover.pointing_to();
    ensure(
        points && end.x() + end.width() == button.width(),
        "the menu isn't at the end of its button",
    )?;
    ready.emit_clicked();
    ensure(
        says().as_deref() == Some("#d02020"),
        "the button stays blue",
    )?;
    ensure(picker.color() == red, "a click doesn't pick the color")?;
    ensure(code.text() == "#d02020", "the code is another one")?;
    code.set_text("3c6");
    let green = Color::rgb(0x33, 0xcc, 0x66);
    ensure(picker.color() == green, "a typed color isn't taken")?;
    code.set_text("3c6x");
    ensure(picker.color() == green, "it takes what is no color")?;
    ensure(code.has_css_class("error"), "it doesn't say that")?;
    before.emit_clicked();
    ensure(picker.color() == blue, "there is no way back")?;
    ensure(!code.has_css_class("error"), "the error stays")?;
    let told = told.borrow().clone();
    ensure(
        told == [red, green, blue],
        &format!("it told about {told:?}"),
    )?;
    window.destroy();
    Ok(())
}

/// A color from the screen: with the pointer or the keys alone, at two levels, and once.
fn check_loupe() -> Outcome {
    const WIDE: u8 = 200;
    const HIGH: u8 = 120;
    let ppm = || {
        let mut ppm = format!("P6\n{WIDE} {HIGH}\n255\n").into_bytes();
        for y in 0..HIGH {
            ppm.extend((0..WIDE).flat_map(|x| [x, y, 77]));
        }
        ppm
    };
    let open = || {
        let window = gtk::Window::new();
        // As if the screen had a scale of 0.5.
        window.set_default_size(i32::from(WIDE) * 2, i32::from(HIGH) * 2);
        let picture = Picture::from_ppm(&ppm()).ok_or("  the picture isn't read")?;
        let picked: Rc<RefCell<Vec<Option<Color>>>> = Rc::default();
        let list = Rc::clone(&picked);
        let screen = Screen {
            window: window.clone(),
            picture,
        };
        let names = loupe::Names {
            zoom: "Zoom",
            hint: "Scroll",
            cancel: "Cancel",
        };
        loupe::pick(vec![screen], names, move |color| {
            list.borrow_mut().push(color);
        });
        settle(&window)?;
        Ok::<_, String>((window, picked))
    };
    let press = |window: &gtk::Window, key: gdk::Key| -> Outcome {
        controller::<gtk::EventControllerKey>(window)
            .ok_or("  it hears no keys")?
            .emit_by_name::<bool>(
                "key-pressed",
                &[&key.into_glib(), &0_u32, &gdk::ModifierType::empty()],
            );
        Ok(())
    };

    let (window, picked) = open()?;
    for key in [gdk::Key::Left, gdk::Key::Up, gdk::Key::Up, gdk::Key::_2] {
        press(&window, key)?;
    }
    let levels = parts(&window)
        .into_iter()
        .find_map(|part| part.downcast::<Segments>().ok())
        .ok_or("  no choice of the level")?;
    ensure(levels.picked() == Some(1), "the bar doesn't follow the key")?;
    press(&window, gdk::Key::Return)?;
    let found = picked.borrow().clone();
    let expected = Color::rgb(WIDE / 2 - 1, HIGH / 2 - 2, 77);
    ensure(
        found == [Some(expected)],
        &format!("the keys pick {found:?}, not {expected}"),
    )?;

    let (window, picked) = open()?;
    let screen = parts(&window)
        .into_iter()
        .find_map(|part| part.downcast::<Loupe>().ok())
        .ok_or("  no glass")?;
    let motion = controller::<gtk::EventControllerMotion>(&screen).ok_or("  no pointer")?;
    // Sway may make the window larger than it asked for.
    let scale = f64::from(screen.width()) / f64::from(WIDE);
    motion.emit_by_name::<()>("motion", &[&(10.5 * scale), &(23.95 * scale)]);
    press(&window, gdk::Key::space)?;
    let found = picked.borrow().clone();
    ensure(
        found == [Some(Color::rgb(10, 23, 77))],
        &format!("the pointer picks {found:?}"),
    )?;

    let (window, picked) = open()?;
    press(&window, gdk::Key::Escape)?;
    let found = picked.borrow().clone();
    ensure(found == [None], &format!("Escape picks {found:?}"))
}

/// The first controller of `widget` of one type.
fn controller<T: IsA<gtk::EventController> + IsA<glib::Object>>(
    widget: &impl IsA<gtk::Widget>,
) -> Option<T> {
    let all = widget.as_ref().observe_controllers();
    (0..all.n_items()).find_map(|index| all.item(index).and_downcast())
}

/// Presses the button of the mouse on the first day called `number`.
fn click_day(picker: &DatePicker, number: &str) -> Outcome {
    let calendar = parts(picker)
        .into_iter()
        .find_map(|part| part.downcast::<gtk::Calendar>().ok())
        .ok_or("  no calendar")?;
    let day = with_class::<gtk::Label>(&calendar, "day-number")
        .into_iter()
        .find(|day| day.label() == number)
        .and_then(|day| day.compute_bounds(&calendar))
        .ok_or("  no such day")?;
    let (x, y) = (f64::from(day.center().x()), f64::from(day.center().y()));
    let all = calendar.observe_controllers();
    // Ours is the last one that was added, but hears it first.
    for index in (0..all.n_items()).rev() {
        if let Some(click) = all.item(index).and_downcast::<gtk::GestureClick>() {
            click.emit_by_name::<()>("pressed", &[&1_i32, &x, &y]);
        }
    }
    Ok(())
}

/// The heading of a calendar follows its month, and a time starts again after its end.
fn check_date_and_time() -> Outcome {
    let picker = DatePicker::new(date::Names {
        previous: "Before",
        next: "After",
        months: "Pick a Month",
        years: "Pick a Year",
    });
    let clock = date::time(
        23,
        59,
        date::TimeNames {
            hour: "Hour",
            minute: "Minute",
            later: "Later",
            earlier: "Earlier",
        },
    );
    let whole = gtk::Box::new(gtk::Orientation::Vertical, 0);
    whole.append(&picker);
    whole.append(&clock.widget);
    let window = shown(&whole)?;
    let last =
        glib::DateTime::from_local(2026, 12, 31, 12, 0, 0.0).map_err(|e| format!("  {e}"))?;
    picker.set_date(&last);
    let titles = with_class::<gtk::ToggleButton>(&picker, "st-month");
    let [month, year] = titles.as_slice() else {
        return Err("  no heading".to_owned());
    };
    let says = |expected: &str| year.label().is_some_and(|label| label == expected);
    let marked = || {
        let days = with_class::<gtk::Label>(&picker, "st-picked-day");
        let of = |day: &gtk::Label| (day.label().to_string(), day.has_css_class("other-month"));
        days.iter().map(of).collect::<Vec<_>>()
    };
    let date_of = || picker.date().map(|date| date.ymd());
    ensure(says("2026"), "the heading doesn't follow the date")?;
    ensure(
        marked() == [("31".to_owned(), false)],
        "the day isn't marked in its month",
    )?;
    let next = month
        .parent()
        .and_then(|title| title.next_sibling())
        .and_downcast::<gtk::Button>()
        .ok_or("  no way to the next month")?;
    next.emit_clicked();
    ensure(says("2027"), "January doesn't come after December")?;
    ensure(
        marked().iter().all(|(day, other)| day == "31" && *other),
        "a day of another month is marked",
    )?;
    next.emit_clicked();
    ensure(marked().is_empty(), "a day is marked two months later")?;
    ensure(
        date_of() == Some((2026, 12, 31)),
        "looking around changes the date",
    )?;
    let choose = |name: &str| {
        parts(&picker)
            .into_iter()
            .filter_map(|part| part.downcast::<gtk::Button>().ok())
            .find(|button| button.label().is_some_and(|label| label == name))
            .map(|button| button.emit_clicked())
            .ok_or(format!("  no {name}"))
    };
    year.set_active(true);
    ensure(!picker.shows_days(), "the years don't show")?;
    choose("1996")?;
    ensure(
        says("1996") && picker.shows_days(),
        "the year isn't shown after a click",
    )?;
    ensure(
        date_of() == Some((2026, 12, 31)),
        "a click on a year changes the date",
    )?;
    month.set_active(true);
    ensure(!picker.shows_days(), "the months don't show")?;
    month.set_active(false);
    picker.set_date(&last);
    settle(&window)?;
    click_day(&picker, "17")?;
    ensure(
        run_until(ARRIVES, || date_of() == Some((2026, 12, 17))),
        "a click on a day doesn't pick it",
    )?;
    for (field, expected) in [(&clock.hour, "00"), (&clock.minute, "00")] {
        field.spin(gtk::SpinType::StepForward, 1.0);
        ensure(field.text() == expected, "the time ends at its last number")?;
    }
    window.destroy();
    Ok(())
}

/// The glass of a search leads into the field, and clears it once there is a text.
fn check_search() -> Outcome {
    let search = Search::new(&["Search"], "Clear");
    let other = gtk::Button::with_label("Other");
    let whole = gtk::Box::new(gtk::Orientation::Vertical, 0);
    whole.append(&other);
    whole.append(&search);
    let window = shown(&whole)?;
    let glass = with_class::<gtk::Button>(&search, "st-glass");
    let glass = glass.first().ok_or("  no glass")?;
    let has_focus = || {
        let flags = search.entry().state_flags();
        flags.contains(gtk::StateFlags::FOCUS_WITHIN)
    };
    other.grab_focus();
    glass.emit_clicked();
    ensure(has_focus(), "the glass doesn't lead into the field")?;
    search.entry().set_text("night");
    ensure(
        glass.tooltip_text().as_deref() == Some("Clear"),
        "the glass isn't a cross over a text",
    )?;
    glass.emit_clicked();
    ensure(search.entry().text().is_empty(), "the cross doesn't clear")?;
    search.entry().set_text("night");
    search.entry().emit_stop_search();
    ensure(search.entry().text().is_empty(), "Escape doesn't clear it")?;
    window.destroy();
    Ok(())
}

/// The pen of a name turns it into a field and takes the new one, a shortcut waits until it gets
/// its keys, and an emoji button shows what it is given.
fn check_small_parts() -> Outcome {
    let text = gtk::EditableLabel::new("Desk");
    let names = name::Names {
        change: "Change".to_owned(),
        done: "Done".to_owned(),
    };
    let field = name::name(&text, names);
    let picked: Rc<RefCell<Vec<Option<String>>>> = Rc::default();
    let shortcut = Shortcut::new("Shortcut", &["Super", "F"]);
    let emoji = name::emoji_button("Emoji", "None", None, {
        let picked = Rc::clone(&picked);
        move |emoji| picked.borrow_mut().push(emoji.map(str::to_owned))
    });
    let whole = gtk::Box::new(gtk::Orientation::Vertical, 0);
    for part in [
        field.upcast_ref::<gtk::Widget>(),
        shortcut.upcast_ref(),
        emoji.upcast_ref(),
    ] {
        part.set_halign(gtk::Align::End);
        whole.append(part);
    }
    let window = shown(&whole)?;
    let field = field.child().ok_or("  no field")?;
    let pen = field
        .last_child()
        .and_downcast::<gtk::Button>()
        .ok_or("  no pen")?;
    pen.emit_clicked();
    ensure(text.is_editing(), "the pen doesn't open the field")?;
    text.set_text("Table");
    pen.emit_clicked();
    ensure(
        !text.is_editing() && text.text() == "Table",
        "the name isn't taken",
    )?;
    ensure(
        field.has_css_class("st-saved"),
        "no tick says that the name was taken",
    )?;
    ensure(
        run_until(ARRIVES, || !field.has_css_class("st-saved")),
        "the tick stays",
    )?;
    text.start_editing();
    text.stop_editing(true);
    ensure(
        !field.has_css_class("st-saved"),
        "a tick shows without a new name",
    )?;
    shortcut.listen("Press the keys…");
    ensure(shortcut.listens(), "it doesn't wait")?;
    shortcut.show_keys(&["Ctrl", "Shift", "J"]);
    ensure(!shortcut.listens(), "it still waits")?;
    let keys = with_class::<gtk::Label>(&shortcut, "st-key");
    ensure(keys.len() == 3, "it doesn't show its keys")?;
    wait_for_paint(&window)?;
    let around = shortcut.child().and_then(|keys| {
        let inside = keys.compute_bounds(&shortcut)?;
        let whole = shortcut.compute_bounds(&shortcut)?;
        // Both count from the same corner.
        let after = whole.x() + whole.width() - inside.x() - inside.width();
        Some((inside.x() - whole.x(), after))
    });
    let (before, after) = around.ok_or("  no keys")?;
    ensure(
        (before - after).abs() <= 1.0,
        &format!("{before} px before the keys and {after} px after them"),
    )?;
    let shows = || {
        let child = emoji.child().and_downcast::<gtk::Label>();
        child.map(|label| label.label().to_string())
    };
    ensure(shows().is_none(), "it shows an emoji without one")?;
    let none = || {
        let list = emoji.popover()?;
        with_class::<gtk::Button>(&list, "st-no-emoji").pop()
    };
    let none = none().ok_or("  an emoji can't be taken away")?;
    ensure(!none.get_visible(), "there is one to take away")?;
    name::show_emoji(&emoji, Some("🌲"));
    ensure(shows().as_deref() == Some("🌲"), "it shows no emoji")?;
    ensure(none.get_visible(), "it can't be taken away")?;
    none.emit_clicked();
    ensure(shows().is_none(), "it is still there")?;
    ensure(
        *picked.borrow() == [None],
        "it doesn't say that it was taken away",
    )?;
    window.destroy();
    Ok(())
}

/// The head of a page stays while the rest scrolls below it, unless it is too high, and what gets
/// the focus isn't left behind it.
fn check_pinned() -> Outcome {
    let head = gtk::Button::with_label("Head");
    head.set_height_request(60);
    let rest = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let rows: Vec<gtk::Button> = (0..20)
        .map(|index| {
            let row = gtk::Button::with_label(&index.to_string());
            row.set_height_request(50);
            rest.append(&row);
            row
        })
        .collect();
    let above = gtk::Label::new(Some("Title"));
    above.set_height_request(100);
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.append(&above);
    let pinned = Pinned::new(&head, &rest);
    page.append(&pinned);
    let area = gtk::ScrolledWindow::builder()
        .child(&page)
        .width_request(300)
        .height_request(400)
        .build();
    let window = shown(&area)?;
    let top = |widget: &gtk::Button| widget.compute_bounds(&area).map_or(-1.0, |place| place.y());
    ensure(
        !pinned.is_away() && (top(&head) - 100.0).abs() < 1.0,
        &format!(
            "  the head is at {} at first, away: {}",
            top(&head),
            pinned.is_away()
        ),
    )?;
    ensure(
        (top(&rows[0]) - 160.0).abs() < 1.0,
        "  the rest isn't below the head",
    )?;
    area.vadjustment().set_value(500.0);
    let stays = run_until(Duration::from_secs(5), || pinned.is_away());
    ensure(
        stays && (0.0..20.0).contains(&top(&head)),
        &format!("  scrolled, the head is at {}", top(&head)),
    )?;
    ensure(
        (top(&rows[0]) + 340.0).abs() < 1.0,
        "  the rest doesn't scroll as far as the page",
    )?;
    // The row that scrolls away goes on beneath the head, which still gets the clicks.
    let below = f64::from(top(&head)) + 60.0;
    let at = |y: f64| area.pick(150.0, y, gtk::PickFlags::DEFAULT);
    let is_in = |found: Option<gtk::Widget>, widget: &gtk::Button| {
        found.is_some_and(|found| found == *widget || found.is_ancestor(widget))
    };
    ensure(
        is_in(at(below - 2.0), &head) && !is_in(at(below + 2.0), &head),
        "  the rest beneath the head gets its clicks",
    )?;
    let edge = rows
        .iter()
        .find(|row| f64::from(top(row)) < below && f64::from(top(row)) + 50.0 > below)
        .ok_or("  no row is at the edge of the head")?;
    ensure(
        is_in(at(below + 2.0), edge),
        "  the row is cut off below the head",
    )?;
    // A touchpad scrolls by parts of a pixel.
    let mut places = Vec::new();
    for value in [500.25, 500.5, 500.75, 501.0, 501.5, 502.0] {
        area.vadjustment().set_value(value);
        wait_for_paint(&window)?;
        places.push(top(&head));
    }
    ensure(
        places.iter().all(|place| (place - places[0]).abs() < 0.01),
        &format!("  the head trembles while the rest scrolls: {places:?}"),
    )?;
    // The page would scroll it to its edge, behind the head.
    rows[4].grab_focus();
    let out = run_until(Duration::from_secs(5), || top(&rows[4]) >= 60.0);
    ensure(
        out,
        &format!(
            "  what has the focus is at {}, behind the head",
            top(&rows[4])
        ),
    )?;
    head.set_height_request(300);
    let along = run_until(Duration::from_secs(5), || !pinned.is_away());
    ensure(along, "  a head that takes most of the page stays")?;
    window.destroy();
    Ok(())
}

/// Tab and the arrow keys only go to a picture. Enter, Space and a click pick it.
fn check_tiles() -> Outcome {
    let tiles = gtk::FlowBox::builder().min_children_per_line(4).build();
    for index in 0..4 {
        let picture = gtk::Label::new(Some("Picture"));
        tiles.append(&tile::tile(&picture, &index.to_string()));
    }
    let picked: Rc<RefCell<Vec<i32>>> = Rc::default();
    let list = Rc::clone(&picked);
    tile::picks_one(&tiles, move |child| list.borrow_mut().push(child.index()));
    let window = shown(&tiles)?;
    let child = |index| tiles.child_at_index(index).ok_or("  a picture is missing");
    child(0)?.grab_focus();
    window.child_focus(gtk::DirectionType::TabForward);
    tiles.emit_move_cursor(gtk::MovementStep::VisualPositions, 1, false, false);
    ensure(
        picked.borrow().is_empty() && tiles.selected_children().is_empty(),
        "the focus picks a picture",
    )?;
    tiles.emit_activate_cursor_child();
    ensure(picked.borrow().len() == 1, "Enter picks nothing")?;
    child(3)?.grab_focus();
    let keys = controller::<gtk::EventControllerKey>(&tiles).ok_or("  it hears no keys")?;
    let none = gdk::ModifierType::empty();
    keys.emit_by_name::<bool>(
        "key-pressed",
        &[&gdk::Key::space.into_glib(), &0_u32, &none],
    );
    ensure(
        picked.borrow().last() == Some(&3),
        "Space doesn't pick a picture",
    )?;
    window.destroy();
    Ok(())
}

/// The picture takes the whole width and no focus, its place is there before it, and long texts
/// don't push the button away.
fn check_picture_row() -> Outcome {
    let restore = gtk::Button::with_label("Restore");
    let row = PictureRow::new("Until today", &"Many words ".repeat(40), &restore);
    // As wide as in a narrow dialog, whatever the text would like.
    let narrow = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .min_content_width(400)
        .min_content_height(400)
        .child(&row)
        .build();
    let window = shown(&narrow)?;
    let place = with_class::<gtk::Widget>(&row, "st-picture");
    let place = place.first().ok_or("  no place for the picture")?;
    ensure(
        place.height() >= 32,
        "an empty place of the picture has no height",
    )?;
    let clicks = Rc::new(Cell::new(0));
    let picture = gtk::Button::with_label("A bar");
    row.set_picture(&gtk::Label::new(Some("The one before")));
    row.set_picture(&picture);
    restore.connect_clicked(glib::clone!(
        #[strong]
        clicks,
        move |_| clicks.set(clicks.get() + 1)
    ));
    let wide = run_until(Duration::from_secs(3), || picture.width() > 300);
    ensure(
        wide && place.first_child() == place.last_child(),
        "the picture doesn't take the width, or the one before stays",
    )?;
    let button = restore.compute_bounds(&narrow).ok_or("  no button")?;
    ensure(
        restore.is_mapped()
            && button.width() > 0.0
            && f64::from(button.x() + button.width()) <= f64::from(narrow.width())
            && narrow.width() < 500,
        &format!(
            "a long text pushes the button away: it is at {button:?} of {}",
            narrow.width()
        ),
    )?;
    ensure(
        !picture.grab_focus() && restore.grab_focus(),
        "the picture takes the focus",
    )?;
    restore.emit_clicked();
    ensure(clicks.get() == 1, "the button does nothing")?;
    window.destroy();
    Ok(())
}

/// A row of pictures shows its buttons only where there is more, and goes on by what is seen.
fn check_shelf() -> Outcome {
    let row = |count: i32| {
        let tiles = gtk::FlowBox::new();
        for index in 0..count {
            let picture = tile::tile(&gtk::Label::new(Some("Picture")), &index.to_string());
            tile::keep_shape(&picture, (100, 60));
            tiles.append(&picture);
        }
        let names = shelf::Names {
            back: "Back",
            onward: "More pictures",
        };
        let shelf = Shelf::new(&tiles, names);
        shelf.set_size_request(350, -1);
        (tiles, shelf)
    };
    let there = |shelf: &Shelf| -> Vec<bool> {
        with_class::<gtk::Button>(shelf, "st-shelf-button")
            .iter()
            .map(|button| button.has_css_class("st-there"))
            .collect()
    };
    let (_, few) = row(2);
    let window = shown(&few)?;
    ensure(there(&few) == [false, false], "buttons without more to see")?;
    window.destroy();

    let (tiles, shelf) = row(12);
    let window = shown(&shelf)?;
    ensure(there(&shelf) == [false, true], "no way on at the start")?;
    let height = shelf.height();
    ensure(height < 150, "the pictures take more than one line")?;
    let buttons = with_class::<gtk::Button>(&shelf, "st-shelf-button");
    let [_, onward] = &buttons[..] else {
        return Err("  the row has no two buttons".to_owned());
    };
    onward.emit_clicked();
    ensure(
        run_until(ARRIVES, || !shelf.is_moving()),
        "the row never stops",
    )?;
    ensure(there(&shelf) == [true, true], "no way back in the middle")?;
    let last = tiles.child_at_index(11).ok_or("  a picture is missing")?;
    shelf.bring(&last);
    ensure(
        run_until(ARRIVES, || !shelf.is_moving()),
        "the row never reaches its end",
    )?;
    ensure(there(&shelf) == [true, false], "a way on at the end")?;
    let is_seen = || {
        let edge = shelf.compute_bounds(&shelf);
        let place = last.compute_bounds(&shelf);
        edge.zip(place)
            .is_some_and(|(edge, place)| place.x() + place.width() <= edge.x() + edge.width())
    };
    ensure(
        run_until(ARRIVES, is_seen),
        "the last picture isn't seen as a whole",
    )?;
    window.destroy();
    Ok(())
}

/// The value on the handle of a slider can be typed.
fn check_typed_value() -> Outcome {
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, -1.0, 1.0, 0.01);
    scale.set_width_request(260);
    let slider = Slider::new(&scale, |value| format!("{value:.2}"));
    let window = shown(&slider)?;
    let field = with_class::<gtk::Text>(&slider, "st-tag-field");
    let field = field.first().ok_or("  no field in the handle")?;
    let all = slider.observe_controllers();
    let press = |key: gdk::Key| {
        for index in 0..all.n_items() {
            if let Some(keys) = all.item(index).and_downcast::<gtk::EventControllerKey>() {
                let none = gdk::ModifierType::empty();
                keys.emit_by_name::<bool>("key-pressed", &[&key.into_glib(), &0_u32, &none]);
            }
        }
    };
    let is_at = |value: f64| (scale.value() - value).abs() < 1e-6;
    scale.grab_focus();
    press(gdk::Key::minus);
    ensure(slider.is_typing(), "a number doesn't open the field")?;
    ensure(field.text() == "-", "the first letter is missing")?;
    field.set_text("-0,37");
    field.emit_activate();
    ensure(!slider.is_typing() && is_at(-0.37), "it isn't taken")?;
    press(gdk::Key::Return);
    field.set_text("0.9");
    press(gdk::Key::Escape);
    ensure(!slider.is_typing() && is_at(-0.37), "Escape takes it")?;
    press(gdk::Key::Return);
    field.set_text("fast");
    field.emit_activate();
    ensure(is_at(-0.37), "it takes what is no number")?;
    window.destroy();
    Ok(())
}

/// A file shows its color codes on their colors, also after another text.
fn check_code() -> Outcome {
    let names = copy_button::Names {
        copy: "Copy".to_owned(),
        copied: "Copied".to_owned(),
    };
    let code = Code::new("File", "# ä\nfont #2f74d0", Language::Sway, names);
    let command_names = copy_button::Names {
        copy: "Copy".to_owned(),
        copied: "Copied".to_owned(),
    };
    let command = Code::new("Command", "sudo true", Language::Command, command_names);
    ensure(
        command.text() == "sudo true",
        "its sign would be copied with the command",
    )?;
    let window = shown(&code)?;
    let view = parts(&code)
        .into_iter()
        .find_map(|part| part.downcast::<gtk::TextView>().ok())
        .ok_or("  no text")?;
    let on = |offset: i32| {
        let tags = view.buffer().iter_at_offset(offset).tags();
        tags.iter().any(gtk::TextTag::is_background_set)
    };
    ensure(on(9) && !on(8), "the color isn't at its code")?;
    code.set_text("x #fff000");
    ensure(on(2) && !on(1), "the next text has the old colors")?;
    ensure(code.text() == "x #fff000", "it gives another text")?;
    code.set_title("~/.config/sway/config");
    settle(&window)?;
    let title = with_class::<gtk::Label>(&code, "st-code-title");
    let title = title.first().and_then(|title| title.compute_bounds(&code));
    let text = view.compute_bounds(&code);
    let (title, text) = title.zip(text).ok_or("  no title")?;
    // The first line starts below the edge of the text.
    let (_, line) = view.buffer_to_window_coords(gtk::TextWindowType::Widget, 0, 0);
    ensure(
        f64::from(title.y() + title.height()) <= f64::from(text.y()) + f64::from(line),
        "the title lies on the text",
    )?;
    window.destroy();
    Ok(())
}

/// The button of a drop-down says what is chosen, as does the tick in its list, and any field says
/// that it has the focus.
fn check_choices() -> Outcome {
    let modes = gtk::DropDown::from_strings(&["Adaptive", "Flat", "As the device says"]);
    choices(&modes);
    let entry = gtk::Entry::new();
    let field = Field::new(&entry);
    let whole = gtk::Box::new(gtk::Orientation::Vertical, 0);
    modes.set_halign(gtk::Align::Start);
    whole.append(&modes);
    whole.append(&field);
    let window = shown(&whole)?;
    let width = |modes: &gtk::DropDown| modes.width();
    let before = width(&modes);
    modes.set_selected(2);
    let says = with_type::<Swap>(&modes);
    let says = says.first().ok_or("  no text")?;
    ensure(says.text() == "As the device says", "it says what it said")?;
    ensure(
        run_until(ARRIVES, || width(&modes) > before),
        "it isn't as wide as its text",
    )?;
    let button = modes.first_child().and_downcast::<gtk::ToggleButton>();
    let button = button.ok_or("  no button")?;
    button.emit_clicked();
    settle(&window)?;
    let choices = with_class::<gtk::Box>(&modes, "st-choice");
    let cut = choices
        .iter()
        .flat_map(with_type::<gtk::Label>)
        .find(|text| text.layout().is_ellipsized());
    ensure(
        cut.is_none() && choices.len() == 3,
        "the list cuts its texts off",
    )?;
    let picked = with_class::<gtk::Widget>(&modes, "st-picked");
    ensure(picked.len() == 1, &format!("{} ticks", picked.len()))?;
    let in_effect = picked.first().and_then(gtk::Widget::parent);
    ensure(
        run_until(ARRIVES, || {
            in_effect.as_ref().is_some_and(gtk::Widget::is_focus)
        }),
        "the list doesn't open at the choice in effect",
    )?;
    button.emit_clicked();
    settle(&window)?;
    field.grab_focus();
    let has_focus = || entry.state_flags().contains(gtk::StateFlags::FOCUS_WITHIN);
    ensure(run_until(ARRIVES, has_focus), "the field takes no focus")?;
    window.destroy();
    Ok(())
}

/// The list of a drop-down opens to the side of the window that has more room.
fn check_choices_stay_inside() -> Outcome {
    for (at, is_right) in [(gtk::Align::Start, false), (gtk::Align::End, true)] {
        let modes = gtk::DropDown::from_strings(&["Flat", "As the device says it should be"]);
        choices(&modes);
        modes.set_halign(at);
        let whole = gtk::Box::new(gtk::Orientation::Vertical, 0);
        whole.set_size_request(500, 300);
        whole.append(&modes);
        // At the edge of the window, whatever its size is.
        let window = gtk::Window::new();
        window.set_child(Some(&whole));
        window.present();
        settle(&window)?;
        let button = modes.first_child().and_downcast::<gtk::ToggleButton>();
        button.ok_or("  no button")?.emit_clicked();
        settle(&window)?;
        let list = with_type::<gtk::Popover>(&modes);
        let list = list.first().ok_or("  no list")?;
        ensure(list.is_visible(), "the list doesn't open")?;
        let side = if is_right { gtk::Align::End } else { at };
        ensure(
            list.halign() == side && list.width() > modes.width(),
            &format!("at {at:?} the list lines up with {:?}", list.halign()),
        )?;
        window.destroy();
    }
    Ok(())
}

/// A message above or over a page gives the focus back without scrolling the page.
fn check_message_and_page() -> Outcome {
    let first = gtk::Button::with_label("First");
    let last = gtk::Button::with_label("Last");
    let column = gtk::Box::new(gtk::Orientation::Vertical, 900);
    column.append(&first);
    column.append(&last);
    let area = gtk::ScrolledWindow::builder()
        .child(&column)
        .height_request(300)
        .vexpand(true)
        .build();
    let overlay = gtk::Overlay::builder().child(&area).build();
    let banner = Message::new(Kind::Warning, Placement::Banner, "Keep it?");
    let note = Message::new(Kind::Plain, Placement::Note, "Removed.");
    note.set_valign(gtk::Align::End);
    overlay.add_overlay(&note);
    let whole = gtk::Box::new(gtk::Orientation::Vertical, 0);
    whole.append(&banner);
    whole.append(&overlay);
    let window = shown(&whole)?;
    let place = area.vadjustment();
    for message in [&banner, &note] {
        let answer = gtk::Button::with_label("Undo");
        message.add_button(&answer);
        // Also if what had the focus was scrolled out of sight meanwhile.
        for from in [0.0, 200.0] {
            first.grab_focus();
            message.set_open(true);
            settle(&window)?;
            place.set_value(from);
            answer.grab_focus();
            message.set_open(false);
            settle(&window)?;
            ensure(first.is_focus(), "the focus isn't where it was")?;
            ensure(
                (place.value() - from).abs() < 1.0,
                &format!("the page scrolls from {from} to {}", place.value()),
            )?;
        }
    }
    window.destroy();
    Ok(())
}

/// The icons of a narrow window spread out into the list around the one that was clicked, and go
/// back. A search opens the list too, and beside the page it is always there.
fn check_sidebar() -> Outcome {
    let pages = ["One", "Two", "Three", "Four", "Five"];
    let groups = ["First", "Second", "Third"].map(|name| Group {
        icon: "input-mouse-symbolic",
        name,
        pages: &pages,
    });
    let search = Search::new(&["Search"], "Clear");
    let control = gtk::Button::with_label("On the page");
    let found = gtk::Label::new(Some("Found"));
    let sidebar = Sidebar::new(&groups, &search, &found, &control, 700);
    let picked = Rc::new(Cell::new(None));
    let last = Rc::clone(&picked);
    sidebar.connect_picked(move |_, group, page| last.set(Some((group, page))));
    let whole = gtk::Box::new(gtk::Orientation::Vertical, 0);
    whole.set_size_request(500, 400);
    sidebar.set_vexpand(true);
    whole.append(&sidebar);
    let window = shown(&whole)?;
    ensure(sidebar.is_narrow(), "it doesn't see that it is narrow")?;
    let place = |part: &gtk::Widget| part.compute_bounds(&sidebar);
    let still = || run_until(ARRIVES, || !sidebar.is_moving());
    ensure(still(), "it never rests")?;
    settle(&window)?;
    let left = place(control.upcast_ref()).map(|page| page.x());

    let icons = with_class::<gtk::Button>(&sidebar, "st-group");
    let icon = icons.get(1).ok_or("  no icon")?;
    let top = |part: &gtk::Button| place(part.upcast_ref()).map_or(-1.0, |place| place.y());
    let before = top(icon);
    icon.emit_clicked();
    let off = Cell::new(0.0_f32);
    run_until(Duration::from_millis(700), || {
        off.set(off.get().max((top(icon) - before).abs()));
        false
    });
    ensure(sidebar.is_open() && still(), "the icon doesn't open it")?;
    ensure(
        off.get() <= 1.0,
        &format!("what was clicked moves by {}", off.get()),
    )?;
    let now = place(control.upcast_ref()).map(|page| page.x());
    ensure(now == left, "the page moves with it")?;
    let rows = with_class::<gtk::Button>(&sidebar, "st-page");
    let row = rows.get(6).ok_or("  no page")?;
    ensure(row.is_mapped(), "its pages don't show")?;
    row.emit_clicked();
    ensure(still() && !sidebar.is_open(), "a page doesn't close it")?;
    ensure(picked.get() == Some((1, 1)), "it says another page")?;
    settle(&window)?;
    ensure(control.is_focus(), "the page doesn't get the focus")?;
    ensure(!row.is_mapped(), "Tab still reaches the pages")?;

    let glass = with_class::<gtk::Button>(&search, "st-glass");
    let glass = glass.first().ok_or("  no glass")?;
    ensure(search.width() < 2 * search.height(), "the field shows")?;
    glass.emit_clicked();
    ensure(still(), "it never rests after the glass")?;
    settle(&window)?;
    ensure(search.width() > 4 * search.height(), "no field comes")?;
    let has_focus = search
        .entry()
        .state_flags()
        .contains(gtk::StateFlags::FOCUS_WITHIN);
    ensure(has_focus, "the field has no focus")?;
    search.entry().set_text("one");
    ensure(run_until(ARRIVES, || found.is_mapped()), "nothing is found")?;
    sidebar.close();
    ensure(still() && search.entry().text().is_empty(), "a text stays")?;
    ensure(control.is_focus(), "the focus doesn't go back")?;

    whole.set_size_request(900, 400);
    ensure(
        run_until(ARRIVES, || !sidebar.is_narrow()) && still(),
        "it doesn't see that it is wide",
    )?;
    settle(&window)?;
    ensure(
        row.is_mapped() && place(control.upcast_ref()).map(|page| page.x()) > left,
        "the list isn't beside the page",
    )?;
    window.destroy();
    Ok(())
}

/// The keys in the sidebar: Tab goes to the page that is shown and then past the others, which the
/// arrow keys go through. Keys typed on the page open the list with what is found. The list stays
/// for whoever is in it when the window gets narrow.
fn check_sidebar_keys() -> Outcome {
    let groups = ["First", "Second"].map(|name| Group {
        icon: "input-mouse-symbolic",
        name,
        pages: &["One", "Two"],
    });
    let search = Search::new(&["Search"], "Clear");
    let control = gtk::Button::with_label("On the page");
    let found = gtk::Label::new(Some("Found"));
    let sidebar = Sidebar::new(&groups, &search, &found, &control, 0);
    let told = Rc::new(Cell::new(0));
    let count = Rc::clone(&told);
    sidebar.connect_picked(move |_, _, _| count.set(count.get() + 1));
    let window = shown(&sidebar)?;
    ensure(!sidebar.is_narrow(), "it is narrow")?;
    ensure(sidebar.marked().is_none(), "a page is marked at first")?;
    sidebar.mark(Some((1, 0)));
    ensure(told.get() == 0, "marking a page picks it")?;
    let rows = with_class::<gtk::Button>(&sidebar, "st-page");
    let row = |index: usize| rows.get(index).ok_or("  no page");
    let tab = || window.child_focus(gtk::DirectionType::TabForward);
    search.entry().grab_focus();
    tab();
    ensure(row(2)?.is_focus(), "Tab doesn't go to the marked page")?;
    tab();
    ensure(control.is_focus(), "Tab doesn't go past the other pages")?;
    window.child_focus(gtk::DirectionType::TabBackward);
    ensure(row(2)?.is_focus(), "Tab doesn't come back to it")?;
    let list = row(0)?.ancestor(gtk::ScrolledWindow::static_type());
    let panel = list.and_then(|area| area.parent()?.parent());
    let panel = panel.ok_or("  no list")?;
    press(&panel, gtk::gdk::Key::Up);
    ensure(row(1)?.is_focus(), "Up doesn't go to the page above")?;
    press(&panel, gtk::gdk::Key::Up);
    press(&panel, gtk::gdk::Key::Up);
    let in_field = || {
        let flags = search.entry().state_flags();
        flags.contains(gtk::StateFlags::FOCUS_WITHIN)
    };
    ensure(in_field(), "Up doesn't go from the first page to the field")?;
    ensure(told.get() == 0, "the arrow keys pick a page")?;

    // Narrow, with the focus in the list.
    let narrow = |narrow: bool| {
        sidebar.set_least(if narrow { i32::MAX } else { 0 });
        run_until(ARRIVES, || sidebar.is_narrow() == narrow);
        run_until(Duration::from_millis(100), || false);
        run_until(ARRIVES, || !sidebar.is_moving())
    };
    row(0)?.grab_focus();
    ensure(narrow(true) && sidebar.is_open(), "the list goes away")?;
    ensure(row(0)?.is_focus(), "the focus goes with it")?;
    sidebar.leave_to_page();
    ensure(control.is_focus(), "the page doesn't get the focus")?;
    ensure(sidebar.focus_marked(), "no icon can have the focus")?;
    ensure(!row(2)?.is_focus(), "a page that isn't there has the focus")?;
    control.grab_focus();
    ensure(run_until(ARRIVES, || !sidebar.is_moving()), "no rest")?;
    search.entry().set_text("t");
    ensure(sidebar.is_open() && in_field(), "typing doesn't open it")?;
    ensure(run_until(ARRIVES, || found.is_mapped()), "nothing is found")?;
    sidebar.leave_to_page();

    ensure(narrow(false), "it isn't wide again")?;
    sidebar.set_page_needs(|| 5000);
    ensure(
        run_until(ARRIVES, || sidebar.is_narrow()),
        "the list stays beside a page that needs its place",
    )?;
    window.destroy();
    Ok(())
}

/// A page comes in and the one before is gone at once. Going back while it is on its way works, and
/// a page keeps its place, so what is on it has the focus at once.
fn check_scene() -> Outcome {
    animated(|| {
        let pages = ["One", "Two"].map(gtk::Button::with_label);
        let scene = Scene::default();
        scene.change_to(&pages[0]);
        let window = shown(&scene)?;
        ensure(!scene.is_moving(), "the first page moves")?;
        scene.change_to(&pages[1]);
        ensure(scene.is_moving(), "the second page doesn't come in")?;
        ensure(pages[0].parent().is_none(), "the first page stays")?;
        ensure(pages[1].grab_focus(), "it can't have the focus yet")?;
        ensure(scene.shows_before(), "the first page is gone at once")?;
        scene.change_to(&pages[0]);
        ensure(
            scene.page().as_ref() == Some(pages[0].upcast_ref()) && pages[1].parent().is_none(),
            "going back at once doesn't work",
        )?;
        let place = |page: &gtk::Button| page.compute_bounds(&scene).map(|place| place.y());
        settle(&window)?;
        ensure(place(&pages[0]) == Some(0.0), "it isn't at its place")?;
        ensure(run_until(ARRIVES, || !scene.is_moving()), "it never rests")?;
        ensure(!scene.shows_before(), "the page before still shows")?;
        scene.change_to(&pages[0]);
        ensure(!scene.is_moving(), "the page that shows comes in again")?;
        window.destroy();
        Ok(())
    })
}

/// Presses `key` for what listens to the keys of `widget` itself.
fn press(widget: &impl IsA<gtk::Widget>, key: gtk::gdk::Key) {
    let all = widget.as_ref().observe_controllers();
    let keys = (0..all.n_items())
        .filter_map(|index| all.item(index).and_downcast::<gtk::EventControllerKey>());
    for keys in keys {
        let none = gtk::gdk::ModifierType::empty();
        let _: bool = keys.emit_by_name("key-pressed", &[&key.into_glib(), &0_u32, &none]);
    }
}

/// Enter takes what was typed: the field rests, but keeps the focus until the next key. What is
/// wrong isn't taken.
fn check_taken() -> Outcome {
    let entry = gtk::Entry::new();
    let field = Field::new(&entry);
    let search = Search::new(&["Search"], "Clear");
    let whole = gtk::Box::new(gtk::Orientation::Vertical, 0);
    whole.append(&field);
    whole.append(&search);
    let window = shown(&whole)?;
    let has_focus = |part: &gtk::Widget| {
        let flags = part.state_flags();
        flags.contains(gtk::StateFlags::FOCUS_WITHIN)
    };
    for (part, entry) in [
        (
            field.upcast_ref::<gtk::Widget>(),
            entry.upcast_ref::<gtk::Editable>(),
        ),
        (search.upcast_ref(), search.entry().upcast_ref()),
    ] {
        let rests = || part.has_css_class("st-taken");
        part.grab_focus();
        entry.set_text("desk");
        ensure(!rests(), "it rests while it is typed in")?;
        press(part, gtk::gdk::Key::Return);
        ensure(rests() && has_focus(part), "Enter doesn't take the text")?;
        press(part, gtk::gdk::Key::Tab);
        ensure(rests(), "Tab begins to type")?;
        press(part, gtk::gdk::Key::a);
        ensure(!rests(), "it rests after another key")?;
    }
    field.grab_focus();
    entry.add_css_class("error");
    press(&field, gtk::gdk::Key::Return);
    ensure(!field.has_css_class("st-taken"), "it takes what is wrong")?;
    window.destroy();
    Ok(())
}

/// The arrow keys go from one radio button to the next and pick none.
fn check_radio() -> Outcome {
    let first = Radio::new("One", None);
    let second = Radio::new("Two", Some(&first));
    first.set_active(true);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    line.append(&first);
    line.append(&second);
    let window = shown(&line)?;
    first.grab_focus();
    window.child_focus(gtk::DirectionType::Right);
    ensure(second.is_focus(), "the arrow doesn't go there")?;
    ensure(first.is_active(), "the arrow picks one")?;
    second.emit_activate();
    ensure(second.is_active(), "Enter doesn't pick it")?;
    window.destroy();
    Ok(())
}

/// A row moves with the keys and tells it once it is there. Moved there and back, it says nothing.
fn check_reorder() -> Outcome {
    let list = Reorder::default();
    let rows = ["One", "Two", "Three"].map(|name| {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let handle = gtk::Label::new(Some(name));
        row.append(&handle);
        list.append(&row, &handle);
        row.upcast::<gtk::Widget>()
    });
    let moves: Rc<RefCell<Vec<(usize, usize)>>> = Rc::default();
    let told = Rc::clone(&moves);
    list.connect_moved(move |from, to| told.borrow_mut().push((from, to)));
    let window = shown(&list)?;
    let rests = || run_until(ARRIVES, || !list.is_moving());
    list.step(0, true);
    list.step(1, true);
    ensure(rests(), "  the rows never rest")?;
    let [one, two, three] = &rows;
    ensure(
        list.rows() == [two.clone(), three.clone(), one.clone()],
        "  the row isn't at the end",
    )?;
    ensure(
        *moves.borrow() == [(0, 2)],
        &format!("  it tells {:?}", moves.borrow()),
    )?;
    let top = |row: &gtk::Widget| row.compute_bounds(&list).map_or(-1.0, |area| area.y());
    ensure(
        top(two) < top(three) && top(three) < top(one),
        "  the rows aren't drawn in their order",
    )?;
    list.step(2, true);
    list.step(0, false);
    list.step(0, true);
    list.step(1, false);
    ensure(rests(), "  the rows never rest again")?;
    ensure(
        moves.borrow().len() == 1,
        &format!("  a row that came back tells {:?}", moves.borrow()),
    )?;
    // A row that is still on its way has its place: another one that moves, or the list going off
    // screen, doesn't take that back.
    moves.borrow_mut().clear();
    let before = list.rows();
    list.step(0, true);
    list.step(2, false);
    ensure(
        *moves.borrow() == [(0, 1)],
        &format!("  the second move leaves {:?} of the first", moves.borrow()),
    )?;
    list.set_visible(false);
    ensure(
        *moves.borrow() == [(0, 1), (2, 1)],
        &format!("  hidden, it tells {:?}", moves.borrow()),
    )?;
    ensure(
        list.rows() == [before[1].clone(), before[2].clone(), before[0].clone()],
        "  the rows aren't in the order of both moves",
    )?;
    window.destroy();
    Ok(())
}

/// What is checked goes to the end of what is picked, and back to its place once it isn't. Only
/// picked rows move, and showing what is set tells nobody.
fn check_checklist() -> Outcome {
    let named = |id: &str| (id.to_owned(), format!("The {id}"));
    let offered = ["title", "clock", "volume", "player"].map(named);
    let list = Checklist::new(&offered);
    let told: Rc<RefCell<Vec<Vec<String>>>> = Rc::default();
    let changes = Rc::clone(&told);
    list.connect_changed(move |picked| changes.borrow_mut().push(picked));
    let window = shown(&list)?;
    list.show(&["volume", "own", "title"].map(named));
    let rests = || run_until(ARRIVES, || !list.list().is_moving());
    ensure(rests(), "  the rows never rest")?;
    ensure(
        list.picked() == ["volume", "own", "title"] && told.borrow().is_empty(),
        &format!("  it shows {:?}, tells {:?}", list.picked(), told.borrow()),
    )?;
    let check = |id: &str| list.check(id).ok_or(format!("  no check box of {id}"));
    check("player")?.set_active(true);
    check("volume")?.set_active(false);
    ensure(rests(), "  the rows never rest after a click")?;
    ensure(
        *told.borrow()
            == [
                vec!["volume", "own", "title", "player"],
                vec!["own", "title", "player"],
            ],
        &format!("  the clicks tell {:?}", told.borrow()),
    )?;
    let top = |id: &str| {
        let area = check(id).ok()?.compute_bounds(&list)?;
        Some(area.y())
    };
    ensure(
        top("player") < top("clock") && top("clock") < top("volume"),
        "  one that isn't picked isn't back at its place",
    )?;
    // The last picked one can't go below the others.
    list.list().step(2, true);
    list.list().step(0, true);
    ensure(rests(), "  the rows never rest after a step")?;
    ensure(
        list.picked() == ["title", "own", "player"] && told.borrow().len() == 3,
        &format!("  a step leads to {:?}", list.picked()),
    )?;
    window.destroy();
    Ok(())
}

/// A click sends a thing to the next place and tells it. Showing what is set tells nobody, and lets
/// the buttons be.
fn check_places() -> Outcome {
    let names = ["Left", "Right"].map(str::to_owned);
    let thing = |id: &str, place| Thing {
        id: id.to_owned(),
        text: id.to_owned(),
        detail: String::new(),
        label: format!("Workspace {id}"),
        place,
    };
    let places = Places::new();
    let told: Rc<RefCell<Vec<(String, usize)>>> = Rc::default();
    let moves = Rc::clone(&told);
    places.connect_moved(move |id, place| moves.borrow_mut().push((id.to_owned(), place)));
    places.show(&names, &[thing("1", 0), thing("2", 1), thing("3", 0)]);
    let window = shown(&places)?;
    let rests = || run_until(ARRIVES, || !places.is_moving());
    let one = places.button(0).ok_or("  no button")?;
    let left = || {
        one.compute_bounds(&places)
            .map(|area| area.x())
            .unwrap_or_default()
    };
    let before = left();
    one.emit_clicked();
    ensure(places.is_moving(), "  it doesn't glide")?;
    ensure(
        rests() && left() > before + 50.0,
        &format!("  it goes from {before} to {}", left()),
    )?;
    one.emit_clicked();
    let is_back = rests() && (left() - before).abs() < 1.0;
    ensure(is_back, "  it isn't back after the last place")?;
    let clicks = [("1".to_owned(), 1), ("1".to_owned(), 0)];
    ensure(
        *told.borrow() == clicks,
        &format!("  the clicks tell {:?}", told.borrow()),
    )?;
    places.show(&names, &[thing("1", 1), thing("2", 1), thing("3", 0)]);
    ensure(
        rests() && left() > before + 50.0 && told.borrow().len() == 2,
        "  showing what is set doesn't move it, or tells it",
    )?;
    ensure(
        places.button(0).as_ref() == Some(&one),
        "  the button is another one",
    )?;
    window.destroy();
    Ok(())
}

/// An option comes and goes with its room, and is gone at the end.
fn check_offer() -> Outcome {
    let steps = Segments::new(&["Off", "Auto", "1"]);
    steps.offer(1, false);
    let window = shown(&steps)?;
    let auto = steps.option(1).ok_or("  no option")?;
    let long = || steps.measure(gtk::Orientation::Horizontal, -1).1;
    let rests = || run_until(ARRIVES, || !steps.is_moving());
    let without = long();
    ensure(!auto.is_visible(), "  it is there from the start")?;
    steps.offer(1, true);
    steps.show(Some(1));
    ensure(
        auto.is_visible() && long() < without + 10,
        "  it takes all its room at once",
    )?;
    ensure(rests(), "  it never arrives")?;
    let with = long();
    ensure(with > without + 20, "  it has no room")?;
    steps.offer(1, false);
    steps.show(Some(0));
    ensure(
        auto.is_visible() && !steps.is_offered(1),
        "  it is gone at once",
    )?;
    ensure(rests(), "  it never goes")?;
    ensure(
        !auto.is_visible() && long() == without,
        "  it is still there",
    )?;
    // Shown, but without its place yet
    let fresh = Segments::new(&["Off", "Auto", "1"]);
    let place = steps.parent().and_downcast::<gtk::Box>();
    place.ok_or("  no place")?.append(&fresh);
    fresh.offer(1, false);
    let auto = fresh.option(1).ok_or("  no option")?;
    ensure(
        run_until(ARRIVES, || !auto.is_visible()),
        "  one that goes before it has a place stays",
    )?;
    window.destroy();
    Ok(())
}

/// The picture of a keyboard is as high as its width asks for, within limits.
fn check_key_picture() -> Outcome {
    let key = |x| PictureKey {
        row: 0,
        x,
        width: 4,
        below: None,
        texts: [Some(KeyText::Types("a".to_owned())), None, None, None],
    };
    let picture = KeyPicture::new("German", vec![key(0), key(4)]);
    let window = shown(&picture)?;
    let high = |wide| picture.measure(gtk::Orientation::Vertical, wide).1;
    ensure(high(660) == 220, "  it isn't in the shape of a keyboard")?;
    ensure(high(3000) < 300, "  it gets too large")?;
    picture.show("French", vec![key(0)]);
    ensure(picture.keys().len() == 1, "  it shows the old keys")?;
    window.destroy();
    Ok(())
}

/// The other rows make room for one that is dragged, in one list at a time. After a drop, it stays
/// until the list of the row is filled again.
fn check_room() -> Outcome {
    let lists = [gtk::ListBox::new(), gtk::ListBox::new()];
    let both = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    for list in &lists {
        for name in ["One", "Two"] {
            list.append(&gtk::Label::new(Some(name)));
        }
        list.set_valign(gtk::Align::Start);
        both.append(list);
    }
    let window = shown(&both)?;
    let [from, to] = &lists;
    let row = from.row_at_index(0).ok_or("  no row")?;
    let high = to.height();
    let is_high = |list: &gtk::ListBox, rows: i32| {
        run_until(ARRIVES, || (list.height() * 2 - high * rows).abs() <= 1)
    };
    let room = Room::default();
    room.open(to, Some(1));
    ensure(room.place().is_none(), "  there is room without a drag")?;
    room.take(&row);
    ensure(!row.is_visible(), "  the row is still in its list")?;
    ensure(is_high(from, 2), "  there is no room where it was")?;
    room.open(to, Some(1));
    let next = to.row_at_index(2);
    ensure(
        room.place() == Some((to.clone(), next)),
        "  the room isn't before the second row",
    )?;
    ensure(is_high(to, 3), "  the others make no room")?;
    ensure(is_high(from, 1), "  the room where it was stays")?;
    let rows = || to.observe_children().n_items();
    ensure(rows() == 3, "  there is more than one room")?;
    room.open(to, Some(1));
    ensure(rows() == 3, "  it opens a second time")?;
    room.close();
    ensure(is_high(to, 2), "  the room stays once the pointer left")?;
    room.open(to, None);
    room.hold();
    room.over();
    ensure(!row.is_visible(), "  the old order shows after the drop")?;
    from.remove_all();
    ensure(
        run_until(ARRIVES, || room.place().is_none() && rows() == 2),
        "  the room stays although the list was filled again",
    )?;
    window.destroy();
    Ok(())
}

/// Tabs without room are in the menu at the end, but the picked one is always there. Other names
/// don't pick anything.
fn check_many_tabs() -> Outcome {
    let tabs = Segments::tabs(&["All"]);
    tabs.set_more("More");
    let picks: Rc<Cell<u32>> = Rc::default();
    let told = Rc::clone(&picks);
    tabs.connect_picked(move |_, _| told.set(told.get() + 1));
    let narrow = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::External)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .child(&tabs)
        .width_request(320)
        .build();
    let window = shown(&narrow)?;
    let names = [
        "All",
        "The first device",
        "The second device",
        "The third device",
    ];
    tabs.set_names(&names, 0);
    settle(&window)?;
    let there = |index: usize| tabs.option(index).is_some_and(|tab| tab.is_child_visible());
    ensure(there(0) && there(1) && !there(3), "  the last one has room")?;
    ensure(picks.get() == 0, "  other names pick something")?;
    tabs.pick(3);
    settle(&window)?;
    ensure(there(0) && there(3), "  the picked one isn't there")?;
    ensure(picks.get() == 1, "  it doesn't tell what is picked")?;
    tabs.set_names(&names[..2], 1);
    settle(&window)?;
    ensure(tabs.picked() == Some(1), "  another one is picked")?;
    ensure(
        there(0) && there(1),
        "  one is missing although there is room",
    )?;
    window.destroy();
    Ok(())
}

/// A page that says something else comes in as another page does, with its new height at the end.
fn check_renewed_page() -> Outcome {
    let text = gtk::Label::new(Some("One line"));
    let pages = Pages::new(&[text.upcast_ref()]);
    let window = shown(&pages)?;
    let before = pages.height();
    pages.renew(true, || text.set_text("One line\nand another one"));
    ensure(pages.is_moving(), "  it changes at once")?;
    ensure(
        run_until(ARRIVES, || !pages.is_moving() && pages.height() > before),
        "  it never has its new height",
    )?;
    window.destroy();
    Ok(())
}

/// The button finishes its turn before it goes, and turns as long as the work goes on.
fn check_turn() -> Outcome {
    let button = TurnButton::back();
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    line.append(&button);
    line.append(&gtk::Label::new(Some("Beside")));
    let window = shown(&line)?;
    ensure(!button.gets_focus_on_click(), "  a click takes the focus")?;
    button.emit_clicked();
    button.set_there(false);
    ensure(!button.is_there(), "  it says that it is there")?;
    ensure(button.is_visible(), "  it goes before it has turned")?;
    ensure(
        run_until(ARRIVES, || !button.is_visible()),
        "  it never goes",
    )?;
    button.set_there(true);
    ensure(button.is_there(), "  it doesn't come back")?;
    button.set_text("Search");
    ensure(button.text() == "Search", "  it has no text")?;
    let glyphs = with_type::<Glyph>(&button);
    let glyph = glyphs.first().ok_or("  no arrow")?;
    button.set_works(true);
    ensure(
        !run_until(Duration::from_millis(1200), || !glyph.is_moving()),
        "  the arrow stops during the work",
    )?;
    button.set_works(false);
    ensure(
        run_until(ARRIVES, || !glyph.is_moving()),
        "  the arrow never stops",
    )?;
    window.destroy();
    Ok(())
}

/// Picking a format changes how all pickers write their color, and says so to remember it.
fn check_color_format() -> Outcome {
    let names = color_picker::Names {
        shade: "Shade",
        hue: "Hue",
        opacity: "Opacity",
        code: "Code",
        before: "Before",
        copy: "Copy",
        copied: "Copied",
        format: "Format",
        screen: "Screen",
    };
    let blue = Color::rgb(0x2f, 0x74, 0xd0);
    let pickers = [(); 2].map(|()| ColorPicker::new(names, &[], blue));
    let window = shown(&pickers[0])?;
    let kept = Rc::new(Cell::new(Format::Hex));
    let keeps = Rc::clone(&kept);
    color_picker::keep_format(move |format| keeps.set(format));
    let formats = with_type::<Segments>(&pickers[0]);
    let rgb = formats.first().and_then(|formats| formats.option(1));
    let rgb = rgb.and_downcast::<gtk::Button>().ok_or("  no formats")?;
    rgb.emit_clicked();
    let codes = pickers.each_ref().map(ColorPicker::code);
    let later = ColorPicker::new(names, &[], blue).code();
    color_picker::set_format(Format::Hex);
    ensure(kept.get() == Format::Rgb, "nobody is told")?;
    ensure(
        codes
            .iter()
            .chain([&later])
            .all(|code| code == "rgb(47, 116, 208)"),
        &format!("the codes are {codes:?} and {later}"),
    )?;
    window.destroy();
    Ok(())
}

/// Going through the fonts changes nothing. Picking one says so, also one whose only style is the
/// usual one.
fn check_font() -> Outcome {
    let names = font_picker::Names {
        search: "Search",
        clear: "Clear",
        fonts: "Fonts",
        style: "Style",
        size: "Size",
        steps: Names {
            less: "Less",
            more: "More",
        },
        sample: "Sample",
        nothing: "Nothing",
    };
    let font = gtk::pango::FontDescription::from_string("No Such Font 11");
    let picker = FontPicker::new(names, &font, false);
    let told: Rc<RefCell<Vec<String>>> = Rc::default();
    let list = Rc::clone(&told);
    picker.connect_changed(move |font| list.borrow_mut().push(font.to_string()));
    let window = shown(&picker)?;
    let list = with_type::<gtk::ListView>(&picker);
    let list = list.first().ok_or("  no list")?;
    let fonts = list
        .model()
        .and_downcast::<gtk::SingleSelection>()
        .ok_or("  no list of fonts")?;
    ensure(fonts.n_items() > 0, "there are no fonts to test with")?;
    fonts.set_selected(0);
    ensure(told.borrow().is_empty(), "going to a font picks it")?;
    list.emit_by_name::<()>("activate", &[&0_u32]);
    ensure(
        told.borrow().len() == 1,
        &format!("one pick told {:?}", told.borrow()),
    )?;
    window.destroy();
    Ok(())
}

/// A row that was searched comes to the middle, upward too, and then the page rests.
fn check_reveal() -> Outcome {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    column.set_margin_top(7);
    let rows: Vec<gtk::Label> = (0..30)
        .map(|_| {
            let row = gtk::Label::new(Some("Row"));
            row.set_size_request(-1, 41);
            column.append(&row);
            row
        })
        .collect();
    let area = gtk::ScrolledWindow::builder()
        .child(&column)
        .height_request(300)
        .build();
    let window = shown(&area)?;
    let place = area.vadjustment();
    for index in [20, 12, 0, 29] {
        let row = rows.get(index).ok_or("  no row")?;
        reveal(row);
        run_until(Duration::from_millis(1500), || false);
        let there = place.value();
        let moves = Cell::new(false);
        run_until(Duration::from_millis(200), || {
            moves.set(moves.get() || (place.value() - there).abs() > 0.0);
            false
        });
        ensure(!moves.get(), &format!("row {index}: the page never rests"))?;
        let middle = row.compute_bounds(&area).ok_or("  no place")?.center().y();
        let off = (f64::from(middle) - place.page_size() / 2.0).abs();
        let is_end = there <= 0.0 || there >= place.upper() - place.page_size();
        ensure(
            is_end || off <= 1.0,
            &format!("row {index} is {off} px beside the middle"),
        )?;
    }
    window.destroy();
    Ok(())
}

/// With several answers Enter takes the one that is meant, each says which it is, and closing it
/// from elsewhere is no answer. A message has one button, which closes it.
fn check_choice() -> Outcome {
    let open = |answers: &Rc<RefCell<Vec<Option<usize>>>>| {
        let list = Rc::clone(answers);
        choose(
            None,
            ("Whose keys are they?", "Several lines\nof text"),
            &["Replace", "Choose New Keys…"],
            1,
            "Cancel",
            move |answer| list.borrow_mut().push(answer),
        )
    };
    for (button, expected) in [(0, None), (1, Some(0)), (2, Some(1))] {
        let answers = Rc::default();
        let window = open(&answers);
        settle(&window)?;
        // Not those of a title bar, which there is where the compositor draws none.
        let buttons = all::<gtk::Button>(&window.child().ok_or("  nothing in it")?);
        ensure(buttons.len() == 3, "  it doesn't have three buttons")?;
        ensure(
            window.default_widget().as_ref() == Some(buttons[2].upcast_ref()),
            "  Enter doesn't take the answer that is meant",
        )?;
        buttons[button].emit_clicked();
        let answers = answers.borrow().clone();
        ensure(
            answers == [expected],
            &format!("  button {button} answers {answers:?}"),
        )?;
    }
    let answers = Rc::default();
    let window = open(&answers);
    settle(&window)?;
    window.close();
    ensure(*answers.borrow() == [None], "  closing it is an answer")?;
    let window = tell(None, "Nothing to import", "<b>It is all there</b>", "Close");
    settle(&window)?;
    let shown = all::<gtk::Label>(window.upcast_ref());
    ensure(
        shown
            .iter()
            .any(|label| label.label() == "<b>It is all there</b>" && !label.uses_markup()),
        "  the message isn't plain text",
    )?;
    let buttons = all::<gtk::Button>(&window.child().ok_or("  nothing in it")?);
    ensure(buttons.len() == 1, "  a message has more than one button")?;
    buttons[0].emit_clicked();
    ensure(
        !window.is_visible(),
        "  the button doesn't close the message",
    )
}

/// A question is answered once, and closing its window means no.
fn check_question() -> Outcome {
    let question = Question {
        title: "Forget it?",
        text: "",
        cancel: "Cancel",
        action: "Forget",
        weight: Weight::Removes,
    };
    for (class, expected) in [(Some("destructive-action"), true), (None, false)] {
        let answers: Rc<RefCell<Vec<bool>>> = Rc::default();
        let list = Rc::clone(&answers);
        let window = ask(None, question, move |yes| list.borrow_mut().push(yes));
        settle(&window)?;
        match class {
            Some(class) => with_class::<gtk::Button>(&window, class)
                .first()
                .ok_or("  no button that does it")?
                .emit_clicked(),
            None => window.close(),
        }
        let answers = answers.borrow().clone();
        ensure(
            answers == [expected],
            &format!("the answers are {answers:?}"),
        )?;
    }
    Ok(())
}

/// A password is hidden until its eye is clicked, and its characters are counted.
fn check_password() -> Outcome {
    let password = Password::new();
    password.entry().set_text("correct horse");
    let window = shown(&password)?;
    let find = |class: &str| {
        let mut part = password.first_child();
        while let Some(widget) = part {
            if widget.has_css_class(class) {
                return Some(widget);
            }
            part = widget.next_sibling();
        }
        None
    };
    let text = password
        .entry()
        .first_child()
        .and_downcast::<gtk::Text>()
        .ok_or("  no text")?;
    let count = find("st-count").and_downcast::<gtk::Label>();
    ensure(
        count.is_some_and(|count| count.text() == "13"),
        "the characters aren't counted",
    )?;
    ensure(!text.property::<bool>("visibility"), "it isn't hidden")?;
    ensure(password.has_css_class("hidden"), "it doesn't look hidden")?;
    let eye = find("st-eye")
        .and_downcast::<gtk::ToggleButton>()
        .ok_or("  no eye")?;
    eye.set_active(true);
    ensure(text.property::<bool>("visibility"), "it isn't shown")?;
    ensure(!password.has_css_class("hidden"), "it still looks hidden")?;
    window.destroy();
    Ok(())
}

/// When a tab shows a page that ends below the area, it scrolls: to the end of the page, or as far
/// as the tabs stay in view.
fn check_tabs_scroll() -> Outcome {
    let check = || {
        let page = |height: i32| {
            let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
            page.set_size_request(-1, height);
            page
        };
        let sizes = [40, 200, 900].map(page);
        let whole = tabs(&[
            ("Low", sizes[0].upcast_ref()),
            ("High", sizes[1].upcast_ref()),
            ("Higher", sizes[2].upcast_ref()),
        ]);
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.append(&page(250));
        column.append(&whole);
        let area = gtk::ScrolledWindow::builder()
            .child(&column)
            .height_request(400)
            .build();
        let window = shown(&area)?;
        let (Some(bar), Some(pages)) = (
            whole.first_child().and_downcast::<Segments>(),
            whole.last_child().and_downcast::<Pages>(),
        ) else {
            return Err("  no tabs".to_owned());
        };
        for (index, all) in [(1, true), (0, true), (2, false)] {
            bar.pick(index);
            ensure(
                run_until(ARRIVES, || !pages.is_moving()),
                "the page never rests",
            )?;
            settle(&window)?;
            let top = bar.compute_bounds(&area).ok_or("  no place")?.y();
            let shown = pages.compute_bounds(&area).ok_or("  no place")?;
            let end = shown.y() + shown.height();
            let height = f32::from(i16::try_from(area.height()).unwrap_or(i16::MAX));
            ensure(top >= 0.0, &format!("tab {index}: the tabs are at {top}"))?;
            ensure(
                (end <= height) == all,
                &format!("tab {index}: the page ends at {end} of {height}"),
            )?;
        }
        window.destroy();
        Ok(())
    };
    check()?;
    animated(check)
}

/// What is unfolded gets the height it wants also where there is little room: with less than that
/// its end would be cut off.
fn check_unfold_height() -> Outcome {
    let part = gtk::ScrolledWindow::builder()
        .min_content_height(40)
        .child(&gtk::Box::builder().height_request(120).build())
        .propagate_natural_height(true)
        .build();
    let (_, wanted, _, _) = part.measure(gtk::Orientation::Vertical, 200);
    let unfold = Unfold::new(&part);
    unfold.set_open(true);
    unfold.arrive();
    let (least, _, _, _) = unfold.measure(gtk::Orientation::Vertical, 200);
    ensure(
        wanted >= 120 && least == wanted,
        &format!("  {least} px instead of {wanted} px"),
    )
}

/// What is unfolded cuts nothing off, so the ring of a focused button at its edge shows, while
/// what is on its way or folded away shows nothing beside its part.
fn check_unfold_edges() -> Outcome {
    let unfold = Unfold::new(&gtk::Button::with_label("Last"));
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    column.append(&unfold);
    let window = gtk::Window::builder().child(&column).build();
    window.present();
    let cuts = || unfold.overflow() == gtk::Overflow::Hidden;
    ensure(cuts(), "  what is folded away isn't cut off")?;
    unfold.set_open(true);
    let moves = unfold.is_moving();
    ensure(moves == cuts(), "  it isn't cut off on its way open")?;
    ensure(
        run_until(Duration::from_secs(5), || !unfold.is_moving()) && !cuts(),
        "  the ring of a focused button at the edge is cut off",
    )?;
    unfold.set_open(false);
    ensure(cuts(), "  it isn't cut off while it folds away")?;
    window.destroy();
    Ok(())
}

/// What unfolds below the area scrolls into view, unless the user looks at something else.
fn check_unfold_scroll() -> Outcome {
    let check = || {
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let parts: Vec<Unfold> = (0..12)
            .map(|_| {
                let (row, inside) = (gtk::Label::new(Some("Row")), gtk::Label::new(None));
                row.set_size_request(-1, 50);
                inside.set_size_request(-1, 60);
                let part = Unfold::new(&inside);
                column.append(&row);
                column.append(&part);
                part
            })
            .collect();
        let area = gtk::ScrolledWindow::builder()
            .child(&column)
            .width_request(400)
            .height_request(275)
            .build();
        let window = shown(&area)?;
        for (index, moves) in [(11, false), (0, false), (3, true)] {
            let part = parts.get(index).ok_or("  no part")?;
            part.set_open(true);
            ensure(
                run_until(ARRIVES, || !part.is_moving()),
                "a part never rests",
            )?;
            settle(&window)?;
            ensure(
                (area.vadjustment().value() > 0.0) == moves,
                &format!("part {index}: scrolled by {}", area.vadjustment().value()),
            )?;
        }
        window.destroy();
        Ok(())
    };
    check()?;
    animated(check)
}

/// Tabs are tabs for screen readers and show their page, and a glyph comes to rest.
fn check_tabs() -> Outcome {
    animated(|| {
        let pages = ["One", "Two"].map(|name| gtk::Label::new(Some(name)));
        let whole = tabs(&[
            ("One", pages[0].upcast_ref()),
            ("Two", pages[1].upcast_ref()),
        ]);
        let icon = Glyph::new(glyph::Shape::Chevron, 0.0);
        whole.append(&icon);
        let window = shown(&whole)?;
        let bar = whole
            .first_child()
            .and_downcast::<Segments>()
            .ok_or("  no tabs")?;
        ensure(
            gtk::test_accessible_has_role(&bar, gtk::AccessibleRole::TabList),
            "the tabs are none for screen readers",
        )?;
        bar.pick(1);
        icon.set_level(1.0);
        ensure(icon.is_moving(), "the icon doesn't change its shape")?;
        ensure(
            run_until(ARRIVES, || !bar.is_moving() && !icon.is_moving()),
            "they never rest",
        )?;
        ensure(
            run_until(ARRIVES, || {
                pages[1].is_child_visible() && !pages[0].is_mapped()
            }),
            "the second page isn't shown",
        )?;
        window.destroy();
        Ok(())
    })
}

/// A check box and a meter are what they are for screen readers too.
fn check_roles() -> Outcome {
    let check = Check::new("Left");
    let meter = Meter::new();
    meter.set(0.4, "40 of 100");
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    column.append(&check);
    column.append(&meter);
    let window = shown(&column)?;
    ensure(
        gtk::test_accessible_has_role(&check, gtk::AccessibleRole::Checkbox),
        "the check box isn't one for screen readers",
    )?;
    ensure(
        gtk::test_accessible_has_role(&meter, gtk::AccessibleRole::Meter),
        "the meter isn't one for screen readers",
    )?;
    ensure(check.activate() && check.is_active(), "it can't be checked")?;
    ensure(check.has_css_class("on"), "it doesn't look checked")?;
    window.destroy();
    Ok(())
}

/// The look as every wish asks for it, on a window with the controls, without a CSS error.
fn check_stylesheets() -> Outcome {
    let display = gtk::gdk::Display::default().ok_or("  no display")?;
    let sheet = Sheet::install(&display);
    let errors: Rc<RefCell<String>> = Rc::default();
    let list = Rc::clone(&errors);
    sheet
        .provider()
        .connect_parsing_error(move |_, section, error| {
            sway_things_core::pushln!(list.borrow_mut(), "  {}: {error}", section.to_str());
        });
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.add_css_class(ROOT);
    content.append(&Switch::new());
    content.append(&WaitButton::new("Connect"));
    content.append(&gtk::Entry::new());
    content.append(&gtk::DropDown::from_strings(&["One", "Two"]));
    content.append(&gtk::Scale::with_range(
        gtk::Orientation::Horizontal,
        0.0,
        1.0,
        0.1,
    ));
    let window = shown(&content)?;
    for (dark, high_contrast) in [(false, false), (false, true), (true, false), (true, true)] {
        sheet.show(Wishes {
            dark,
            high_contrast,
            still: false,
            accent: Color::rgb(0x28, 0x55, 0x77),
        });
        wait_for_paint(&window)?;
    }
    window.destroy();
    sheet.remove(&display);
    let errors = errors.take();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// The checks of this module.
#[expect(clippy::too_many_lines, reason = "a list of checks")]
pub(crate) fn check_components() -> Vec<(String, Outcome)> {
    vec![
        (
            "components: a switch without a wait".to_owned(),
            check_instant(),
        ),
        (
            "components: a switch and every answer".to_owned(),
            check_answers(),
        ),
        (
            "components: a switch while the system changes by itself".to_owned(),
            check_expected(),
        ),
        (
            "components: a switch moves and rests".to_owned(),
            check_moves(),
        ),
        ("components: a button that waits".to_owned(), check_button()),
        (
            "components: the picture of a keyboard".to_owned(),
            check_key_picture(),
        ),
        (
            "components: a wait that began before it was shown".to_owned(),
            check_shown_later(),
        ),
        (
            "components: a long command has room for all its lines".to_owned(),
            check_long_command(),
        ),
        (
            "components: an announcement without an accessibility service".to_owned(),
            check_announce(),
        ),
        (
            "components: a folding part turns with its title, and can open at once".to_owned(),
            check_folding(),
        ),
        (
            "components: a window that closes is freed".to_owned(),
            check_windows_go(),
        ),
        (
            "components: a message unfolds and closes".to_owned(),
            check_message(),
        ),
        (
            "components: options with a highlight that glides".to_owned(),
            check_segments(),
        ),
        (
            "components: a tag that goes from edge to edge".to_owned(),
            check_tag(),
        ),
        (
            "components: a number whose buttons repeat".to_owned(),
            check_number(),
        ),
        (
            "components: a slider whose mark holds its handle".to_owned(),
            check_mark(),
        ),
        (
            "components: a color that is clicked or typed".to_owned(),
            check_color_picker(),
        ),
        (
            "components: a color from the screen".to_owned(),
            check_loupe(),
        ),
        (
            "components: a date and a time".to_owned(),
            check_date_and_time(),
        ),
        (
            "components: a question with one answer".to_owned(),
            check_question(),
        ),
        (
            "components: a question with several answers, and a message".to_owned(),
            check_choice(),
        ),
        (
            "components: a search and its glass".to_owned(),
            check_search(),
        ),
        (
            "components: a name, a shortcut and an emoji".to_owned(),
            check_small_parts(),
        ),
        (
            "components: pictures to pick one from".to_owned(),
            check_tiles(),
        ),
        (
            "components: a row with a wide picture".to_owned(),
            check_picture_row(),
        ),
        (
            "components: a row of pictures that goes on sideways".to_owned(),
            check_shelf(),
        ),
        (
            "components: a head that stays while the rest scrolls".to_owned(),
            check_pinned(),
        ),
        (
            "components: a value typed into a slider".to_owned(),
            check_typed_value(),
        ),
        ("components: the text of a file".to_owned(), check_code()),
        (
            "components: a drop-down and a field".to_owned(),
            check_choices(),
        ),
        (
            "components: a drop-down at the edge".to_owned(),
            check_choices_stay_inside(),
        ),
        (
            "components: a message and its page".to_owned(),
            check_message_and_page(),
        ),
        (
            "components: the sidebar".to_owned(),
            animated(check_sidebar),
        ),
        (
            "components: the keys in the sidebar".to_owned(),
            check_sidebar_keys(),
        ),
        ("components: a page that comes in".to_owned(), check_scene()),
        ("components: Enter in a field".to_owned(), check_taken()),
        ("components: a font".to_owned(), check_font()),
        ("components: radio buttons".to_owned(), check_radio()),
        (
            "components: rows change their places".to_owned(),
            animated(check_reorder),
        ),
        (
            "components: room for a row from another list".to_owned(),
            animated(check_room),
        ),
        (
            "components: some of several, in an order".to_owned(),
            animated(check_checklist),
        ),
        (
            "components: numbers that go to another display".to_owned(),
            animated(check_places),
        ),
        (
            "components: an option that comes and goes".to_owned(),
            animated(check_offer),
        ),
        (
            "components: more tabs than room".to_owned(),
            check_many_tabs(),
        ),
        (
            "components: a page that says something else".to_owned(),
            animated(check_renewed_page),
        ),
        (
            "components: an arrow that turns".to_owned(),
            animated(check_turn),
        ),
        (
            "components: the format of colors".to_owned(),
            check_color_format(),
        ),
        (
            "components: a row that was searched".to_owned(),
            animated(check_reveal),
        ),
        (
            "components: a password that is counted and shown".to_owned(),
            check_password(),
        ),
        (
            "components: tabs and an icon that move".to_owned(),
            check_tabs(),
        ),
        (
            "components: tabs that scroll to a higher page".to_owned(),
            check_tabs_scroll(),
        ),
        (
            "components: an unfolded part gets the height it wants".to_owned(),
            check_unfold_height(),
        ),
        (
            "components: an unfolded part cuts off no focus ring".to_owned(),
            check_unfold_edges(),
        ),
        (
            "components: a part that unfolds into view".to_owned(),
            check_unfold_scroll(),
        ),
        (
            "components: a check box and a meter".to_owned(),
            check_roles(),
        ),
        (
            "components: the stylesheet of the look".to_owned(),
            check_stylesheets(),
        ),
    ]
}
