// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Settings of the Windows page (`man 5 sway`); the SwayFX effects are in `effects`.
//!
//! The colors of a window state (`client.focused`, …) are five settings of one directive, one
//! section each. Defaults are sway's own (`config_defaults` in `sway/config.c`).

use super::read::{self, ReadError};
use super::{
    Choice, ConfigFile, Context, Directive, Font, Page, RenderError, Scope, Setting, Value, When,
};
use crate::command::window::{
    self, BorderStyle, ClientClass, Gaps, GapsScope, HideEdgeBorders, SmartBorders, SmartGaps,
    TitleAlign, TitleColors, WindowColors,
};
use crate::command::{Color, SwayCmd, Target};
use crate::i18n::{Msg, Text};
use crate::msg;

pub mod presets;

/// The border of the focused window's title bar.
pub const FOCUSED_BORDER: &str = "windows.focused.border";
/// The background of the focused window's title bar.
pub const FOCUSED_BACKGROUND: &str = "windows.focused.background";
/// The text of the focused window's title bar.
pub const FOCUSED_TEXT: &str = "windows.focused.text";
/// The split indicator of the focused window.
pub const FOCUSED_INDICATOR: &str = "windows.focused.indicator";
/// The border of the focused window's content; the app's accent color follows it.
pub const FOCUSED_CHILD_BORDER: &str = "windows.focused.child_border";
/// The background of the title bar of a focused window that isn't the one with the focus.
pub const FOCUSED_INACTIVE_BACKGROUND: &str = "windows.focused_inactive.background";
/// The background of an unfocused window's title bar.
pub const UNFOCUSED_BACKGROUND: &str = "windows.unfocused.background";
/// The background of an urgent window's title bar.
pub const URGENT_BACKGROUND: &str = "windows.urgent.background";
/// The border of an urgent window's title bar.
pub const URGENT_BORDER: &str = "windows.urgent.border";

/// The inner gaps of every workspace.
pub const GAPS_INNER: &str = "windows.gaps.inner";
/// The outer gaps of every workspace.
pub const GAPS_OUTER: &str = "windows.gaps.outer";
const SMART_GAPS: &str = "windows.smart_gaps";
/// The inner gaps of one workspace, in place of [`GAPS_INNER`].
pub const WORKSPACE_GAPS_INNER: &str = "workspace.gaps.inner";
/// The outer gaps of one workspace, in place of [`GAPS_OUTER`].
pub const WORKSPACE_GAPS_OUTER: &str = "workspace.gaps.outer";
/// The opacity of one app's windows.
pub const APP_OPACITY: &str = "app_rule.opacity";
/// The opacity of every window without one of its app.
pub const OPACITY: &str = "windows.opacity";
/// The least opacity an app's windows can get here: a window below it can hardly be found again.
const LEAST_OPACITY: f64 = 0.1;
const FONT: &str = "windows.font";
const TITLE_ALIGN: &str = "windows.title_align";
const TITLEBAR_BORDER: &str = "windows.titlebar.border_thickness";
const TITLEBAR_PADDING_H: &str = "windows.titlebar.padding_horizontal";
const TITLEBAR_PADDING_V: &str = "windows.titlebar.padding_vertical";
const BORDER_STYLE: &str = "windows.border.style";
const BORDER_WIDTH: &str = "windows.border.width";
const FLOATING_BORDER_STYLE: &str = "windows.floating_border.style";
const FLOATING_BORDER_WIDTH: &str = "windows.floating_border.width";
const HIDE_EDGE_BORDERS: &str = "windows.hide_edge_borders";
const HIDE_LONE_TAB: &str = "windows.hide_lone_tab";
const SMART_BORDERS: &str = "windows.smart_borders";
const TAB_TITLE: [&str; 3] = [
    "windows.focused_tab_title.border",
    "windows.focused_tab_title.background",
    "windows.focused_tab_title.text",
];

/// The colors of one window state: its `client.*` directive, group, keys and sway's defaults.
struct State {
    class: ClientClass,
    directive: &'static str,
    row: Msg,
    group: &'static str,
    keywords: &'static [Msg],
    keys: [&'static str; 5],
    defaults: [Color; 5],
}

/// The window states, in the order of the page.
const STATES: [State; 4] = [
    State {
        class: ClientClass::Focused,
        directive: "client.focused",
        row: msg!("Focused window"),
        group: "windows.focused",
        keywords: &[msg!("color"), msg!("focus"), msg!("active"), msg!("theme")],
        keys: [
            FOCUSED_BORDER,
            FOCUSED_BACKGROUND,
            FOCUSED_TEXT,
            FOCUSED_INDICATOR,
            FOCUSED_CHILD_BORDER,
        ],
        defaults: [
            Color::rgb(0x4c, 0x78, 0x99),
            Color::rgb(0x28, 0x55, 0x77),
            Color::rgb(0xff, 0xff, 0xff),
            Color::rgb(0x2e, 0x9e, 0xf4),
            Color::rgb(0x28, 0x55, 0x77),
        ],
    },
    State {
        class: ClientClass::FocusedInactive,
        directive: "client.focused_inactive",
        row: msg!("Inactive window"),
        group: "windows.focused_inactive",
        keywords: &[msg!("color"), msg!("focused inactive"), msg!("theme")],
        keys: [
            "windows.focused_inactive.border",
            FOCUSED_INACTIVE_BACKGROUND,
            "windows.focused_inactive.text",
            "windows.focused_inactive.indicator",
            "windows.focused_inactive.child_border",
        ],
        defaults: [
            Color::rgb(0x33, 0x33, 0x33),
            Color::rgb(0x5f, 0x67, 0x6a),
            Color::rgb(0xff, 0xff, 0xff),
            Color::rgb(0x48, 0x4e, 0x50),
            Color::rgb(0x5f, 0x67, 0x6a),
        ],
    },
    State {
        class: ClientClass::Unfocused,
        directive: "client.unfocused",
        row: msg!("Unfocused windows"),
        group: "windows.unfocused",
        keywords: &[msg!("color"), msg!("inactive"), msg!("theme")],
        keys: [
            "windows.unfocused.border",
            UNFOCUSED_BACKGROUND,
            "windows.unfocused.text",
            "windows.unfocused.indicator",
            "windows.unfocused.child_border",
        ],
        defaults: [
            Color::rgb(0x33, 0x33, 0x33),
            Color::rgb(0x22, 0x22, 0x22),
            Color::rgb(0x88, 0x88, 0x88),
            Color::rgb(0x29, 0x2d, 0x2e),
            Color::rgb(0x22, 0x22, 0x22),
        ],
    },
    State {
        class: ClientClass::Urgent,
        directive: "client.urgent",
        row: msg!("Urgent window"),
        group: "windows.urgent",
        keywords: &[
            msg!("color"),
            msg!("attention"),
            msg!("alert"),
            msg!("theme"),
        ],
        keys: [
            URGENT_BORDER,
            URGENT_BACKGROUND,
            "windows.urgent.text",
            "windows.urgent.indicator",
            "windows.urgent.child_border",
        ],
        defaults: [
            Color::rgb(0x2f, 0x34, 0x3a),
            Color::rgb(0x90, 0x00, 0x00),
            Color::rgb(0xff, 0xff, 0xff),
            Color::rgb(0x90, 0x00, 0x00),
            Color::rgb(0x90, 0x00, 0x00),
        ],
    },
];

/// The titles of the five colors of a window state.
const COLOR_TITLES: [Msg; 5] = [
    msg!("Title bar border"),
    msg!("Title bar background"),
    msg!("Title bar text"),
    msg!("Split indicator"),
    msg!("Border"),
];

/// The subtitles of the five colors of a window state.
const COLOR_SUBTITLES: [Option<Msg>; 5] = [
    None,
    None,
    None,
    Some(msg!("The border edge where the next window opens")),
    Some(msg!("The border around the window")),
];

/// The default split indicator of `client.focused_tab_title`, which sway reads but ignores.
const TAB_TITLE_INDICATOR: Color = Color::rgb(0x2e, 0x9e, 0xf4);

/// The commands of window state `S` of [`STATES`].
fn render_state<const S: usize>(ctx: &Context<'_>) -> Result<Vec<SwayCmd>, RenderError> {
    let state = &STATES[S];
    let [border, background, text, indicator, child_border] = state.keys;
    Ok(vec![window::client(
        state.class,
        &WindowColors {
            border: ctx.color(border)?,
            background: ctx.color(background)?,
            text: ctx.color(text)?,
            indicator: ctx.color(indicator)?,
            child_border: ctx.color(child_border)?,
        },
    )])
}

/// Color `C` of a line of window state `S`, as sway reads it.
fn read_state<const S: usize, const C: usize>(args: &[String]) -> Result<Value, ReadError> {
    Ok(Value::Color(client_colors(args, STATES[S].defaults[3])?[C]))
}

/// Color `C` of a `client.focused_tab_title` line, as sway reads it.
fn read_tab_title<const C: usize>(args: &[String]) -> Result<Value, ReadError> {
    Ok(Value::Color(client_colors(args, TAB_TITLE_INDICATOR)?[C]))
}

fn render_tab_title(ctx: &Context<'_>) -> Result<Vec<SwayCmd>, RenderError> {
    Ok(vec![window::client_focused_tab_title(&TitleColors {
        border: ctx.color(TAB_TITLE[0])?,
        background: ctx.color(TAB_TITLE[1])?,
        text: ctx.color(TAB_TITLE[2])?,
    })])
}

/// The five colors of a `client.*` line as sway reads them: three to five colors; without an
/// indicator the class's default, without a child border the background.
fn client_colors(args: &[String], default_indicator: Color) -> Result<[Color; 5], ReadError> {
    let [border, background, text, rest @ ..] = args else {
        return Err(ReadError::Rejected(
            Text::new(msg!("expected 3 to 5 colors, got {count}")).arg("count", args.len()),
        ));
    };
    if rest.len() > 2 {
        return Err(ReadError::Rejected(
            Text::new(msg!("expected 3 to 5 colors, got {count}")).arg("count", args.len()),
        ));
    }
    let background = read::color(background)?;
    let indicator = rest
        .first()
        .map_or(Ok(default_indicator), |hex| read::color(hex))?;
    let child_border = rest.get(1).map_or(Ok(background), |hex| read::color(hex))?;
    Ok([
        read::color(border)?,
        background,
        read::color(text)?,
        indicator,
        child_border,
    ])
}

/// The settings of window state `S`.
fn state_settings<const S: usize>() -> Vec<Setting> {
    let state = &STATES[S];
    let reads = [
        read_state::<S, 0>,
        read_state::<S, 1>,
        read_state::<S, 2>,
        read_state::<S, 3>,
        read_state::<S, 4>,
    ];
    (0..5)
        .map(|index| {
            let mut builder =
                Setting::color(state.keys[index], Page::Windows, state.defaults[index])
                    .section(msg!("Colors"))
                    .group(state.group, state.row)
                    .title(COLOR_TITLES[index])
                    .keywords(state.keywords);
            if let Some(subtitle) = COLOR_SUBTITLES[index] {
                builder = builder.subtitle(subtitle);
            }
            builder
                .sway(
                    Directive::top(state.directive),
                    ConfigFile::Appearance,
                    render_state::<S>,
                    reads[index],
                )
                .build()
        })
        .collect()
}

/// The three colors of the focused tab title. Unset, sway draws it like an inactive window.
fn tab_title_settings() -> Vec<Setting> {
    let inactive = &STATES[1].defaults;
    let reads = [
        read_tab_title::<0>,
        read_tab_title::<1>,
        read_tab_title::<2>,
    ];
    (0..3)
        .map(|index| {
            Setting::color(TAB_TITLE[index], Page::Windows, inactive[index])
                .section(msg!("Colors"))
                .group("windows.focused_tab_title", msg!("Focused tab title"))
                .title(COLOR_TITLES[index])
                .subtitle(msg!(
                    "The tab or stack title of a container with the focus inside. Unless set, like \
                     an inactive window."
                ))
                .keywords(&[
                    msg!("color"),
                    msg!("tabbed"),
                    msg!("stacking"),
                    msg!("theme"),
                ])
                .sway(
                    Directive::top("client.focused_tab_title"),
                    ConfigFile::Appearance,
                    render_tab_title,
                    reads[index],
                )
                .build()
        })
        .collect()
}

const BORDER_STYLES: &[Choice] = &[
    Choice::new("normal", msg!("Border and title bar")),
    Choice::new("pixel", msg!("Border only")),
    Choice::new("none", msg!("None")),
];

/// The border style of `style_key` with the width of `width_key`.
fn border_style(
    ctx: &Context<'_>,
    style_key: &'static str,
    width_key: &'static str,
) -> Result<BorderStyle, RenderError> {
    Ok(match ctx.choice(style_key)? {
        "none" => BorderStyle::None,
        "pixel" => BorderStyle::Pixel(ctx.integer(width_key)?),
        _ => BorderStyle::Normal(ctx.integer(width_key)?),
    })
}

fn render_border(ctx: &Context<'_>) -> Result<Vec<SwayCmd>, RenderError> {
    Ok(vec![window::default_border(border_style(
        ctx,
        BORDER_STYLE,
        BORDER_WIDTH,
    )?)])
}

fn render_floating_border(ctx: &Context<'_>) -> Result<Vec<SwayCmd>, RenderError> {
    Ok(vec![window::default_floating_border(border_style(
        ctx,
        FLOATING_BORDER_STYLE,
        FLOATING_BORDER_WIDTH,
    )?)])
}

/// The style of a `default_border` line: `none`, `normal` or `pixel`, compared as `strcmp`.
fn read_border_style(args: &[String]) -> Result<Value, ReadError> {
    read::choice(read::first(args)?, &["normal", "pixel", "none"], true)
}

/// Whether a `default_border` line sets the width too. Without one, or with more words after it,
/// the width stays what an earlier line made it.
fn has_border_width(args: &[String]) -> bool {
    args.len() == 2 || read_border_style(args).is_err()
}

/// The width of a `default_border` line: its second argument through `atoi`.
fn read_border_width(args: &[String]) -> Result<Value, ReadError> {
    read_border_style(args)?;
    match args {
        [_, width] => Ok(Value::Integer(read::atoi(width)?)),
        _ => Ok(Value::Integer(DEFAULT_BORDER_WIDTH)),
    }
}

/// sway's default border width.
const DEFAULT_BORDER_WIDTH: i64 = 2;

/// The border settings of one window kind: tiled (`default_border`) or floating.
fn border_settings(floating: bool) -> Vec<Setting> {
    // The second name is i3's, which sway still takes.
    let (style_key, width_key, [directive, older], render, title, keywords): (
        _,
        _,
        _,
        super::RenderFn,
        _,
        &'static [Msg],
    ) = if floating {
        (
            FLOATING_BORDER_STYLE,
            FLOATING_BORDER_WIDTH,
            ["default_floating_border", "new_float"],
            render_floating_border,
            [msg!("Floating windows"), msg!("Floating border width")],
            &[msg!("frame"), msg!("decoration"), msg!("floating")],
        )
    } else {
        (
            BORDER_STYLE,
            BORDER_WIDTH,
            ["default_border", "new_window"],
            render_border,
            [msg!("Tiled windows"), msg!("Tiled border width")],
            &[msg!("frame"), msg!("decoration"), msg!("tiling")],
        )
    };
    let (group, group_title) = if floating {
        ("windows.floating_border", msg!("Floating window borders"))
    } else {
        ("windows.border", msg!("Tiled window borders"))
    };
    vec![
        Setting::choice(style_key, Page::Windows, "normal", BORDER_STYLES)
            .section(msg!("Borders"))
            .group(group, group_title)
            .title(title[0])
            .subtitle(msg!("Applies to windows opened from now on"))
            .keywords(keywords)
            .sway(
                Directive::top(directive),
                ConfigFile::Appearance,
                render,
                read_border_style,
            )
            .also_set_by(Directive::top(older), |args| Some(read_border_style(args)))
            .build(),
        Setting::integer(width_key, Page::Windows, DEFAULT_BORDER_WIDTH, 0, 100)
            .section(msg!("Borders"))
            .group(group, group_title)
            .title(title[1])
            .subtitle(msg!("In pixels, for windows opened from now on"))
            .slider(0.0, 20.0, 1.0)
            .unit(super::Unit::Pixels)
            .keywords(keywords)
            .depends_on(style_key, When::OneOf(&["normal", "pixel"]))
            .sway(
                Directive::top(directive),
                ConfigFile::Appearance,
                render,
                read_border_width,
            )
            .also_set_by(Directive::top(older), |args| {
                has_border_width(args).then(|| read_border_width(args))
            })
            .set_only_if(has_border_width)
            .build(),
    ]
}

const HIDE_EDGE_CHOICES: &[Choice] = &[
    Choice::new("none", msg!("Never")),
    Choice::new("vertical", msg!("Left and right")),
    Choice::new("horizontal", msg!("Top and bottom")),
    Choice::new("both", msg!("All sides")),
];

/// A `hide_edge_borders` line as sway reads it: the edges to hide and whether `--i3` hides the
/// title bar of a lone tab. `smart` and `smart_no_gaps` hide no edges here; they turn on smart
/// borders, which is a setting of its own.
fn read_hide_edges(args: &[String]) -> Result<(&'static str, bool), ReadError> {
    let (lone_tab, rest) = match args {
        [flag, rest @ ..] if flag == "--i3" => (true, rest),
        _ => (false, args),
    };
    let edges = match read::first(rest)? {
        "none" | "smart" | "smart_no_gaps" => "none",
        "vertical" => "vertical",
        "horizontal" => "horizontal",
        "both" => "both",
        other => {
            return Err(ReadError::Rejected(
                Text::new(msg!(
                    "expected none, vertical, horizontal, both, smart or smart_no_gaps, got {other}"
                ))
                .arg("other", other),
            ));
        }
    };
    Ok((edges, lone_tab))
}

fn render_hide_edges(ctx: &Context<'_>) -> Result<Vec<SwayCmd>, RenderError> {
    let hide = match ctx.choice(HIDE_EDGE_BORDERS)? {
        "vertical" => HideEdgeBorders::Vertical,
        "horizontal" => HideEdgeBorders::Horizontal,
        "both" => HideEdgeBorders::Both,
        _ => HideEdgeBorders::None,
    };
    Ok(vec![window::hide_edge_borders(
        hide,
        ctx.bool(HIDE_LONE_TAB)?,
    )])
}

const SMART_BORDER_CHOICES: &[Choice] = &[
    Choice::new("off", msg!("Always")),
    Choice::new("on", msg!("Only with more than one window")),
    Choice::new(
        "no_gaps",
        msg!("Only with more than one window or with gaps"),
    ),
];

const SMART_GAP_CHOICES: &[Choice] = &[
    Choice::new("off", msg!("Always")),
    Choice::new("on", msg!("Only with more than one window")),
    Choice::new("inverse_outer", msg!("Outer gaps only with one window")),
];

const TITLE_ALIGN_CHOICES: &[Choice] = &[
    Choice::new("left", msg!("Left")),
    Choice::new("center", msg!("Center")),
    Choice::new("right", msg!("Right")),
];

/// `gaps <which>` only sets the default of new workspaces, so a live change also sets the gaps
/// of the open ones.
fn gaps(ctx: &Context<'_>, which: Gaps, key: &'static str) -> Result<Vec<SwayCmd>, RenderError> {
    let px = ctx.integer(key)?;
    let mut commands = vec![window::gaps(which, px)?];
    if ctx.target() == Target::Ipc {
        commands.push(window::gaps_runtime(which, GapsScope::All, px)?);
    }
    Ok(commands)
}

/// `workspace <name> gaps <which>` only sets the gaps the workspace gets when it is created; the
/// open workspace gets them from [`open_workspace_gaps`]. Without a value of its own, the workspace
/// gets the gaps of every workspace again.
fn workspace_gaps(
    ctx: &Context<'_>,
    which: Gaps,
    key: &'static str,
    every: &'static str,
) -> Result<Vec<SwayCmd>, RenderError> {
    let px = if ctx.is_stored(key) {
        ctx.integer(key)?
    } else {
        ctx.integer(every)?
    };
    Ok(vec![ctx.workspace()?.gaps(which, px)?])
}

/// The command that gives the open workspace its gaps of [`workspace_gaps`], through its windows:
/// best effort, since a workspace that isn't open has none
/// ([`Setting::open_instance`](super::Setting::open_instance)).
fn open_workspace_gaps(
    ctx: &Context<'_>,
    which: Gaps,
    key: &'static str,
    every: &'static str,
) -> Result<Vec<SwayCmd>, RenderError> {
    let px = if ctx.is_stored(key) {
        ctx.integer(key)?
    } else {
        ctx.integer(every)?
    };
    Ok(vec![ctx.workspace()?.open_gaps(which, px)?])
}

/// A `workspace <name> gaps inner|outer <px>` line: a whole number, without `px`.
fn read_workspace_gaps(args: &[String], at_least: i64) -> Result<Value, ReadError> {
    match read::strtol(read::one(args)?) {
        Some((px, "")) => Ok(Value::Integer(px.max(at_least))),
        Some(_) => Err(ReadError::Rejected(
            Text::new(msg!("not a size in pixels: {text}")).arg("text", args.join(" ")),
        )),
        None => Err(ReadError::Unsupported(
            Text::new(msg!("too large: {text}")).arg("text", args.join(" ")),
        )),
    }
}

/// The rest of a `for_window <app> opacity` line: `[set] <value>` from 0 to 1. sway reads the
/// value with `strtof` when a window opens; `plus` and `minus` depend on the window.
fn read_opacity(args: &[String]) -> Result<Value, ReadError> {
    let value = match args {
        [value] => value,
        [set, value] if set.eq_ignore_ascii_case("set") => value,
        [other, _] if other.eq_ignore_ascii_case("plus") || other.eq_ignore_ascii_case("minus") => {
            return Err(ReadError::Unsupported(
                Text::new(msg!("a change by an amount: {text}")).arg("text", args.join(" ")),
            ));
        }
        _ => {
            return Err(ReadError::Rejected(
                Text::new(msg!("not an opacity: {text}")).arg("text", args.join(" ")),
            ));
        }
    };
    match read::float(value)? {
        opacity if !(0.0..=1.0).contains(&opacity) => Err(ReadError::Rejected(
            Text::new(msg!("out of range [0, 1]: {value}")).arg("value", opacity),
        )),
        opacity if opacity < LEAST_OPACITY => Err(ReadError::Unsupported(
            Text::new(msg!("below {least}: {value}"))
                .arg("least", LEAST_OPACITY)
                .arg("value", opacity),
        )),
        opacity => Ok(Value::Decimal(opacity)),
    }
}

/// A `gaps inner|outer <px>` line: a whole number, optionally with `px`.
fn read_gaps(args: &[String], at_least: i64) -> Result<Value, ReadError> {
    match read::strtol(read::one(args)?) {
        Some((px, rest)) if rest.is_empty() || rest.eq_ignore_ascii_case("px") => {
            Ok(Value::Integer(px.max(at_least)))
        }
        Some(_) => Err(ReadError::Rejected(
            Text::new(msg!("not a size in pixels: {text}")).arg("text", args.join(" ")),
        )),
        None => Err(ReadError::Unsupported(
            Text::new(msg!("too large: {text}")).arg("text", args.join(" ")),
        )),
    }
}

/// A `gaps <side> <px>` line, which sets only some of the four outer gaps.
fn read_sides(args: &[String]) -> Option<Result<Value, ReadError>> {
    const SIDES: [&str; 6] = ["horizontal", "vertical", "top", "right", "bottom", "left"];
    let (side, pixels) = args.split_first()?;
    if !SIDES.iter().any(|known| side.eq_ignore_ascii_case(known)) {
        return None;
    }
    let sides = Text::new(msg!("only some of the outer gaps: {text}")).arg("text", args.join(" "));
    Some(read_gaps(pixels, i64::from(i16::MIN)).and(Err(ReadError::Unsupported(sides))))
}

/// A `titlebar_padding` line: the horizontal padding, and the vertical one or the same again.
fn read_titlebar_padding(args: &[String]) -> Result<(i64, i64), ReadError> {
    let size = |text: &str| match read::whole(text)? {
        px if px >= 0 => Ok(px),
        px => Err(ReadError::Rejected(
            Text::new(msg!("negative padding: {px}")).arg("px", px),
        )),
    };
    let horizontal = size(read::first(args)?)?;
    let vertical = match args.get(1) {
        Some(text) => size(text)?,
        None => horizontal,
    };
    Ok((horizontal, vertical))
}

fn render_titlebar_padding(ctx: &Context<'_>) -> Result<Vec<SwayCmd>, RenderError> {
    Ok(vec![window::titlebar_padding(
        ctx.integer(TITLEBAR_PADDING_H)?,
        ctx.integer(TITLEBAR_PADDING_V)?,
    )])
}

#[expect(
    clippy::too_many_lines,
    reason = "one builder per setting, read best as a list"
)]
pub(super) fn settings() -> Vec<Setting> {
    let mut settings = state_settings::<0>();
    settings.extend(state_settings::<1>());
    settings.extend(state_settings::<2>());
    settings.extend(state_settings::<3>());
    settings.extend(tab_title_settings());
    settings.extend(border_settings(false));
    settings.extend(border_settings(true));
    settings.extend([
        Setting::choice(HIDE_EDGE_BORDERS, Page::Windows, "none", HIDE_EDGE_CHOICES)
            .section(msg!("Borders"))
            .group("windows.edge_borders", msg!("Edge borders"))
            .title(msg!("Hide borders at the display edge"))
            .short(msg!("Hide borders"))
            .keywords(&[msg!("edges"), msg!("hide_edge_borders")])
            .sway(
                Directive::top("hide_edge_borders"),
                ConfigFile::Appearance,
                render_hide_edges,
                |args| Ok(Value::Choice(read_hide_edges(args)?.0.to_owned())),
            )
            .build(),
        Setting::toggle(HIDE_LONE_TAB, Page::Windows, false)
            .section(msg!("Borders"))
            .group("windows.edge_borders", msg!("Edge borders"))
            .title(msg!("Hide the title bar of a lone tab"))
            .short(msg!("Hide lone tabs"))
            .subtitle(msg!(
                "A tabbed or stacked container with one window shows no title bar"
            ))
            .keywords(&[msg!("tabbed"), msg!("stacking"), msg!("i3")])
            .sway(
                Directive::top("hide_edge_borders"),
                ConfigFile::Appearance,
                render_hide_edges,
                |args| Ok(Value::Bool(read_hide_edges(args)?.1)),
            )
            .build(),
        Setting::choice(SMART_BORDERS, Page::Windows, "off", SMART_BORDER_CHOICES)
            .section(msg!("Borders"))
            .title(msg!("Show borders"))
            .keywords(&[msg!("smart borders"), msg!("single window")])
            .sway(
                Directive::top("smart_borders"),
                ConfigFile::Appearance,
                |ctx| {
                    let smart = match ctx.choice(SMART_BORDERS)? {
                        "on" => SmartBorders::On,
                        "no_gaps" => SmartBorders::NoGaps,
                        _ => SmartBorders::Off,
                    };
                    Ok(vec![window::smart_borders(smart)])
                },
                |args| {
                    let word = read::one(args)?;
                    let id = if word == "no_gaps" {
                        "no_gaps"
                    } else if read::boolean(word, true) {
                        "on"
                    } else {
                        "off"
                    };
                    Ok(Value::Choice(id.to_owned()))
                },
            )
            // The other words leave smart borders as they are.
            .also_set_by(Directive::top("hide_edge_borders"), |args| {
                let id = match args
                    .iter()
                    .map(String::as_str)
                    .find(|word| *word != "--i3")?
                {
                    "smart" => "on",
                    "smart_no_gaps" => "no_gaps",
                    _ => return None,
                };
                Some(Ok(Value::Choice(id.to_owned())))
            })
            .build(),
        Setting::integer(GAPS_INNER, Page::Windows, 0, 0, i64::from(i16::MAX))
            .section(msg!("Gaps"))
            .title(msg!("Inner gaps"))
            .slider(0.0, 64.0, 1.0)
            .subtitle(msg!("Space between windows, in pixels"))
            .keywords(&[msg!("spacing"), msg!("margin")])
            .sway(
                Directive::top("gaps").arguments(&["inner"]),
                ConfigFile::Appearance,
                |ctx| gaps(ctx, Gaps::Inner, GAPS_INNER),
                // sway takes a negative inner gap as 0.
                |args| read_gaps(args, 0),
            )
            .build(),
        Setting::integer(
            GAPS_OUTER,
            Page::Windows,
            0,
            i64::from(i16::MIN),
            i64::from(i16::MAX),
        )
        .section(msg!("Gaps"))
        .title(msg!("Outer gaps"))
        .slider(0.0, 64.0, 1.0)
        .subtitle(msg!(
            "Space around the windows of a workspace, in pixels, added to the inner gaps. Negative \
             values take some of them away."
        ))
        .keywords(&[
            msg!("spacing"),
            msg!("margin"),
            msg!("padding"),
            msg!("screen edge"),
        ])
        .sway(
            Directive::top("gaps").arguments(&["outer"]),
            ConfigFile::Appearance,
            |ctx| gaps(ctx, Gaps::Outer, GAPS_OUTER),
            |args| read_gaps(args, i64::from(i16::MIN)),
        )
        .also_set_by(Directive::top("gaps"), read_sides)
        .build(),
        Setting::integer(
            WORKSPACE_GAPS_INNER,
            Page::Windows,
            0,
            0,
            i64::from(i16::MAX),
        )
        .section(msg!("Gaps"))
        .title(msg!("Inner gaps of a workspace"))
        .slider(0.0, 64.0, 1.0)
        .subtitle(msg!("Space between windows on this workspace, in pixels"))
        .keywords(&[msg!("workspace gaps"), msg!("spacing"), msg!("margin")])
        .scope(Scope::PerWorkspace)
        .sway(
            Directive::workspace("gaps").arguments(&["inner"]),
            ConfigFile::Appearance,
            |ctx| workspace_gaps(ctx, Gaps::Inner, WORKSPACE_GAPS_INNER, GAPS_INNER),
            // sway takes a negative inner gap as 0.
            |args| read_workspace_gaps(args, 0),
        )
        .open_instance(|ctx| {
            open_workspace_gaps(ctx, Gaps::Inner, WORKSPACE_GAPS_INNER, GAPS_INNER)
        })
        .overrides(GAPS_INNER)
        .build(),
        Setting::integer(
            WORKSPACE_GAPS_OUTER,
            Page::Windows,
            0,
            i64::from(i16::MIN),
            i64::from(i16::MAX),
        )
        .section(msg!("Gaps"))
        .title(msg!("Outer gaps of a workspace"))
        .slider(0.0, 64.0, 1.0)
        .subtitle(msg!(
            "Space around the windows of this workspace, in pixels, added to its inner gaps"
        ))
        .keywords(&[msg!("workspace gaps"), msg!("spacing"), msg!("margin")])
        .scope(Scope::PerWorkspace)
        .sway(
            Directive::workspace("gaps").arguments(&["outer"]),
            ConfigFile::Appearance,
            |ctx| workspace_gaps(ctx, Gaps::Outer, WORKSPACE_GAPS_OUTER, GAPS_OUTER),
            |args| read_workspace_gaps(args, i64::from(i16::MIN)),
        )
        .also_set_by(Directive::workspace("gaps"), read_sides)
        .open_instance(|ctx| {
            open_workspace_gaps(ctx, Gaps::Outer, WORKSPACE_GAPS_OUTER, GAPS_OUTER)
        })
        .overrides(GAPS_OUTER)
        .build(),
        Setting::choice(SMART_GAPS, Page::Windows, "off", SMART_GAP_CHOICES)
            .section(msg!("Gaps"))
            .title(msg!("Show gaps"))
            .keywords(&[msg!("smart gaps"), msg!("single window")])
            .sway(
                Directive::top("smart_gaps"),
                ConfigFile::Appearance,
                |ctx| {
                    let smart = match ctx.choice(SMART_GAPS)? {
                        "on" => SmartGaps::On,
                        "inverse_outer" => SmartGaps::InverseOuter,
                        _ => SmartGaps::Off,
                    };
                    Ok(vec![window::smart_gaps(smart)])
                },
                |args| {
                    let word = read::first(args)?;
                    let id = if word == "inverse_outer" {
                        "inverse_outer"
                    } else if read::boolean(word, false) {
                        "on"
                    } else {
                        "off"
                    };
                    Ok(Value::Choice(id.to_owned()))
                },
            )
            .build(),
        Setting::text(FONT, Page::Windows, "monospace 10")
            .section(msg!("Title Bars"))
            .title(msg!("Title bar font"))
            .font(Font::Any)
            .keywords(&[msg!("typeface"), msg!("text size")])
            .sway(
                Directive::top("font"),
                ConfigFile::Appearance,
                |ctx| Ok(vec![window::font(&ctx.text(FONT)?, false)?]),
                |args| {
                    // sway joins the arguments; `pango:` only turns on markup.
                    let font = args.join(" ");
                    match font.strip_prefix("pango:").unwrap_or(&font) {
                        "" => Err(ReadError::Rejected(msg!("expected a font").into())),
                        font => Ok(Value::Text(font.to_owned())),
                    }
                },
            )
            .build(),
        Setting::choice(TITLE_ALIGN, Page::Windows, "left", TITLE_ALIGN_CHOICES)
            .section(msg!("Title Bars"))
            .title(msg!("Title alignment"))
            .keywords(&[msg!("title"), msg!("center")])
            .sway(
                Directive::top("title_align"),
                ConfigFile::Appearance,
                |ctx| {
                    let align = match ctx.choice(TITLE_ALIGN)? {
                        "center" => TitleAlign::Center,
                        "right" => TitleAlign::Right,
                        _ => TitleAlign::Left,
                    };
                    Ok(vec![window::title_align(align)])
                },
                |args| read::choice(read::first(args)?, &["left", "center", "right"], true),
            )
            .build(),
        // Before the padding: sway checks each against the other's value in effect, and a
        // thickness up to the default vertical padding of 4 fits before the padding changes.
        Setting::integer(TITLEBAR_BORDER, Page::Windows, 1, 0, 100)
            .section(msg!("Title Bars"))
            .title(msg!("Title bar border"))
            .subtitle(msg!("In pixels, at most the padding"))
            .slider(0.0, 10.0, 1.0)
            .keywords(&[msg!("title"), msg!("frame")])
            .sway(
                Directive::top("titlebar_border_thickness"),
                ConfigFile::Appearance,
                |ctx| {
                    Ok(vec![window::titlebar_border_thickness(
                        ctx.integer(TITLEBAR_BORDER)?,
                    )])
                },
                |args| match read::whole(read::one(args)?)? {
                    px if px >= 0 => Ok(Value::Integer(px)),
                    px => Err(ReadError::Rejected(
                        Text::new(msg!("negative size: {px}")).arg("px", px),
                    )),
                },
            )
            .build(),
        Setting::integer(TITLEBAR_PADDING_H, Page::Windows, 5, 0, 100)
            .section(msg!("Title Bars"))
            .group("windows.titlebar.padding", msg!("Title bar padding"))
            .unit(super::Unit::Pixels)
            .title(msg!("Title bar padding, left and right"))
            .short(msg!("Left and right"))
            .subtitle(msg!("In pixels, at least the title bar border"))
            .slider(0.0, 20.0, 1.0)
            .keywords(&[msg!("title"), msg!("spacing")])
            .sway(
                Directive::top("titlebar_padding"),
                ConfigFile::Appearance,
                render_titlebar_padding,
                |args| Ok(Value::Integer(read_titlebar_padding(args)?.0)),
            )
            .build(),
        Setting::integer(TITLEBAR_PADDING_V, Page::Windows, 4, 0, 100)
            .section(msg!("Title Bars"))
            .group("windows.titlebar.padding", msg!("Title bar padding"))
            .unit(super::Unit::Pixels)
            .title(msg!("Title bar padding, top and bottom"))
            .short(msg!("Top and bottom"))
            .subtitle(msg!("In pixels, at least the title bar border"))
            .slider(0.0, 20.0, 1.0)
            .keywords(&[msg!("title"), msg!("spacing"), msg!("height")])
            .sway(
                Directive::top("titlebar_padding"),
                ConfigFile::Appearance,
                render_titlebar_padding,
                |args| Ok(Value::Integer(read_titlebar_padding(args)?.1)),
            )
            .build(),
    ]);
    // sway runs the rules of a new window in order: an app's own comes after the one for all.
    settings.push(opacity());
    settings.push(app_opacity());
    settings
}

/// The opacity of every window.
fn opacity() -> Setting {
    Setting::decimal(OPACITY, Page::Windows, 1.0, LEAST_OPACITY, 1.0)
        .section(msg!("Opacity"))
        .title(msg!("Opacity of all windows"))
        .slider(LEAST_OPACITY, 1.0, 0.05)
        .subtitle(msg!(
            "1 is opaque. An app's own opacity below wins over it."
        ))
        .keywords(&[
            msg!("transparency"),
            msg!("translucent"),
            msg!("see-through"),
            msg!("alpha"),
            msg!("terminal"),
            msg!("for_window"),
        ])
        .sway(
            Directive::top("for_window").arguments(&["[all]", "opacity"]),
            ConfigFile::Appearance,
            |ctx| Ok(vec![window::every_opacity(ctx.decimal(OPACITY)?)?]),
            read_opacity,
        )
        // Other ways to say every window.
        .also_set_by(
            Directive::top("for_window").arguments(&["[app_id=\".*\"]", "opacity"]),
            |args| Some(read_opacity(args)),
        )
        .also_set_by(
            Directive::top("for_window").arguments(&["[title=\".*\"]", "opacity"]),
            |args| Some(read_opacity(args)),
        )
        .open_instance(|ctx| Ok(vec![window::open_every_opacity(ctx.decimal(OPACITY)?)?]))
        .build()
}

/// The opacity of the app a rule is rendered for: its own, or the one of every window.
fn opacity_of_app(ctx: &Context<'_>) -> Result<f64, RenderError> {
    ctx.decimal(if ctx.is_stored(APP_OPACITY) {
        APP_OPACITY
    } else {
        OPACITY
    })
}

/// The opacity of one app's windows, in a section of its own after the title bars.
fn app_opacity() -> Setting {
    Setting::decimal(APP_OPACITY, Page::Windows, 1.0, LEAST_OPACITY, 1.0)
        .section(msg!("Opacity per App"))
        .title(msg!("Opacity"))
        .slider(LEAST_OPACITY, 1.0, 0.05)
        .subtitle(msg!("1 is opaque. The app's windows change at once."))
        .keywords(&[
            msg!("transparency"),
            msg!("translucent"),
            msg!("see-through"),
            msg!("alpha"),
            msg!("for_window"),
        ])
        .scope(Scope::PerApp)
        .sway(
            Directive::app("opacity"),
            ConfigFile::Appearance,
            |ctx| Ok(ctx.app()?.opacity(opacity_of_app(ctx)?)?),
            read_opacity,
        )
        .open_instance(|ctx| Ok(ctx.app()?.open_opacity(opacity_of_app(ctx)?)?))
        .overrides(OPACITY)
        .build()
}
