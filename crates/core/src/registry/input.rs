// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Settings of the Mouse & Touchpad and Keyboard pages (`man 5 sway-input`).
//!
//! The defaults of libinput options depend on the device (a touchpad without buttons taps by
//! default); the values here are the common ones, and the subtitles of those that vary say so.
//! Pointers and touchpads share most options: [`common`] makes them for either type.

use super::read::{self, ReadError};
use super::{
    Apply, Choice, ConfigFile, Context, Directive, Page, RenderError, Scope, Setting, Value,
};
use crate::command::SwayCmd;
use crate::command::input::{
    AccelProfile, ButtonMap, ClickMethod, DragLock, InputType, ScrollButton, ScrollMethod,
    SendEvents,
};
use crate::i18n::{Msg, Text};
use crate::msg;

const POINTER_EVENTS: &str = "input.pointer.events";
const TOUCHPAD_EVENTS: &str = "input.touchpad.events";
const TOUCHPAD_EVENTS_CHOICES: &[Choice] = &[
    Choice::new("enabled", msg!("On")),
    Choice::new("disabled", msg!("Off")),
    Choice::new(
        "disabled_on_external_mouse",
        msg!("Off while a mouse is connected"),
    ),
];
const KEYBOARD_EVENTS: &str = "input.keyboard.events";
const TAP: &str = "input.touchpad.tap";
const TAP_BUTTON_MAP: &str = "input.touchpad.tap_button_map";
const DRAG: &str = "input.touchpad.drag";
const DRAG_LOCK: &str = "input.touchpad.drag_lock";
const DWT: &str = "input.touchpad.dwt";
const DWTP: &str = "input.touchpad.dwtp";
const CLICK_METHOD: &str = "input.touchpad.click_method";
const CLICKFINGER_BUTTON_MAP: &str = "input.touchpad.clickfinger_button_map";

/// The key of an option that pointers and touchpads share, for each of the two types.
#[derive(Clone, Copy)]
struct Shared {
    pointer: &'static str,
    touchpad: &'static str,
}

impl Shared {
    /// The key for the devices of `input_type`.
    const fn of(self, input_type: InputType) -> &'static str {
        match input_type {
            InputType::Touchpad => self.touchpad,
            _ => self.pointer,
        }
    }

    /// The key of the setting `ctx` renders.
    fn at(self, ctx: &Context<'_>) -> &'static str {
        match ctx.scope {
            Scope::PerDevice(input_type) => self.of(input_type),
            _ => self.pointer,
        }
    }
}

const POINTER_ACCEL: Shared = Shared {
    pointer: "input.pointer.pointer_accel",
    touchpad: "input.touchpad.pointer_accel",
};
const ACCEL_PROFILE: Shared = Shared {
    pointer: "input.pointer.accel_profile",
    touchpad: "input.touchpad.accel_profile",
};
const NATURAL_SCROLL: Shared = Shared {
    pointer: "input.pointer.natural_scroll",
    touchpad: "input.touchpad.natural_scroll",
};
const SCROLL_FACTOR: Shared = Shared {
    pointer: "input.pointer.scroll_factor",
    touchpad: "input.touchpad.scroll_factor",
};
const SCROLL_METHOD: Shared = Shared {
    pointer: "input.pointer.scroll_method",
    touchpad: "input.touchpad.scroll_method",
};
const SCROLL_BUTTON: Shared = Shared {
    pointer: "input.pointer.scroll_button",
    touchpad: "input.touchpad.scroll_button",
};
const LEFT_HANDED: Shared = Shared {
    pointer: "input.pointer.left_handed",
    touchpad: "input.touchpad.left_handed",
};
const MIDDLE_EMULATION: Shared = Shared {
    pointer: "input.pointer.middle_emulation",
    touchpad: "input.touchpad.middle_emulation",
};

const ACCEL_PROFILES: &[Choice] = &[
    Choice::new("adaptive", msg!("Adaptive")),
    Choice::new("flat", msg!("Flat")),
];
/// Mice and trackpoints scroll with a held button or not at all; touchpads also with two
/// fingers or along the edge.
const POINTER_SCROLL_METHODS: &[Choice] = &[
    Choice::new("none", msg!("None")),
    Choice::new("on_button_down", msg!("While a button is held")),
];
const TOUCHPAD_SCROLL_METHODS: &[Choice] = &[
    Choice::new("two_finger", msg!("Two fingers")),
    Choice::new("edge", msg!("Along the edge")),
    Choice::new("on_button_down", msg!("While a button is held")),
    Choice::new("none", msg!("None")),
];
const SCROLL_BUTTONS: &[Choice] = &[
    Choice::new("button2", msg!("Middle")),
    Choice::new("button3", msg!("Right")),
    Choice::new("button1", msg!("Left")),
    Choice::new("button8", msg!("Back")),
    Choice::new("button9", msg!("Forward")),
    Choice::new("disable", msg!("None")),
];
const BUTTON_MAPS: &[Choice] = &[
    Choice::new("lrm", msg!("Left, right, middle")),
    Choice::new("lmr", msg!("Left, middle, right")),
];
const DRAG_LOCKS: &[Choice] = &[
    Choice::new("disabled", msg!("Off")),
    Choice::new("enabled", msg!("Until a short pause")),
    Choice::new("enabled_sticky", msg!("Until the next tap")),
];
const CLICK_METHODS: &[Choice] = &[
    Choice::new("button_areas", msg!("Areas at the bottom")),
    Choice::new("clickfinger", msg!("Number of fingers")),
    Choice::new("none", msg!("None")),
];
/// The keyboard layouts.
pub const XKB_LAYOUT: &str = "input.keyboard.xkb_layout";
/// The variants of the keyboard layouts, one per layout.
pub const XKB_VARIANT: &str = "input.keyboard.xkb_variant";
/// The keyboard model.
pub const XKB_MODEL: &str = "input.keyboard.xkb_model";
/// The XKB options.
pub const XKB_OPTIONS: &str = "input.keyboard.xkb_options";
/// How long a key is held before it repeats.
pub const REPEAT_DELAY: &str = "input.keyboard.repeat_delay";
const REPEAT_RATE: &str = "input.keyboard.repeat_rate";
const XKB_NUMLOCK: &str = "input.keyboard.xkb_numlock";
const XKB_CAPSLOCK: &str = "input.keyboard.xkb_capslock";

/// sway's words for `events` in a config file (`toggle` only works at runtime).
fn read_events(args: &[String]) -> Result<SendEvents, ReadError> {
    let word = read::first(args)?;
    [
        ("enabled", SendEvents::Enabled),
        ("disabled", SendEvents::Disabled),
        (
            "disabled_on_external_mouse",
            SendEvents::DisabledOnExternalMouse,
        ),
    ]
    .into_iter()
    .find(|(name, _)| word.eq_ignore_ascii_case(name))
    .map(|(_, events)| events)
    .ok_or_else(|| {
        ReadError::Rejected(
            Text::new(msg!(
                "expected enabled, disabled or disabled_on_external_mouse, got {word}"
            ))
            .arg("word", word),
        )
    })
}

/// A device switched on or off: on means `events enabled`.
fn on_off_events(ctx: &Context<'_>, key: &'static str) -> Result<Vec<SwayCmd>, RenderError> {
    let events = if ctx.bool(key)? {
        SendEvents::Enabled
    } else {
        SendEvents::Disabled
    };
    Ok(vec![ctx.input()?.events(events)])
}

/// An on/off `events` setting read from a line: only `enabled` is on. A touchpad mode on a
/// device of another type is one the setting can't show.
fn read_on_off_events(args: &[String]) -> Result<Value, ReadError> {
    match read_events(args)? {
        SendEvents::Enabled => Ok(Value::Bool(true)),
        SendEvents::Disabled => Ok(Value::Bool(false)),
        SendEvents::DisabledOnExternalMouse => Err(ReadError::Unsupported(
            msg!("only touchpads can be off while a mouse is connected").into(),
        )),
    }
}

/// An on/off option as sway reads it: `parse_boolean(…, true)`, so `toggle` is off.
fn read_switch(args: &[String]) -> Result<Value, ReadError> {
    Ok(Value::Bool(read::boolean(read::first(args)?, true)))
}

/// `pointer_accel`: sway rejects a speed outside [-1, 1].
fn read_accel(args: &[String]) -> Result<Value, ReadError> {
    let speed = read::float(read::first(args)?)?;
    if (-1.0..=1.0).contains(&speed) {
        Ok(Value::Decimal(speed))
    } else {
        Err(ReadError::Rejected(
            Text::new(msg!("out of range [-1, 1]: {speed}")).arg("speed", speed),
        ))
    }
}

/// `scroll_factor`: sway rejects a negative one; the setting holds up to [`MAX_SCROLL_FACTOR`].
fn read_scroll_factor(args: &[String]) -> Result<Value, ReadError> {
    let factor = read::float(read::first(args)?)?;
    if factor < 0.0 {
        Err(ReadError::Rejected(
            Text::new(msg!("the scroll factor can't be negative: {factor}")).arg("factor", factor),
        ))
    } else if factor > MAX_SCROLL_FACTOR {
        Err(ReadError::Unsupported(
            Text::new(msg!("a scroll factor above {max_scroll_factor}: {factor}"))
                .arg("max_scroll_factor", MAX_SCROLL_FACTOR)
                .arg("factor", factor),
        ))
    } else {
        Ok(Value::Decimal(factor))
    }
}

/// The largest scroll factor the setting holds; sway sets no limit.
const MAX_SCROLL_FACTOR: f64 = 10.0;

/// `scroll_button`: the buttons the setting offers. sway also takes other button names and event
/// codes, which the setting can't show.
fn read_scroll_button(args: &[String]) -> Result<Value, ReadError> {
    let word = read::first(args)?;
    if SCROLL_BUTTONS.iter().any(|choice| choice.id == word) {
        Ok(Value::Choice(word.to_owned()))
    } else {
        Err(ReadError::Unsupported(
            Text::new(msg!("a scroll button the setting doesn't offer: {word}")).arg("word", word),
        ))
    }
}

/// `drag_lock`: `enabled_sticky` (sway 1.11), otherwise on or off as `parse_boolean` reads it.
fn read_drag_lock(args: &[String]) -> Result<Value, ReadError> {
    let word = read::first(args)?;
    let id = if word == "enabled_sticky" {
        "enabled_sticky"
    } else if read::boolean(word, true) {
        "enabled"
    } else {
        "disabled"
    };
    Ok(Value::Choice(id.to_owned()))
}

fn button_map(id: &str) -> ButtonMap {
    if id == "lmr" {
        ButtonMap::Lmr
    } else {
        ButtonMap::Lrm
    }
}

pub(super) fn settings() -> Vec<Setting> {
    let mut settings = mouse_touchpad();
    settings.extend(keyboard());
    settings
}

/// The settings of the Mouse & Touchpad page: each section starts with switching the devices on
/// and off, then the options both types share, then those of touchpads only.
fn mouse_touchpad() -> Vec<Setting> {
    let pointer = Scope::PerDevice(InputType::Pointer);
    let touchpad = Scope::PerDevice(InputType::Touchpad);
    let mut settings = vec![
        Setting::toggle(POINTER_EVENTS, Page::MouseTouchpad, true)
            .section(msg!("Mouse"))
            .title(msg!("Enabled"))
            .subtitle(msg!("Off ignores the mouse until it is turned on again"))
            .keywords(&[
                msg!("mouse"),
                msg!("trackpoint"),
                msg!("disable"),
                msg!("turn off"),
            ])
            .scope(pointer)
            .apply(Apply::Risky)
            .sway(
                Directive::input("events"),
                ConfigFile::Input,
                |ctx| on_off_events(ctx, POINTER_EVENTS),
                read_on_off_events,
            )
            .build(),
    ];
    settings.extend(common(InputType::Pointer));
    settings.push(
        Setting::choice(
            TOUCHPAD_EVENTS,
            Page::MouseTouchpad,
            "enabled",
            TOUCHPAD_EVENTS_CHOICES,
        )
        .section(msg!("Touchpad"))
        .title(msg!("Enabled"))
        .subtitle(msg!("Off ignores the touchpad until it is turned on again"))
        .keywords(&[
            msg!("touchpad"),
            msg!("trackpad"),
            msg!("disable"),
            msg!("turn off"),
            msg!("palm"),
        ])
        .scope(touchpad)
        .apply(Apply::Risky)
        .sway(
            Directive::input("events"),
            ConfigFile::Input,
            |ctx| {
                let events = match ctx.choice(TOUCHPAD_EVENTS)? {
                    "disabled" => SendEvents::Disabled,
                    "disabled_on_external_mouse" => SendEvents::DisabledOnExternalMouse,
                    _ => SendEvents::Enabled,
                };
                Ok(vec![ctx.input()?.events(events)])
            },
            |args| {
                let id = match read_events(args)? {
                    SendEvents::Enabled => "enabled",
                    SendEvents::Disabled => "disabled",
                    SendEvents::DisabledOnExternalMouse => "disabled_on_external_mouse",
                };
                Ok(Value::Choice(id.to_owned()))
            },
        )
        .build(),
    );
    settings.extend(touchpad_only());
    settings.extend(common(InputType::Touchpad));
    settings
}

/// The options pointers and touchpads share, for the devices of `input_type`.
#[expect(
    clippy::too_many_lines,
    reason = "one builder per setting, read best as a list"
)]
fn common(input_type: InputType) -> Vec<Setting> {
    let scope = Scope::PerDevice(input_type);
    let touchpad = input_type == InputType::Touchpad;
    let section = if touchpad {
        msg!("Touchpad")
    } else {
        msg!("Mouse")
    };
    // The words of pointers or of touchpads.
    let keywords = |words: [&'static [Msg]; 2]| words[usize::from(touchpad)];
    vec![
        Setting::decimal(
            POINTER_ACCEL.of(input_type),
            Page::MouseTouchpad,
            0.0,
            -1.0,
            1.0,
        )
        .section(section)
        .title(msg!("Pointer speed"))
        .slider(-1.0, 1.0, 0.05)
        .keywords(keywords([
            &[
                msg!("mouse"),
                msg!("trackpoint"),
                msg!("acceleration"),
                msg!("sensitivity"),
                msg!("dpi"),
            ],
            &[
                msg!("touchpad"),
                msg!("trackpad"),
                msg!("acceleration"),
                msg!("sensitivity"),
                msg!("dpi"),
            ],
        ]))
        .scope(scope)
        .sway(
            Directive::input("pointer_accel"),
            ConfigFile::Input,
            |ctx| {
                Ok(vec![
                    ctx.input()?
                        .pointer_accel(ctx.decimal(POINTER_ACCEL.at(ctx))?)?,
                ])
            },
            read_accel,
        )
        .build(),
        Setting::choice(
            ACCEL_PROFILE.of(input_type),
            Page::MouseTouchpad,
            "adaptive",
            ACCEL_PROFILES,
        )
        .section(section)
        .title(msg!("Acceleration"))
        .subtitle(msg!(
            "Adaptive moves farther the faster you move. Flat keeps the same speed."
        ))
        .keywords(keywords([
            &[
                msg!("mouse"),
                msg!("trackpoint"),
                msg!("acceleration profile"),
                msg!("gaming"),
            ],
            &[
                msg!("touchpad"),
                msg!("trackpad"),
                msg!("acceleration profile"),
            ],
        ]))
        .scope(scope)
        .sway(
            Directive::input("accel_profile"),
            ConfigFile::Input,
            |ctx| {
                let profile = match ctx.choice(ACCEL_PROFILE.at(ctx))? {
                    "flat" => AccelProfile::Flat,
                    _ => AccelProfile::Adaptive,
                };
                Ok(vec![ctx.input()?.accel_profile(profile)])
            },
            |args| read::choice(read::first(args)?, &["adaptive", "flat"], false),
        )
        .build(),
        Setting::toggle(NATURAL_SCROLL.of(input_type), Page::MouseTouchpad, false)
            .section(section)
            .title(msg!("Natural scrolling"))
            .subtitle(msg!("Content moves with your fingers, like on a phone"))
            .keywords(keywords([
                &[
                    msg!("mouse"),
                    msg!("trackpoint"),
                    msg!("reverse"),
                    msg!("invert"),
                    msg!("scroll direction"),
                ],
                &[
                    msg!("touchpad"),
                    msg!("trackpad"),
                    msg!("reverse"),
                    msg!("invert"),
                    msg!("scroll direction"),
                ],
            ]))
            .scope(scope)
            .sway(
                Directive::input("natural_scroll"),
                ConfigFile::Input,
                |ctx| {
                    Ok(vec![
                        ctx.input()?
                            .natural_scroll(ctx.bool(NATURAL_SCROLL.at(ctx))?),
                    ])
                },
                read_switch,
            )
            .build(),
        Setting::decimal(
            SCROLL_FACTOR.of(input_type),
            Page::MouseTouchpad,
            1.0,
            0.0,
            MAX_SCROLL_FACTOR,
        )
        .section(section)
        .title(msg!("Scroll speed"))
        .subtitle(msg!(
            "How far one step of scrolling goes, where 1 changes nothing"
        ))
        .slider(0.1, 5.0, 0.1)
        .keywords(keywords([
            &[
                msg!("mouse"),
                msg!("trackpoint"),
                msg!("scroll factor"),
                msg!("wheel"),
            ],
            &[msg!("touchpad"), msg!("trackpad"), msg!("scroll factor")],
        ]))
        .scope(scope)
        .sway(
            Directive::input("scroll_factor"),
            ConfigFile::Input,
            |ctx| {
                Ok(vec![
                    ctx.input()?
                        .scroll_factor(ctx.decimal(SCROLL_FACTOR.at(ctx))?)?,
                ])
            },
            read_scroll_factor,
        )
        .build(),
        Setting::choice(
            SCROLL_METHOD.of(input_type),
            Page::MouseTouchpad,
            if touchpad { "two_finger" } else { "none" },
            if touchpad {
                TOUCHPAD_SCROLL_METHODS
            } else {
                POINTER_SCROLL_METHODS
            },
        )
        .section(section)
        .title(msg!("Scroll method"))
        .subtitle(msg!(
            "Unless set, the device decides. A trackpoint, for example, scrolls while \
                        the middle button is held."
        ))
        .keywords(keywords([
            &[
                msg!("mouse"),
                msg!("trackpoint"),
                msg!("scrolling"),
                msg!("button scrolling"),
            ],
            &[
                msg!("touchpad"),
                msg!("trackpad"),
                msg!("scrolling"),
                msg!("two finger"),
                msg!("edge scrolling"),
            ],
        ]))
        .scope(scope)
        .sway(
            Directive::input("scroll_method"),
            ConfigFile::Input,
            |ctx| {
                let method = match ctx.choice(SCROLL_METHOD.at(ctx))? {
                    "two_finger" => ScrollMethod::TwoFinger,
                    "edge" => ScrollMethod::Edge,
                    "on_button_down" => ScrollMethod::OnButtonDown,
                    _ => ScrollMethod::None,
                };
                Ok(vec![ctx.input()?.scroll_method(method)])
            },
            |args| {
                read::choice(
                    read::first(args)?,
                    &["none", "two_finger", "edge", "on_button_down"],
                    false,
                )
            },
        )
        .build(),
        Setting::choice(
            SCROLL_BUTTON.of(input_type),
            Page::MouseTouchpad,
            "button2",
            SCROLL_BUTTONS,
        )
        .section(section)
        .title(msg!("Scroll button"))
        .subtitle(msg!(
            "The button to hold while scrolling with a held button"
        ))
        .keywords(keywords([
            &[
                msg!("mouse"),
                msg!("trackpoint"),
                msg!("scrolling"),
                msg!("button scrolling"),
            ],
            &[
                msg!("touchpad"),
                msg!("trackpad"),
                msg!("scrolling"),
                msg!("button scrolling"),
            ],
        ]))
        .scope(scope)
        .sway(
            Directive::input("scroll_button"),
            ConfigFile::Input,
            |ctx| {
                let button = match ctx.choice(SCROLL_BUTTON.at(ctx))? {
                    "disable" => ScrollButton::Disable,
                    "button1" => ScrollButton::Left,
                    "button3" => ScrollButton::Right,
                    "button8" => ScrollButton::Side,
                    "button9" => ScrollButton::Extra,
                    _ => ScrollButton::Middle,
                };
                Ok(vec![ctx.input()?.scroll_button(button)])
            },
            read_scroll_button,
        )
        .build(),
        Setting::toggle(LEFT_HANDED.of(input_type), Page::MouseTouchpad, false)
            .section(section)
            .title(msg!("Left-handed"))
            .subtitle(msg!("Swaps the left and right buttons"))
            .keywords(keywords([
                &[
                    msg!("mouse"),
                    msg!("trackpoint"),
                    msg!("swap buttons"),
                    msg!("primary button"),
                ],
                &[
                    msg!("touchpad"),
                    msg!("trackpad"),
                    msg!("swap buttons"),
                    msg!("primary button"),
                ],
            ]))
            .scope(scope)
            .sway(
                Directive::input("left_handed"),
                ConfigFile::Input,
                |ctx| {
                    Ok(vec![
                        ctx.input()?.left_handed(ctx.bool(LEFT_HANDED.at(ctx))?),
                    ])
                },
                read_switch,
            )
            .build(),
        Setting::toggle(MIDDLE_EMULATION.of(input_type), Page::MouseTouchpad, false)
            .section(section)
            .title(msg!("Middle-click emulation"))
            .subtitle(msg!(
                "Pressing left and right together clicks the middle button. Unless set, \
                            the device decides."
            ))
            .keywords(keywords([
                &[
                    msg!("mouse"),
                    msg!("trackpoint"),
                    msg!("middle button"),
                    msg!("paste"),
                ],
                &[
                    msg!("touchpad"),
                    msg!("trackpad"),
                    msg!("middle button"),
                    msg!("paste"),
                ],
            ]))
            .scope(scope)
            .sway(
                Directive::input("middle_emulation"),
                ConfigFile::Input,
                |ctx| {
                    Ok(vec![
                        ctx.input()?
                            .middle_emulation(ctx.bool(MIDDLE_EMULATION.at(ctx))?),
                    ])
                },
                read_switch,
            )
            .build(),
    ]
}

/// The options of touchpads only.
#[expect(
    clippy::too_many_lines,
    reason = "one builder per setting, read best as a list"
)]
fn touchpad_only() -> Vec<Setting> {
    let touchpad = Scope::PerDevice(InputType::Touchpad);
    vec![
        Setting::toggle(TAP, Page::MouseTouchpad, false)
            .section(msg!("Touchpad"))
            .title(msg!("Tap to click"))
            .subtitle(msg!("Tap the touchpad instead of pressing it. Unless set, the device \
                            decides."))
            .keywords(&[msg!("touchpad"), msg!("trackpad")])
            .scope(touchpad)
            .sway(
                Directive::input("tap"),
                ConfigFile::Input,
                |ctx| Ok(vec![ctx.input()?.tap(ctx.bool(TAP)?)]),
                read_switch,
            )
            .build(),
        Setting::choice(TAP_BUTTON_MAP, Page::MouseTouchpad, "lrm", BUTTON_MAPS)
            .section(msg!("Touchpad"))
            .title(msg!("Tapping with fingers"))
            .subtitle(msg!("The buttons a tap with one, two and three fingers clicks"))
            .keywords(&[msg!("touchpad"), msg!("trackpad"), msg!("tap button map"), msg!("two finger tap"), msg!("right click")])
            .scope(touchpad)
            .sway(
                Directive::input("tap_button_map"),
                ConfigFile::Input,
                |ctx| {
                    Ok(vec![
                        ctx.input()?
                            .tap_button_map(button_map(ctx.choice(TAP_BUTTON_MAP)?)),
                    ])
                },
                |args| read::choice(read::first(args)?, &["lrm", "lmr"], false),
            )
            .build(),
        Setting::toggle(DRAG, Page::MouseTouchpad, true)
            .section(msg!("Touchpad"))
            .title(msg!("Tap and drag"))
            .subtitle(msg!("Tap, then touch again and move to drag"))
            .keywords(&[msg!("touchpad"), msg!("trackpad"), msg!("drag")])
            .scope(touchpad)
            .sway(
                Directive::input("drag"),
                ConfigFile::Input,
                |ctx| Ok(vec![ctx.input()?.drag(ctx.bool(DRAG)?)]),
                read_switch,
            )
            .build(),
        Setting::choice(DRAG_LOCK, Page::MouseTouchpad, "disabled", DRAG_LOCKS)
            .section(msg!("Touchpad"))
            .title(msg!("Drag lock"))
            .subtitle(msg!("Keeps dragging when the finger is lifted"))
            .keywords(&[msg!("touchpad"), msg!("trackpad"), msg!("drag")])
            .scope(touchpad)
            .sway(
                Directive::input("drag_lock"),
                ConfigFile::Input,
                |ctx| {
                    let lock = match ctx.choice(DRAG_LOCK)? {
                        "enabled" => DragLock::Enabled,
                        "enabled_sticky" => DragLock::EnabledSticky,
                        _ => DragLock::Disabled,
                    };
                    Ok(vec![ctx.input()?.drag_lock(lock)])
                },
                read_drag_lock,
            )
            .build(),
        Setting::toggle(DWT, Page::MouseTouchpad, true)
            .section(msg!("Touchpad"))
            .title(msg!("Off while typing"))
            .subtitle(msg!("Ignores the touchpad while you type"))
            .keywords(&[msg!("touchpad"), msg!("trackpad"), msg!("disable while typing"), msg!("palm")])
            .scope(touchpad)
            .sway(
                Directive::input("dwt"),
                ConfigFile::Input,
                |ctx| Ok(vec![ctx.input()?.dwt(ctx.bool(DWT)?)]),
                read_switch,
            )
            .build(),
        Setting::toggle(DWTP, Page::MouseTouchpad, true)
            .section(msg!("Touchpad"))
            .title(msg!("Off while using the trackpoint"))
            .subtitle(msg!("Ignores the touchpad while the trackpoint is used"))
            .keywords(&[msg!("touchpad"), msg!("trackpad"), msg!("trackpoint"), msg!("disable while trackpointing")])
            .scope(touchpad)
            .sway(
                Directive::input("dwtp"),
                ConfigFile::Input,
                |ctx| Ok(vec![ctx.input()?.dwtp(ctx.bool(DWTP)?)]),
                read_switch,
            )
            .build(),
        Setting::choice(CLICK_METHOD, Page::MouseTouchpad, "button_areas", CLICK_METHODS)
            .section(msg!("Touchpad"))
            .title(msg!("Right click"))
            .subtitle(msg!("Press the bottom right corner, or press with two fingers. Unless set, \
                            the device decides."))
            .keywords(&[msg!("touchpad"), msg!("trackpad"), msg!("click method"), msg!("clickfinger"), msg!("button areas")])
            .scope(touchpad)
            .sway(
                Directive::input("click_method"),
                ConfigFile::Input,
                |ctx| {
                    let method = match ctx.choice(CLICK_METHOD)? {
                        "clickfinger" => ClickMethod::Clickfinger,
                        "none" => ClickMethod::None,
                        _ => ClickMethod::ButtonAreas,
                    };
                    Ok(vec![ctx.input()?.click_method(method)])
                },
                |args| {
                    read::choice(
                        read::first(args)?,
                        &["none", "button_areas", "clickfinger"],
                        false,
                    )
                },
            )
            .build(),
        Setting::choice(CLICKFINGER_BUTTON_MAP, Page::MouseTouchpad, "lrm", BUTTON_MAPS)
            .section(msg!("Touchpad"))
            .title(msg!("Pressing with fingers"))
            .subtitle(msg!("The buttons a press with one, two and three fingers clicks, when the number of fingers decides"))
            .keywords(&[msg!("touchpad"), msg!("trackpad"), msg!("clickfinger button map"), msg!("right click")])
            .scope(touchpad)
            .sway(
                Directive::input("clickfinger_button_map"),
                ConfigFile::Input,
                |ctx| {
                    Ok(vec![
                        ctx.input()?
                            .clickfinger_button_map(button_map(ctx.choice(CLICKFINGER_BUTTON_MAP)?)),
                    ])
                },
                |args| read::choice(read::first(args)?, &["lrm", "lmr"], false),
            )
            .build(),
    ]
}

/// The settings of the Keyboard page: switching keyboards on and off, the keymap (layouts with
/// their variants, the model), the XKB options, then typing.
#[expect(
    clippy::too_many_lines,
    reason = "one builder per setting, read best as a list"
)]
fn keyboard() -> Vec<Setting> {
    let keyboard = Scope::PerDevice(InputType::Keyboard);
    vec![
        Setting::toggle(KEYBOARD_EVENTS, Page::Keyboard, true)
            .section(msg!("Keyboard"))
            .title(msg!("Enabled"))
            .subtitle(msg!("Off ignores the keyboard until it is turned on again"))
            .keywords(&[msg!("keyboard"), msg!("disable"), msg!("turn off")])
            .scope(keyboard)
            .apply(Apply::Risky)
            .sway(
                Directive::input("events"),
                ConfigFile::Input,
                |ctx| on_off_events(ctx, KEYBOARD_EVENTS),
                read_on_off_events,
            )
            .build(),
        Setting::list(XKB_LAYOUT, Page::Keyboard, &["us"])
            .section(msg!("Layouts"))
            .title(msg!("Layouts"))
            .subtitle(msg!(
                "The keymaps you type with, in the order the layout switching goes through them"
            ))
            .keywords(&[
                msg!("keyboard"),
                msg!("language"),
                msg!("xkb"),
                msg!("keymap"),
                msg!("qwerty"),
                msg!("azerty"),
                msg!("qwertz"),
            ])
            .scope(keyboard)
            .apply(Apply::Risky)
            .clears_first(XKB_VARIANT)
            .sway(
                Directive::input("xkb_layout"),
                ConfigFile::Input,
                |ctx| Ok(vec![ctx.input()?.xkb_layout(&ctx.list(XKB_LAYOUT)?)?]),
                |args| {
                    Ok(Value::List(
                        read::one(args)?.split(',').map(str::to_owned).collect(),
                    ))
                },
            )
            .always_set_by(Directive::input("xkb_file"), read_keymap_file)
            .build(),
        Setting::list(XKB_VARIANT, Page::Keyboard, &[])
            .section(msg!("Layouts"))
            .title(msg!("Variants"))
            .subtitle(msg!(
                "One for each layout, for example Dvorak or without dead keys. Empty \
                            keeps the layout as it is."
            ))
            .keywords(&[
                msg!("keyboard"),
                msg!("xkb"),
                msg!("keymap"),
                msg!("dvorak"),
                msg!("colemak"),
                msg!("dead keys"),
                msg!("nodeadkeys"),
            ])
            .scope(keyboard)
            .apply(Apply::Risky)
            .sway(
                Directive::input("xkb_variant"),
                ConfigFile::Input,
                render_variants,
                read_variants,
            )
            .always_set_by(Directive::input("xkb_file"), read_keymap_file)
            .build(),
        Setting::text(XKB_MODEL, Page::Keyboard, "")
            .section(msg!("Layouts"))
            .title(msg!("Keyboard model"))
            .subtitle(msg!(
                "The physical keyboard, for keys only some models have. Empty uses the \
                            default model, pc105."
            ))
            .keywords(&[
                msg!("keyboard"),
                msg!("xkb"),
                msg!("hardware"),
                msg!("pc105"),
            ])
            .scope(keyboard)
            .sway(
                Directive::input("xkb_model"),
                ConfigFile::Input,
                |ctx| Ok(vec![ctx.input()?.xkb_model(&ctx.text(XKB_MODEL)?)?]),
                |args| Ok(Value::Text(read::one(args)?.to_owned())),
            )
            .always_set_by(Directive::input("xkb_file"), read_keymap_file)
            .build(),
        Setting::list(XKB_OPTIONS, Page::Keyboard, &[])
            .section(msg!("Options"))
            .title(msg!("XKB options"))
            .subtitle(msg!(
                "Extra key behavior, for example Caps Lock as Ctrl, a Compose key or \
                            the shortcut that switches layouts"
            ))
            .keywords(&[
                msg!("keyboard"),
                msg!("xkb"),
                msg!("caps lock"),
                msg!("ctrl"),
                msg!("control"),
                msg!("escape"),
                msg!("compose"),
                msg!("alt"),
                msg!("super"),
                msg!("switch layout"),
                msg!("remap"),
            ])
            .scope(keyboard)
            .apply(Apply::Risky)
            .sway(
                Directive::input("xkb_options"),
                ConfigFile::Input,
                |ctx| Ok(vec![ctx.input()?.xkb_options(&ctx.list(XKB_OPTIONS)?)?]),
                // XKB skips empty options.
                |args| {
                    Ok(Value::List(
                        read::one(args)?
                            .split(',')
                            .filter(|option| !option.is_empty())
                            .map(str::to_owned)
                            .collect(),
                    ))
                },
            )
            .always_set_by(Directive::input("xkb_file"), read_keymap_file)
            .build(),
        Setting::integer(REPEAT_DELAY, Page::Keyboard, 600, 100, i64::from(u16::MAX))
            .section(msg!("Typing"))
            .title(msg!("Repeat delay"))
            .slider(100.0, 2000.0, 10.0)
            .subtitle(msg!("Milliseconds a key is held before it repeats"))
            .keywords(&[
                msg!("keyboard"),
                msg!("typing"),
                msg!("key repeat"),
                msg!("hold"),
            ])
            .scope(keyboard)
            .sway(
                Directive::input("repeat_delay"),
                ConfigFile::Input,
                |ctx| Ok(vec![ctx.input()?.repeat_delay(ctx.integer(REPEAT_DELAY)?)]),
                |args| match read::atoi(read::one(args)?)? {
                    delay if delay < 0 => Err(ReadError::Rejected(
                        Text::new(msg!("the repeat delay can't be negative: {delay}"))
                            .arg("delay", delay),
                    )),
                    delay => Ok(Value::Integer(delay)),
                },
            )
            .build(),
        Setting::integer(REPEAT_RATE, Page::Keyboard, 25, 1, i64::from(u16::MAX))
            .section(msg!("Typing"))
            .title(msg!("Repeat rate"))
            .slider(1.0, 100.0, 1.0)
            .subtitle(msg!("Characters per second while a key is held"))
            .keywords(&[
                msg!("keyboard"),
                msg!("typing"),
                msg!("key repeat"),
                msg!("speed"),
            ])
            .scope(keyboard)
            .sway(
                Directive::input("repeat_rate"),
                ConfigFile::Input,
                |ctx| Ok(vec![ctx.input()?.repeat_rate(ctx.integer(REPEAT_RATE)?)]),
                |args| match read::atoi(read::one(args)?)? {
                    rate if rate < 0 => Err(ReadError::Rejected(
                        Text::new(msg!("the repeat rate can't be negative: {rate}"))
                            .arg("rate", rate),
                    )),
                    0 => Err(ReadError::Unsupported(
                        msg!("a repeat rate of 0 turns key repeat off").into(),
                    )),
                    rate => Ok(Value::Integer(rate)),
                },
            )
            .build(),
        Setting::toggle(XKB_NUMLOCK, Page::Keyboard, false)
            .section(msg!("Typing"))
            .title(msg!("Num Lock on at startup"))
            .subtitle(msg!("Turns Num Lock on when sway sets up the keyboard"))
            .keywords(&[
                msg!("keyboard"),
                msg!("numlock"),
                msg!("number pad"),
                msg!("numpad"),
            ])
            .scope(keyboard)
            .apply(Apply::Reload)
            .sway(
                Directive::input("xkb_numlock"),
                ConfigFile::Input,
                |ctx| Ok(vec![ctx.input()?.xkb_numlock(ctx.bool(XKB_NUMLOCK)?)]),
                read_lock,
            )
            .build(),
        Setting::toggle(XKB_CAPSLOCK, Page::Keyboard, false)
            .section(msg!("Typing"))
            .title(msg!("Caps Lock on at startup"))
            .subtitle(msg!("Turns Caps Lock on when sway sets up the keyboard"))
            .keywords(&[
                msg!("keyboard"),
                msg!("capslock"),
                msg!("caps lock"),
                msg!("uppercase"),
            ])
            .scope(keyboard)
            .apply(Apply::Reload)
            .sway(
                Directive::input("xkb_capslock"),
                ConfigFile::Input,
                |ctx| Ok(vec![ctx.input()?.xkb_capslock(ctx.bool(XKB_CAPSLOCK)?)]),
                read_lock,
            )
            .build(),
    ]
}

/// An `xkb_file` line: the file is the whole keymap, whatever is set besides. `-` takes an earlier
/// one back.
fn read_keymap_file(args: &[String]) -> Option<Result<Value, ReadError>> {
    let file = match read::one(args) {
        Ok("-") => return None,
        Ok(file) => file,
        Err(error) => return Some(Err(error)),
    };
    let file = Text::new(msg!("the keymap comes from {file}")).arg("file", file);
    Some(Err(ReadError::Unsupported(file)))
}

/// `xkb_variant`: one variant for each layout, at the same position. A shorter list is padded with
/// empty variants (the layout as it is), a longer one is refused: its extra variants have no
/// layout.
fn render_variants(ctx: &Context<'_>) -> Result<Vec<SwayCmd>, RenderError> {
    let layouts = ctx.list(XKB_LAYOUT)?.len();
    let mut variants = ctx.list(XKB_VARIANT)?;
    if variants.len() > layouts {
        return Err(RenderError::TooManyVariants {
            key: XKB_VARIANT,
            variants: variants.len(),
            layouts,
        });
    }
    variants.resize(layouts, String::new());
    Ok(vec![ctx.input()?.xkb_variant(&variants)?])
}

/// `xkb_variant` read from a line: split on commas like XKB, empty variants included. Empty ones
/// at the end are dropped, since rendering pads the list again.
fn read_variants(args: &[String]) -> Result<Value, ReadError> {
    let mut variants: Vec<String> = read::one(args)?.split(',').map(str::to_owned).collect();
    while variants.last().is_some_and(String::is_empty) {
        variants.pop();
    }
    Ok(Value::List(variants))
}

/// `xkb_numlock` and `xkb_capslock`: sway reads `parse_boolean(…, false)`, so `toggle` is on.
fn read_lock(args: &[String]) -> Result<Value, ReadError> {
    Ok(Value::Bool(read::boolean(read::first(args)?, false)))
}
