// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The rules of the module graph.
//!
//! - [`LAYERS`] (R1): every top-level module of the core belongs to one layer and may use only its
//!   own layer and lower ones.
//! - [`MODULE_CYCLES`] (R2): no cycle between the top-level modules of the core.
//! - [`FILE_CYCLES`] (R2): no cycle between the modules of a crate, except inside one
//!   [cycle unit](cycle_unit): a top-level module, or in the GUI one `widgets::<x>`
//!   (`network::agent` and `network::nm::snapshot` may cycle, `widgets::keyboard` and
//!   `widgets::xkb_options` may not).
//!
//! - [`PARTICIPANTS`] (R7): `apply` and `generate` reach a feature only through the participant
//!   list (`core::participant`), not by naming the feature's module.
//! - [`FRONT_ENDS`] (R3): the front ends (`cli`, `gui`) don't use the core's sway layer
//!   (`command`, `sway_config`, `ipc`) or the participants, except the values of
//!   [`FRONT_END_VALUES`]; they reach sway through the core's use cases.
//!
//! - [`KEY_LITERALS`] (R4): no registry key as a string literal outside `core::registry`.
//! - [`HOOK_LITERALS`] (R4): no `sway-things hook` in a string literal outside `core::command`.
//! - [`COPIED_COMMANDS`] (R4): no text of the checkup spells out a command to run, which a
//!   snippet gives to copy.
//! - [`STAND_INS`] (R5): a module `stand_in` is declared behind
//!   `#[cfg(any(test, feature = "test-support"))]`.
//! - [`BLOCKING_DOCS`] (R5): a function of the core has a `# Blocking` section in its docs exactly
//!   when it [blocks](crate::blocking).
//! - [`BLOCKING_CALLS`] (R5): nothing blocks the main context of the GUI or the executor of an
//!   `async fn` of the core.
//! - [`COMPONENTS`] (R8): the GUI builds messages, wrapping labels and controls only with their
//!   components.
//! - [`DOORS`] (R13): what only one module may do, such as calling a D-Bus service.
//! - [`MOTION`] (R9): how long something moves is said only in the motion module of the UI library.
//!
//! The cycle rules leave out the edges R1 reports: an edge to a higher layer is R1's, and every
//! cycle through it ends when it is repaired.

use std::collections::{BTreeMap, BTreeSet};

use crate::blocking::{Analysis, Origin, Target};
use crate::graph::{Edge, Graph, Module};
use crate::{calls, controls, literals};

/// The rule of the layers of the core (R1).
pub const LAYERS: &str = "R1-layers";
/// The rule against cycles between the top-level modules of the core (R2).
pub const MODULE_CYCLES: &str = "R2-module-cycles";
/// The rule against cycles between the modules of a crate across its top-level modules (R2).
pub const FILE_CYCLES: &str = "R2-file-cycles";

/// The rule that the use cases and the assembly reach features through the participants (R7).
pub const PARTICIPANTS: &str = "R7-participants";

/// The top-level modules of the core that may name a feature only through `participant` (R7).
/// Not `doctor`: it checks the features by design ([`unchecked`]), so naming them is its job; in
/// `apply` and `generate` an arm per feature was the problem.
pub const THROUGH_PARTICIPANTS: &[&str] = &["apply", "generate"];

/// The uses of a feature by [`THROUGH_PARTICIPANTS`] that R7 allows, each with its reason: `from`,
/// `to` (module names) and why. A use that belongs to no one feature goes here instead of through a
/// forwarder in `participant` that only hides it.
pub const PARTICIPANT_EXCEPTIONS: &[(&str, &str, &str)] = &[(
    "core::apply",
    "core::bindings::live",
    "a change of the bindings is worked out on the whole table across the participants, since one \
     participant's binding can take the keys of another's: no one participant can say it",
)];

/// The constants [`feature_keys`] leaves out, each with its reason.
pub const FEATURE_KEYS_ALLOWED: &[(&str, &str)] = &[];

/// The features the checkup doesn't look at, each with the reason. Every other one it uses
/// ([`unchecked`]): what can be set and then not work belongs in the checkup.
pub const NOT_CHECKED: &[(&str, &str)] = &[
    (
        "bluetooth",
        "BlueZ keeps everything itself, and the page shows what it reports",
    ),
    (
        "brightness",
        "set at once and not stored; a missing tool of the brightness keys is found with the helpers",
    ),
    (
        "editor",
        "it opens a file on a click, and says there if it can't",
    ),
    (
        "network",
        "NetworkManager keeps everything itself, and the page shows what it reports",
    ),
    (
        "printers",
        "CUPS keeps everything itself, and the page shows what it reports",
    ),
    (
        "region",
        "systemd keeps the time and the language itself, and the page shows what it reports",
    ),
    (
        "sound",
        "the sound server keeps everything itself, and the page shows what it reports",
    ),
    ("theme", "it calculates colors"),
    (
        "xkb",
        "it names layouts; sway checks the stored ones with the generated file",
    ),
];

/// The top-level module of the checkup.
const DOCTOR: &str = "doctor";

/// The layer of the features, which [`THROUGH_PARTICIPANTS`] doesn't name.
const FEATURES: &str = "features";

/// The rule that the front ends reach sway only through the core's use cases (R3).
pub const FRONT_ENDS: &str = "R3-front-ends";

/// The crates of the front ends, which [`FRONT_ENDS`] covers.
pub const FRONT_END_CRATES: &[&str] = &["cli", "gui"];

/// The layer of the core the front ends don't use, besides [`SEAM`] (R3).
const SWAY: &str = "sway";

/// The top-level module of the seam between the use cases and the features (R3).
pub const SEAM: &str = "participant";

/// The items of the sway layer and of the seam the front ends may use (R3): values a page shows
/// or the command line maps from, which talk to nothing. Named by the module that defines them.
pub const FRONT_END_VALUES: &[&str] = &[
    // What a follow-up of a change did, which the applier returns for the front ends to report.
    "core::participant::follow_up::Done",
    // The stateful parts of the features and the operations the applier lends on them: the front
    // ends' way to them (`applier.sessions()`, `applier.sessions_mut()`).
    "core::participant::sessions::Sessions",
    "core::participant::sessions::SessionsMut",
    "core::command::color::Color",
    "core::command::input::InputType",
    "core::command::input::InputSelector",
    "core::command::input::XkbSwitch",
    "core::command::output::Mode",
    // How a picture covers a screen, which the lock screen's preview draws.
    "core::command::output::Fill",
    "core::command::output::OutputSelector",
    "core::command::output::Transform",
    "core::command::hook::Hook",
    "core::command::hook::Needs",
    "core::command::hook::QuickSwitch",
    // What swayidle has the idle hook do, and the power source of a timeout: the command line
    // maps its arguments to them.
    "core::command::hook::IdleAction",
    "core::command::hook::PowerSource",
    // What the lid did, which the command line maps its argument to.
    "core::command::hook::LidAction",
    // What the hook of swaync's panel does, which the command line maps its argument to.
    "core::command::hook::PanelAction",
    "core::ipc::compositor::Compositor",
    // An error a page or the command line shows as text.
    "core::ipc::IpcError",
    "core::sway_config::bindings::line::Keymap",
    "core::sway_config::bindings::line::Line",
    "core::sway_config::bindings::line::Flags",
    "core::sway_config::bindings::line::DEFAULT_MODE",
    "core::sway_config::bindings::line::is_mode_name",
    "core::sway_config::bindings::origin::Origin",
    // A touchpad gesture and its line, which the dialog of a gesture makes and the list shows.
    "core::sway_config::bindings::gesture::Kind",
    "core::sway_config::bindings::gesture::Direction",
    "core::sway_config::bindings::gesture::Gesture",
    "core::sway_config::bindings::gesture::GestureLine",
    "core::sway_config::bindings::command::BindCommand",
    "core::sway_config::bindings::command::Category",
    "core::sway_config::bindings::command::Action",
    "core::sway_config::bindings::command::Direction",
    "core::sway_config::bindings::command::MAX_WORKSPACE",
    "core::sway_config::bindings::keys::Modifiers",
    "core::sway_config::bindings::keys::Device",
    "core::sway_config::bindings::keys::keysym_key",
    "core::sway_config::bindings::keys::leaves_typing",
    "core::sway_config::bindings::keys::with_mod",
    "core::sway_config::bindings::keys::Combo",
    // The user's sway config as read, whose lines a page or the command line shows.
    "core::sway_config::parse::SwayConfig",
    "core::sway_config::parse::Directive",
    // The errors of values a page or the command line checks, shown as text.
    "core::sway_config::bindings::line::LineError",
    "core::sway_config::bindings::command::CommandError",
    "core::command::output::OutputError",
    "core::command::input::InputError",
    "core::command::bar::Modifier",
];

/// The rule against registry keys spelled as string literals (R4).
pub const KEY_LITERALS: &str = "R4-key-literals";
/// The rule against hooks spelled out in string literals (R4).
pub const HOOK_LITERALS: &str = "R4-hook-literals";
/// The rule against commands spelled out in the texts of the checkup (R4).
pub const COPIED_COMMANDS: &str = "R4-copied-commands";
/// The rule that stand-ins are built only for tests (R5).
pub const STAND_INS: &str = "R5-stand-ins";
/// The rule that the docs of a core function say whether it blocks (R5).
pub const BLOCKING_DOCS: &str = "R5-blocking-docs";
/// The rule against blocking calls on the main context and in async functions (R5).
pub const BLOCKING_CALLS: &str = "R5-blocking-calls";

/// The rule that the GUI builds its messages, wrapping labels and controls only with their
/// components (R8).
pub const COMPONENTS: &str = "R8-components";

/// The GUI modules that are the components [`COMPONENTS`] keeps the pieces in: the wrapping labels and the placeholder with its error sign.
pub const COMPONENT_MODULES: &[&str] = &["gui::widgets::text", "gui::widgets::placeholder"];

/// The icons of a message's signs, which a page gets from its kind (`message::icon`).
pub const SIGN_ICONS: &[&str] = &[
    "help-about-symbolic",
    "dialog-information-symbolic",
    "dialog-warning-symbolic",
    "dialog-error-symbolic",
    "dialog-question-symbolic",
];

/// The style classes of the parts of a component of the UI library, with that component (R8). The
/// GUI names them nowhere: who gives a label one of them builds the component by hand.
pub const COMPONENT_CLASSES: &[(&str, &str)] = &[
    ("st-badge", "badge"),
    ("st-icon-tile", "icon_tile"),
    ("st-one-step", "blocks::step"),
    ("st-row-head", "Row"),
    ("st-row-title", "Row"),
    ("st-sign", "sign::sign"),
];

/// The calls outside [`COMPONENT_MODULES`] that [`COMPONENTS`] allows, each with its reason:
/// module, method and why. They make something else than a label wrap.
pub const COMPONENT_EXCEPTIONS: &[(&str, &str, &str)] = &[];

/// The GTK controls that a component of the UI library stands in for, with that component. The GUI
/// may name the first ones nowhere.
pub const REPLACED: &[(&str, &str)] = &[
    ("AlertDialog", "ask::ask"),
    ("Calendar", "DatePicker"),
    ("CheckButton", "Check` or `sway_things_ui::Radio"),
    ("ColorDialog", "color_picker"),
    ("ColorDialogButton", "color_picker"),
    ("EmojiChooser", "name::emoji_button"),
    ("Expander", "Unfold"),
    ("FontDialog", "font_picker"),
    ("FontDialogButton", "font_picker"),
    ("LevelBar", "Meter"),
    ("Notebook", "tabs"),
    ("ProgressBar", "Meter"),
    ("Revealer", "Unfold"),
    ("Spinner", "Busy"),
    ("Switch", "Switch"),
    ("ToggleButton", "Segments` or `sway_things_ui::Toggle"),
];

/// The GTK controls that a component has inside and hands out, with that component: the GUI may
/// name their type, but not make one.
pub const INSIDE: &[(&str, &str)] = &[
    ("PasswordEntry", "Password"),
    ("Scale", "Slider"),
    ("SearchEntry", "Search"),
];

/// The GTK controls that a module of the GUI may use beside the components, each with its reason:
/// module, type and why.
pub const CONTROL_EXCEPTIONS: &[(&str, &str, &str)] = &[(
    "gui::widgets::bar::mimic",
    "Revealer",
    "the drawer of a group in the preview, which opens as Waybar's does",
)];

/// The rule that only the motion module says how long something moves (R9).
pub const MOTION: &str = "R9-motion";

/// The module that says how long something moves (R9).
pub const MOTION_MODULE: &str = "ui::motion";

/// The rule that the UI library knows nothing of the app but how to calculate with colors (R10).
pub const UI_LIBRARY: &str = "R10-ui-library";

/// The rule that some things are done in one module for the whole app (R13), the
/// [doors](crate::doors::ALL).
pub const DOORS: &str = "R13-doors";

/// What the UI library may use of the core (R10): modules with everything in them, or one item.
pub const UI_LIBRARY_USES: &[&str] = &["core::theme", "core::command::color::Color"];

/// The words a hand-written hook starts with.
pub const HOOK: &str = "sway-things hook";

/// The functions that read a directory but don't count as blocking (R5): fast scans with a small,
/// bounded result, each with the reason. They are no source of [blocking](crate::blocking).
pub const NOT_BLOCKING: &[(&str, &str)] = &[
    (
        "core::session::process::scan",
        "reads /proc, which the kernel serves from memory, for the processes of the session",
    ),
    (
        "core::outputs::session_processes",
        "reads /proc, which the kernel serves from memory, for the processes of the session",
    ),
    (
        "core::scanners::look::runs",
        "reads /proc, which the kernel serves from memory, for a running process",
    ),
    (
        "core::bar::takeover::in_order",
        "parses the app's own generated 75-bar.conf, one small file without includes",
    ),
    (
        "core::state::history::list",
        "reads the app's own state directory, which holds a few snapshots",
    ),
];

/// The functions that read a file of the user's that may be large or on a slow file system (R5),
/// each with what it reads: they block like a primitive, so the GUI calls them off its main
/// context and an `async fn` of the core on the blocking pool. Whole-file reads aren't primitives
/// of the analysis (most are short and local); these are the ones that matter.
pub const BLOCKING_READS: &[(&str, &str)] = &[
    (
        "core::bar::modules::Modules::load",
        "reads the bar's module definitions, bar.jsonc, which the user may edit and make large",
    ),
    (
        "core::bar::preview::UserCss::read",
        "reads the user's own stylesheet of the bar, a path they pick",
    ),
    (
        "core::bar::takeover::bars",
        "reads the user's sway config files of every bar block, and resolves each one's path",
    ),
    (
        "core::bar::starter::Starter::detect",
        "resolves the paths of the user's sway config files that may start waybar",
    ),
    (
        "core::bar::starter::handover_commands",
        "reads the user's sway config file the handover changes",
    ),
    (
        "core::wallpaper::photos::download::is_downloaded",
        "hashes a downloaded wallpaper photo, a file of several megabytes",
    ),
];

/// The names of [`BLOCKING_READS`], for [`Analysis::build_with`].
pub fn blocking_reads() -> Vec<&'static str> {
    BLOCKING_READS.iter().map(|(name, _)| *name).collect()
}

/// The names of [`NOT_BLOCKING`], for [`Analysis::build`].
pub fn not_blocking() -> Vec<&'static str> {
    NOT_BLOCKING.iter().map(|(name, _)| *name).collect()
}

/// The name of the core's unit.
pub const CORE: &str = "core";

/// One layer of the core.
#[derive(Debug)]
pub struct Layer {
    /// What the layer holds.
    pub name: &'static str,
    /// Its top-level modules.
    pub modules: &'static [&'static str],
}

/// The layers of the core, from the bottom up. A module may use its own layer and the ones before
/// it. A new top-level module must be added here.
pub const CORE_LAYERS: &[Layer] = &[
    Layer {
        name: "foundation",
        modules: &[
            "i18n",
            "atomic",
            "shared",
            "delegate",
            "hook_program",
            "dbus",
            "systemd",
            "version",
            "watch",
            "session",
            "manifest",
            "best_effort",
            "push",
            "child",
            "channel",
            "os_release",
            "shell",
            "home",
        ],
    },
    Layer {
        name: "sway",
        modules: &["command", "sway_config", "ipc"],
    },
    Layer {
        name: "registry",
        modules: &["registry"],
    },
    Layer {
        name: "state",
        modules: &[
            "paths",
            "state",
            "include",
            "ui_state",
            "devices",
            "gsettings",
            "conflict",
            "live",
            "sway_outputs",
        ],
    },
    Layer {
        name: "features",
        modules: &[
            "apps",
            "bar",
            "bindings",
            "bluetooth",
            "brightness",
            "capture",
            "cursor",
            "editor",
            "environment",
            "helpers",
            "look",
            "network",
            "night_light",
            "notifications",
            "outputs",
            "packages",
            "power",
            "printers",
            "region",
            "scanners",
            "sound",
            "swayosd",
            "system",
            "theme",
            "wallpaper",
            "xkb",
        ],
    },
    Layer {
        name: "assembly",
        modules: &["participant", "generate", "view"],
    },
    Layer {
        name: "use cases",
        modules: &["apply", "doctor"],
    },
];

/// The layer of a top-level module of the core: its index (0 is the bottom) and name.
pub fn layer_of(module: &str) -> Option<(usize, &'static str)> {
    CORE_LAYERS
        .iter()
        .enumerate()
        .find(|(_, layer)| layer.modules.contains(&module))
        .map(|(index, layer)| (index, layer.name))
}

/// A broken rule: `from` uses `to` where it may not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// The rule's id, e.g. [`LAYERS`].
    pub rule: &'static str,
    /// The using module, e.g. `core::registry::value`.
    pub from: String,
    /// The used module.
    pub to: String,
    /// Where it is used: `file:line`.
    pub location: String,
    /// What is wrong and what to do.
    pub message: String,
}

/// The top-level modules of the core that [`CORE_LAYERS`] doesn't place.
pub fn unplaced(graph: &Graph) -> Vec<String> {
    let core = core_unit(graph);
    graph
        .modules()
        .iter()
        .filter(|module| Some(module.unit) == core && module.path.len() == 1)
        .filter_map(|module| module.top())
        .filter(|top| layer_of(top).is_none())
        .map(str::to_owned)
        .collect()
}

fn core_unit(graph: &Graph) -> Option<usize> {
    graph
        .modules()
        .iter()
        .find(|module| module.path.is_empty() && module.name == CORE)
        .map(|module| module.unit)
}

fn location(graph: &Graph, edge: &Edge) -> String {
    let file = &graph.modules()[edge.from].file;
    match edge.lines.first() {
        Some(&line) if line > 0 => format!("{file}:{line}"),
        _ => file.clone(),
    }
}

/// The layers of an edge between two modules of the core, both placed: `(from, to)`.
fn edge_layers(graph: &Graph, core: Option<usize>, edge: &Edge) -> Option<(usize, usize)> {
    let modules = graph.modules();
    let (from, to) = (&modules[edge.from], &modules[edge.to]);
    if Some(from.unit) != core || from.unit != to.unit {
        return None;
    }
    Some((layer_of(from.top()?)?.0, layer_of(to.top()?)?.0))
}

/// Whether an edge points to a higher layer of the core, which [`layers`] reports. The cycle rules
/// leave these edges out: every cycle through one ends when it is repaired.
fn upward(graph: &Graph, core: Option<usize>, edge: &Edge) -> bool {
    edge_layers(graph, core, edge).is_some_and(|(from, to)| to > from)
}

/// The edges between modules of the core that point to a higher layer (R1).
pub fn layers(graph: &Graph) -> Vec<Violation> {
    let modules = graph.modules();
    let core = core_unit(graph);
    graph
        .edges()
        .iter()
        .filter_map(|edge| {
            let (from_layer, to_layer) = edge_layers(graph, core, edge)?;
            if to_layer <= from_layer {
                return None;
            }
            let (from, to) = (&modules[edge.from], &modules[edge.to]);
            let name = |layer: usize| CORE_LAYERS.get(layer).map_or("", |layer| layer.name);
            Some(Violation {
                rule: LAYERS,
                from: from.name.clone(),
                to: to.name.clone(),
                location: location(graph, edge),
                message: format!(
                    "{} (layer {from_layer}, {}) uses {} (layer {to_layer}, {}); a module may use only its own \
                     layer and lower ones. Move what it uses down to layer {from_layer} or lower, or move the user up",
                    from.name,
                    name(from_layer),
                    to.name,
                    name(to_layer)
                ),
            })
        })
        .collect()
}

/// The edges from `apply` or `generate` to a module of the features layer (R7): they reach a
/// feature through the participant list instead, so a new feature adds a participant rather than
/// an arm in each of them.
pub fn participants(graph: &Graph) -> Vec<Violation> {
    let modules = graph.modules();
    let core = core_unit(graph);
    graph
        .edges()
        .iter()
        .filter_map(|edge| {
            let (from, to) = (&modules[edge.from], &modules[edge.to]);
            if Some(from.unit) != core || from.unit != to.unit {
                return None;
            }
            let from_top = from.top()?;
            if !THROUGH_PARTICIPANTS.contains(&from_top) {
                return None;
            }
            let (_, to_layer) = layer_of(to.top()?)?;
            if to_layer != FEATURES {
                return None;
            }
            let allowed = PARTICIPANT_EXCEPTIONS
                .iter()
                .any(|(allowed_from, allowed_to, _)| {
                    from.name == *allowed_from && to.name == *allowed_to
                });
            if allowed {
                return None;
            }
            Some(Violation {
                rule: PARTICIPANTS,
                from: from.name.clone(),
                to: to.name.clone(),
                location: location(graph, edge),
                message: format!(
                    "{} uses the feature module {}; `apply` and `generate` reach a feature only \
                     through the participant list. Add what it needs to the feature's participant \
                     (core::participant) and use it from there",
                    from.name, to.name
                ),
            })
        })
        .collect()
}

/// The features the checkup neither uses nor has a reason not to in `reasons`
/// ([`NOT_CHECKED`]), and the ones with a reason that it does use (R7): so a new page can't be
/// forgotten there.
pub fn unchecked(graph: &Graph, reasons: &[(&str, &str)]) -> Vec<String> {
    let modules = graph.modules();
    let core = core_unit(graph);
    let used: BTreeSet<&str> = graph
        .edges()
        .iter()
        .filter(|edge| {
            Some(modules[edge.from].unit) == core && modules[edge.from].top() == Some(DOCTOR)
        })
        .filter_map(|edge| modules[edge.to].top())
        .collect();
    let features: BTreeSet<&str> = modules
        .iter()
        .filter(|module| Some(module.unit) == core)
        .filter_map(Module::top)
        .filter(|top| layer_of(top).is_some_and(|(_, layer)| layer == FEATURES))
        .collect();
    let excused = |feature: &str| reasons.iter().any(|(name, _)| *name == feature);
    let mut found: Vec<String> = features
        .iter()
        .filter(|feature| used.contains(*feature) == excused(feature))
        .map(|feature| {
            if used.contains(feature) {
                format!("{feature} has a reason in NOT_CHECKED, but the checkup uses it")
            } else {
                format!("the checkup doesn't look at {feature}")
            }
        })
        .collect();
    found.extend(
        reasons
            .iter()
            .filter(|(name, _)| !features.contains(name))
            .map(|(name, _)| format!("{name} in NOT_CHECKED is no feature")),
    );
    found
}

/// The constants of the registry that a feature passes on (`pub use crate::registry::output::
/// POSITION` in `outputs`) and `apply` or `generate` names (R7): the keys of a feature's settings.
/// Who names them knows the feature as much as who uses its module. [`FEATURE_KEYS_ALLOWED`] has
/// the ones that are fine.
pub fn feature_keys(graph: &Graph) -> Vec<Violation> {
    let modules = graph.modules();
    let core = core_unit(graph);
    let passed_on = graph.passed_on(|module| {
        Some(module.unit) == core
            && module
                .top()
                .and_then(layer_of)
                .is_some_and(|(_, layer)| layer == FEATURES)
    });
    graph
        .uses()
        .into_iter()
        .filter_map(|used| {
            let (from, to) = (&modules[used.from], &modules[used.to]);
            let item = used.item?;
            if Some(from.unit) != core
                || from.unit != to.unit
                || to.top() != Some("registry")
                || !THROUGH_PARTICIPANTS.contains(&from.top()?)
                || !passed_on.contains(&(used.to, item.clone()))
                || FEATURE_KEYS_ALLOWED
                    .iter()
                    .any(|(name, _)| *name == format!("{}::{item}", to.name))
            {
                return None;
            }
            let location = match used.lines.first() {
                Some(&line) if line > 0 => format!("{}:{line}", from.file),
                _ => from.file.clone(),
            };
            Some(Violation {
                rule: PARTICIPANTS,
                from: from.name.clone(),
                to: format!("{}::{item}", to.name),
                location,
                message: format!(
                    "{} names {}::{item}, a key of a feature's settings; `apply` and `generate` \
                     know a feature only through the participant list. Give it a name that says \
                     what they need it for in core::participant",
                    from.name, to.name
                ),
            })
        })
        .collect()
}

/// The uses of the core's sway layer (`command`, `sway_config`, `ipc`) or of the seam
/// (`participant`) by a front end (R3), except the values of [`FRONT_END_VALUES`]: a front end
/// reaches sway through the core's use cases, so what it sends, reads and watches is decided in one
/// place. A violation names the item (`core::ipc::Client`), or the module where the front end
/// uses the module itself (a glob import).
pub fn front_ends(graph: &Graph) -> Vec<Violation> {
    let modules = graph.modules();
    let core = core_unit(graph);
    graph
        .uses()
        .into_iter()
        .filter_map(|used| {
            let (from, to) = (&modules[used.from], &modules[used.to]);
            if Some(to.unit) != core || !FRONT_END_CRATES.contains(&crate_of(from)) {
                return None;
            }
            let top = to.top()?;
            if top != SEAM && layer_of(top)?.1 != SWAY {
                return None;
            }
            let name = match &used.item {
                Some(item) => format!("{}::{item}", to.name),
                None => to.name.clone(),
            };
            if FRONT_END_VALUES.contains(&name.as_str()) {
                return None;
            }
            let file = &from.file;
            let location = match used.lines.first() {
                Some(&line) if line > 0 => format!("{file}:{line}"),
                _ => file.clone(),
            };
            Some(Violation {
                rule: FRONT_ENDS,
                from: from.name.clone(),
                message: format!(
                    "{} uses {name}; a front end reaches sway only through the core's use cases, not through \
                     its sway layer (command, sway_config, ipc) or the participants. Call a use case that does \
                     it (add one to the core if there is none), or, for a value that talks to nothing, add it \
                     to FRONT_END_VALUES in crates/architecture/src/rules.rs",
                    from.name
                ),
                to: name,
                location,
            })
        })
        .collect()
}

/// What the UI library uses beyond [`UI_LIBRARY_USES`] (R10): it takes plain values and reports
/// what the user did, so it can be shown, tried and tested without a setting, a service or sway.
pub fn ui_library(graph: &Graph) -> Vec<Violation> {
    let modules = graph.modules();
    graph
        .uses()
        .into_iter()
        .filter_map(|used| {
            let (from, to) = (&modules[used.from], &modules[used.to]);
            if crate_of(from) != "ui" || crate_of(to) == "ui" {
                return None;
            }
            let name = match &used.item {
                Some(item) => format!("{}::{item}", to.name),
                None => to.name.clone(),
            };
            let allowed = UI_LIBRARY_USES.iter().any(|allowed| {
                name.strip_prefix(allowed)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with("::"))
            });
            if allowed {
                return None;
            }
            let location = match used.lines.first() {
                Some(&line) if line > 0 => format!("{}:{line}", from.file),
                _ => from.file.clone(),
            };
            Some(Violation {
                rule: UI_LIBRARY,
                from: from.name.clone(),
                message: format!(
                    "{} uses {name}; a component takes plain values and reports what the user did. Let the page \
                     in crates/gui read or do it and hand over the value",
                    from.name
                ),
                to: name,
                location,
            })
        })
        .collect()
}

/// The calls of a front end to a function of the core whose signature names an item of the sway
/// layer that isn't one of [`FRONT_END_VALUES`] (R3): a function that takes a sway client or
/// sway's types, or returns a sway command, is no front-end API, even where the front end never
/// names the item (it got a client from a method, say). Only path calls are seen
/// ([`crate::blocking`]); a method call on a value is not. A violation names the function.
pub fn front_end_calls(graph: &Graph, analysis: &Analysis) -> Vec<Violation> {
    let modules = graph.modules();
    let core = core_unit(graph);
    let mut found = BTreeMap::new();
    for caller in &analysis.functions {
        let from = &modules[caller.module];
        if !FRONT_END_CRATES.contains(&crate_of(from)) {
            continue;
        }
        for used in &caller.uses {
            let Target::Function(module, path) = &used.target else {
                continue;
            };
            for &callee in analysis
                .by_key
                .get(&(*module, path.clone()))
                .into_iter()
                .flatten()
            {
                let callee = &analysis.functions[callee];
                if Some(modules[callee.key.0].unit) != core {
                    continue;
                }
                let sway_items: Vec<String> = callee
                    .signature
                    .iter()
                    .filter(|(defining, _)| {
                        modules[*defining]
                            .top()
                            .and_then(layer_of)
                            .is_some_and(|(_, layer)| layer == SWAY)
                    })
                    .map(|(defining, item)| format!("{}::{item}", modules[*defining].name))
                    .filter(|name| !FRONT_END_VALUES.contains(&name.as_str()))
                    .collect();
                if sway_items.is_empty() {
                    continue;
                }
                found
                    .entry((from.name.clone(), callee.name.clone()))
                    .or_insert_with(|| Violation {
                        rule: FRONT_ENDS,
                        from: from.name.clone(),
                        to: callee.name.clone(),
                        location: format!("{}:{}", from.file, used.line),
                        message: format!(
                            "{} calls {}, whose signature names {}; a front end gets no sway client and                              hands over or gets back none of sway's types or commands. Call a use case                              of the core that connects or uses the applier's client itself (add one if                              there is none), and make this function crate-private",
                            from.name,
                            callee.name,
                            sway_items.join(", ")
                        ),
                    });
            }
        }
    }
    found.into_values().collect()
}

/// The edges between top-level modules of the core that lie on a cycle (R2), leaving out the
/// edges [`layers`] reports.
pub fn module_cycles(graph: &Graph) -> Vec<Violation> {
    let modules = graph.modules();
    let core = core_unit(graph);
    // The top-level modules and, per pair, the first edge between modules in them.
    let mut tops: BTreeMap<String, usize> = BTreeMap::new();
    let mut names = Vec::new();
    let mut pairs: BTreeMap<(usize, usize), Edge> = BTreeMap::new();
    for edge in graph.edges() {
        let (from, to) = (&modules[edge.from], &modules[edge.to]);
        if Some(from.unit) != core || from.unit != to.unit || upward(graph, core, &edge) {
            continue;
        }
        let (Some(a), Some(b)) = (from.top(), to.top()) else {
            continue;
        };
        if a == b {
            continue;
        }
        let mut node = |top: &str| {
            let next = tops.len();
            *tops.entry(top.to_owned()).or_insert_with(|| {
                names.push(format!("{CORE}::{top}"));
                next
            })
        };
        let (a, b) = (node(a), node(b));
        pairs.entry((a, b)).or_insert(edge);
    }
    let adjacency = adjacency(names.len(), pairs.keys().copied());
    let mut out = Vec::new();
    for component in components(&adjacency) {
        let members: BTreeSet<usize> = component.iter().copied().collect();
        let mut cycle: Vec<&str> = members.iter().map(|&node| names[node].as_str()).collect();
        cycle.sort_unstable();
        for (&(a, b), edge) in &pairs {
            if members.contains(&a) && members.contains(&b) {
                out.push(Violation {
                    rule: MODULE_CYCLES,
                    from: names[a].clone(),
                    to: names[b].clone(),
                    location: location(graph, edge),
                    message: format!(
                        "{} uses {} (first: {} → {}), and both lie on a cycle among {}. Break the cycle: move \
                         what both need into a lower module, or invert the dependency",
                        names[a],
                        names[b],
                        modules[edge.from].name,
                        modules[edge.to].name,
                        cycle.join(", ")
                    ),
                });
            }
        }
    }
    out
}

/// The unit a module belongs to for [`file_cycles`]: the modules of one unit may depend on each
/// other in a cycle, modules of different units may not. It is the top-level module (`network`
/// for `network::nm::snapshot`), except in the GUI, where every `widgets::<x>` is a unit of its
/// own, one per page or building block (`widgets::apps` for `widgets::apps::dialogs`; `widgets`
/// itself is one too). `None` for a crate root.
pub fn cycle_unit(module: &Module) -> Option<&[String]> {
    let depth = if module.name.starts_with("gui::") && module.top() == Some("widgets") {
        2
    } else {
        1
    };
    module
        .path
        .get(..depth.min(module.path.len()))
        .filter(|unit| !unit.is_empty())
}

/// The edges on a cycle between modules of one crate that belong to different
/// [cycle units](cycle_unit) (R2), in every crate. A cycle inside one unit, between siblings
/// like `network::agent` and `network::nm` (with its children), is allowed. Crate roots are
/// left out, like the edges [`layers`] reports.
pub fn file_cycles(graph: &Graph) -> Vec<Violation> {
    let modules = graph.modules();
    let core = core_unit(graph);
    let edges: Vec<Edge> = graph
        .edges()
        .into_iter()
        .filter(|edge| {
            let (from, to) = (&modules[edge.from], &modules[edge.to]);
            from.unit == to.unit
                && from.parent.is_some()
                && to.parent.is_some()
                && !upward(graph, core, edge)
        })
        .collect();
    let adjacency = adjacency(modules.len(), edges.iter().map(|edge| (edge.from, edge.to)));
    let mut out = Vec::new();
    for component in components(&adjacency) {
        let members: BTreeSet<usize> = component.iter().copied().collect();
        let mut cycle: Vec<&str> = members
            .iter()
            .map(|&node| modules[node].name.as_str())
            .collect();
        cycle.sort_unstable();
        for edge in &edges {
            let (from, to) = (&modules[edge.from], &modules[edge.to]);
            if !members.contains(&edge.from)
                || !members.contains(&edge.to)
                || cycle_unit(from) == cycle_unit(to)
            {
                continue;
            }
            out.push(Violation {
                rule: FILE_CYCLES,
                from: from.name.clone(),
                to: to.name.clone(),
                location: location(graph, edge),
                message: format!(
                    "{} uses {}, and both lie on a cycle among {}, which crosses units (top-level \
                     modules; in the GUI each `widgets::<x>`). Break the cycle: move what both need into a module both may use, or invert the dependency",
                    from.name,
                    to.name,
                    cycle.join(", ")
                ),
            });
        }
    }
    out
}

/// The crate a module belongs to: `core`, `cli` or `gui` (a binary counts as its crate).
pub(crate) fn crate_of(module: &Module) -> &str {
    let unit = module.name.split("::").next().unwrap_or_default();
    unit.strip_suffix("-bin").unwrap_or(unit)
}

/// Whether a module is `parent` or below it, e.g. `core::registry::app` for `core::registry`.
fn within(module: &Module, parent: &str) -> bool {
    module.name == parent || module.name.starts_with(&format!("{parent}::"))
}

/// The string literals equal to a registry key outside `core::registry` (R4). The constants of the
/// registry name them instead.
pub fn key_literals(graph: &Graph, keys: &BTreeSet<String>) -> Vec<Violation> {
    let modules = graph.modules();
    literals::literals(graph)
        .into_iter()
        .filter(|literal| keys.contains(&literal.value))
        .filter_map(|literal| {
            let module = &modules[literal.module];
            if within(module, "core::registry") {
                return None;
            }
            Some(Violation {
                rule: KEY_LITERALS,
                from: module.name.clone(),
                to: literal.value.clone(),
                location: format!("{}:{}", module.file, literal.line),
                message: format!(
                    "{} spells the registry key \"{}\" as a literal. Use the constant of the registry module that \
                     defines the setting (export one there if there is none), so a renamed key can't miss a reader",
                    module.name, literal.value
                ),
            })
        })
        .collect()
}

/// The string literals that spell out a hook (`sway-things hook …`) outside `core::command` (R4).
/// A violation names the hook, so one per module and hook.
pub fn hook_literals(graph: &Graph) -> Vec<Violation> {
    let modules = graph.modules();
    literals::literals(graph)
        .into_iter()
        .filter_map(|literal| {
            let module = &modules[literal.module];
            let start = literal.value.find(HOOK)?;
            if within(module, "core::command") {
                return None;
            }
            let rest = &literal.value[start + HOOK.len()..];
            let name: String = rest
                .trim_start_matches(' ')
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                .collect();
            let hook = if name.is_empty() {
                HOOK.to_owned()
            } else {
                format!("{HOOK} {name}")
            };
            Some(Violation {
                rule: HOOK_LITERALS,
                from: module.name.clone(),
                message: format!(
                    "{} spells out \"{hook}\" in a literal. Build it from `core::command::Hook` \
                     (`command::hook`, `Hook::command_line`), which the command line maps from, so a renamed hook \
                     can't miss a caller",
                    module.name
                ),
                to: hook,
                location: format!("{}:{}", module.file, literal.line),
            })
        })
        .collect()
}

/// What a text says before a command it wants run, and the programs such commands start with.
const SPELLED_OUT: &[&str] = &[
    "run {command}",
    "it: {",
    "them: {",
    "with: {",
    "to: {",
    "sway-things doctor",
    "sway-things hook",
    "sway-things notifications",
    "sway-things set",
    "swaync -",
    "systemctl ",
    "journalctl ",
    "makoctl ",
];

/// The texts of `core::doctor` that spell out a command or a line to write (R4). In a text it
/// can't be copied: it goes into a snippet of the finding, which the app shows with a button. The
/// report itself, which the command line prints, is left out.
pub fn copied_commands(graph: &Graph) -> Vec<Violation> {
    let modules = graph.modules();
    literals::literals(graph)
        .into_iter()
        .filter_map(|literal| {
            let module = &modules[literal.module];
            // A text starts with a capital letter, a name filled in or a quote, a command doesn't.
            let text = literal
                .value
                .starts_with(|first: char| first.is_uppercase() || "{“".contains(first));
            let lower = literal.value.to_lowercase();
            let command = SPELLED_OUT.iter().find(|command| lower.contains(*command))?;
            (text && within(module, "core::doctor") && !within(module, "core::doctor::report"))
                .then(|| Violation {
                    rule: COPIED_COMMANDS,
                    from: module.name.clone(),
                    to: command.trim().to_owned(),
                    location: format!("{}:{}", module.file, literal.line),
                    message: format!(
                        "{} spells out a command or a line in the text {:?}, where it can't be copied. Give it to \
                         the finding with `with_command` or `with_line`",
                        module.name, literal.value
                    ),
                })
        })
        .collect()
}

/// The modules `stand_in` that aren't declared behind `#[cfg(any(test, feature = "test-support"))]`
/// (R5): a stand-in replaces a service or sway for tests, and the normal build must not have one.
pub fn stand_ins(graph: &Graph) -> Vec<Violation> {
    graph
        .modules()
        .iter()
        .flat_map(|module| {
            module
                .declarations()
                .iter()
                .filter(|declaration| declaration.name == "stand_in")
                .filter(|declaration| !declaration.test_support)
                .map(move |declaration| Violation {
                    rule: STAND_INS,
                    from: module.name.clone(),
                    to: format!("{}::stand_in", module.name),
                    location: format!("{}:{}", module.file, declaration.line),
                    message: format!(
                        "{}::stand_in isn't declared behind #[cfg(any(test, feature = \"test-support\"))]. Put that \
                         attribute on its `mod` item, so only tests build it",
                        module.name
                    ),
                })
        })
        .collect()
}

/// The functions of the core whose docs don't say right whether they block (R5): one that blocks
/// needs a `# Blocking` section, one that doesn't may not have one. Methods of trait impls are left
/// out, their docs are the trait's; so are the initializers of statics, whose blocking the
/// functions that use the static carry.
pub fn blocking_docs(graph: &Graph, analysis: &Analysis) -> Vec<Violation> {
    let modules = graph.modules();
    analysis
        .functions
        .iter()
        .enumerate()
        .filter(|(_, function)| {
            crate_of(&modules[function.module]) == CORE && function.origin == Origin::Function
        })
        .filter_map(|(node, function)| {
            let blocks = analysis.blocks(node);
            if blocks == function.documented {
                return None;
            }
            let (to, message) = if blocks {
                let why = analysis.blocking[node]
                    .and_then(|index| function.uses.get(index))
                    .map_or_else(
                        || "it is a primitive".to_owned(),
                        |used| format!("line {}: {}", used.line, analysis.chain(graph, &used.target)),
                    );
                (
                    "missing # Blocking",
                    format!(
                        "{} blocks ({why}), but its docs have no `# Blocking` section. Add one that says what it \
                         waits for, so callers on the main context know to use gio::spawn_blocking",
                        function.name
                    ),
                )
            } else {
                (
                    "needless # Blocking",
                    format!(
                        "{} has a `# Blocking` section, but nothing it calls blocks. Remove the section (or, if \
                         it does block through a method call the test can't follow, say so in the code)",
                        function.name
                    ),
                )
            };
            Some(Violation {
                rule: BLOCKING_DOCS,
                from: function.name.clone(),
                to: to.to_owned(),
                location: function.location.clone(),
                message,
            })
        })
        .collect()
}

/// Whether the functions of `krate` run on the main context of the app: the GUI and its library.
fn on_main_context(krate: &str) -> bool {
    matches!(krate, "gui" | "ui")
}

/// The GUI functions that run only off the main context: every function that calls them by path
/// does so inside `gio::spawn_blocking` (or `std::thread::spawn`), or is such a function itself.
/// A function no other one calls by path is none: a signal handler, a method or a page's setup
/// runs on the main context.
fn gui_workers(graph: &Graph, analysis: &Analysis) -> BTreeSet<usize> {
    let modules = graph.modules();
    let mut workers: BTreeSet<usize> = analysis
        .functions
        .iter()
        .enumerate()
        .filter(|&(node, function)| {
            on_main_context(crate_of(&modules[function.module]))
                && !analysis.callers[node].is_empty()
        })
        .map(|(node, _)| node)
        .collect();
    loop {
        let before = workers.len();
        let kept: BTreeSet<usize> = workers
            .iter()
            .copied()
            .filter(|&node| {
                analysis.callers[node].iter().all(|&(caller, index)| {
                    analysis.functions[caller]
                        .uses
                        .get(index)
                        .is_some_and(|used| used.off_thread)
                        || workers.contains(&caller)
                })
            })
            .collect();
        workers = kept;
        if workers.len() == before {
            return workers;
        }
    }
}

/// The calls that block where nothing may (R5):
/// - in the GUI and the UI library, on the main context: a use of a primitive or of a blocking function of the core,
///   outside `gio::spawn_blocking`, in a GUI function that may run on the main context (see
///   [`gui_workers`]). A call from one GUI function to another isn't reported: the place where the
///   GUI reaches the primitive or the core is;
/// - in the body of an `async fn` of the core, which blocks the executor that polls it.
///
/// The command line is left out: it has no main loop to block.
pub fn blocking_calls(graph: &Graph, analysis: &Analysis) -> Vec<Violation> {
    let modules = graph.modules();
    let workers = gui_workers(graph, analysis);
    let mut out = Vec::new();
    for (node, function) in analysis.functions.iter().enumerate() {
        let krate = crate_of(&modules[function.module]);
        let gui = on_main_context(krate) && !workers.contains(&node);
        let core_async = krate == CORE && function.is_async;
        if !gui && !core_async {
            continue;
        }
        for used in &function.uses {
            if used.off_thread || !analysis.target_blocks(&used.target) {
                continue;
            }
            let mut called = analysis.nodes(&used.target).iter();
            let in_gui = |&node: &usize| {
                on_main_context(crate_of(&modules[analysis.functions[node].module]))
            };
            if gui && called.any(in_gui) {
                continue;
            }
            let to = analysis.target_name(graph, &used.target);
            let chain = analysis.chain(graph, &used.target);
            let file = function.location.split(':').next().unwrap_or_default();
            let message = if gui {
                format!(
                    "{} calls {to} on the main context, and it blocks ({chain}). Run it in \
                     gio::spawn_blocking and hand the result back to the main context",
                    function.name
                )
            } else {
                format!(
                    "the async fn {} calls {to}, which blocks ({chain}) the executor that polls it. Use an \
                     async counterpart, or run it in a thread",
                    function.name
                )
            };
            out.push(Violation {
                rule: BLOCKING_CALLS,
                from: function.name.clone(),
                to,
                location: format!("{file}:{}", used.line),
                message,
            });
        }
    }
    out
}

fn adjacency(nodes: usize, edges: impl Iterator<Item = (usize, usize)>) -> Vec<Vec<usize>> {
    let mut adjacency = vec![Vec::new(); nodes];
    for (from, to) in edges {
        if let Some(list) = adjacency.get_mut(from) {
            list.push(to);
        }
    }
    adjacency
}

/// The strongly connected components with more than one node (Tarjan's algorithm).
fn components(adjacency: &[Vec<usize>]) -> Vec<Vec<usize>> {
    struct State<'a> {
        adjacency: &'a [Vec<usize>],
        index: Vec<Option<usize>>,
        low: Vec<usize>,
        on_stack: Vec<bool>,
        stack: Vec<usize>,
        next: usize,
        out: Vec<Vec<usize>>,
    }

    fn visit(state: &mut State<'_>, node: usize) {
        state.index[node] = Some(state.next);
        state.low[node] = state.next;
        state.next += 1;
        state.stack.push(node);
        state.on_stack[node] = true;
        let adjacency = state.adjacency;
        for &next in &adjacency[node] {
            match state.index[next] {
                None => {
                    visit(state, next);
                    state.low[node] = state.low[node].min(state.low[next]);
                }
                Some(index) if state.on_stack[next] => state.low[node] = state.low[node].min(index),
                Some(_) => {}
            }
        }
        if Some(state.low[node]) == state.index[node] {
            let mut component = Vec::new();
            while let Some(member) = state.stack.pop() {
                state.on_stack[member] = false;
                component.push(member);
                if member == node {
                    break;
                }
            }
            if component.len() > 1 {
                component.sort_unstable();
                state.out.push(component);
            }
        }
    }

    let nodes = adjacency.len();
    let mut state = State {
        adjacency,
        index: vec![None; nodes],
        low: vec![0; nodes],
        on_stack: vec![false; nodes],
        stack: Vec::new(),
        next: 0,
        out: Vec::new(),
    };
    for node in 0..nodes {
        if state.index[node].is_none() {
            visit(&mut state, node);
        }
    }
    state.out.sort();
    state.out
}

/// The pieces of a message or a wrapping label that a GUI module outside [`COMPONENT_MODULES`]
/// builds by hand (R8): a label made to wrap (`set_wrap(true)`, `set_wrap_mode` with a mode that
/// breaks words or characters, `set_justify`), a sign's icon by name ([`SIGN_ICONS`]) and the class
/// of a part of a component ([`COMPONENT_CLASSES`]). The components build them alike everywhere: `text::wrapped`, `message::new` and its family.
pub fn hand_built(graph: &Graph) -> Vec<Violation> {
    let modules = graph.modules();
    let outside = |module: &Module| {
        (module.name == "gui" || module.name.starts_with("gui::"))
            && !COMPONENT_MODULES.contains(&module.name.as_str())
    };
    let mut found = Vec::new();
    for call in calls::calls(graph) {
        let module = &modules[call.module];
        let wraps = match call.method.as_str() {
            "set_wrap" => call.names.iter().any(|name| name == "true"),
            "set_wrap_mode" => call
                .names
                .iter()
                .any(|name| matches!(name.as_str(), "Word" | "Char" | "WordChar")),
            "set_justify" => true,
            _ => false,
        };
        let allowed = COMPONENT_EXCEPTIONS
            .iter()
            .any(|(from, method, _)| module.name == *from && call.method == *method);
        if !wraps || !outside(module) || allowed {
            continue;
        }
        found.push(Violation {
            rule: COMPONENTS,
            from: module.name.clone(),
            to: call.method.clone(),
            location: format!("{}:{}", module.file, call.line),
            message: format!(
                "{} makes a label wrap with `{}`. Build it with `widgets::text` (`wrapped`, `dim`, \
                 `wrap`, `wrap_centered`) or as a message (`widgets::message`), so it wraps and \
                 aligns like every other",
                module.name, call.method
            ),
        });
    }
    for literal in literals::literals(graph) {
        let module = &modules[literal.module];
        let class = COMPONENT_CLASSES
            .iter()
            .find(|(class, _)| *class == literal.value);
        if let Some((class, component)) = class.filter(|_| outside(module)) {
            found.push(Violation {
                rule: COMPONENTS,
                from: module.name.clone(),
                to: (*class).to_owned(),
                location: format!("{}:{}", module.file, literal.line),
                message: format!(
                    "{} gives a widget the class \"{class}\". Take `sway_things_ui::{component}`, so \
                     it looks like every other",
                    module.name
                ),
            });
        }
        if !SIGN_ICONS.contains(&literal.value.as_str()) || !outside(module) {
            continue;
        }
        found.push(Violation {
            rule: COMPONENTS,
            from: module.name.clone(),
            to: literal.value.clone(),
            location: format!("{}:{}", module.file, literal.line),
            message: format!(
                "{} names the sign \"{}\". Show a message of its kind (`widgets::message`) or its \
                 sign with `message::icon`, so its icon, color and place match every other",
                module.name, literal.value
            ),
        });
    }
    found
}

/// The GTK controls a GUI module uses although the UI library has a component for them (R8): one of
/// [`REPLACED`] by name, or one of [`INSIDE`] that it makes. Once per module and control.
pub fn gtk_controls(graph: &Graph) -> Vec<Violation> {
    let modules = graph.modules();
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    for named in controls::named(graph) {
        let module = &modules[named.module];
        let of = |list: &[(&str, &'static str)]| {
            list.iter()
                .find(|(control, _)| named.name == *control)
                .map(|(_, component)| *component)
        };
        let component = of(REPLACED).or_else(|| of(INSIDE).filter(|_| named.made));
        let Some(component) = component else {
            continue;
        };
        let allowed = CONTROL_EXCEPTIONS
            .iter()
            .any(|(from, control, _)| module.name == *from && named.name == *control);
        let is_gui = module.name == "gui" || module.name.starts_with("gui::");
        if !is_gui || allowed || !seen.insert((named.module, named.name.clone())) {
            continue;
        }
        found.push(Violation {
            rule: COMPONENTS,
            from: module.name.clone(),
            to: format!("gtk::{}", named.name),
            location: format!("{}:{}", module.file, named.line),
            message: format!(
                "{} uses `gtk::{}`. Take `sway_things_ui::{component}`, so it looks and moves like \
                 every other",
                module.name, named.name
            ),
        });
    }
    found
}

/// The durations of animations written outside [`MOTION_MODULE`] (R9): a number in
/// `set_transition_duration`, and a time in one of the stylesheets `sheets` (path and text) that
/// isn't a token.
pub fn durations(graph: &Graph, sheets: &[(String, String)]) -> Vec<Violation> {
    let modules = graph.modules();
    let mut found = Vec::new();
    for call in calls::calls(graph) {
        let module = &modules[call.module];
        let draws = ["gui", "ui"].contains(&module.name.split("::").next().unwrap_or_default());
        if !draws
            || module.name == MOTION_MODULE
            || call.method != "set_transition_duration"
            || !call.numbers
        {
            continue;
        }
        found.push(Violation {
            rule: MOTION,
            from: module.name.clone(),
            to: call.method.clone(),
            location: format!("{}:{}", module.file, call.line),
            message: format!(
                "{} says itself how long something moves. Take a duration of `sway_things_ui::motion`",
                module.name
            ),
        });
    }
    for (path, text) in sheets {
        for (line, time) in times(text) {
            found.push(Violation {
                rule: MOTION,
                from: path.clone(),
                to: time.clone(),
                location: format!("{path}:{line}"),
                message: format!(
                    "{path} says {time} itself. Take a token (`var(--st-state)`, `var(--st-move)`), \
                     which comes from `sway_things_ui::motion`"
                ),
            });
        }
    }
    found
}

/// The times (`150ms`, `1.5s`) outside the comments of a stylesheet, each with its line.
fn times(sheet: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    let mut in_comment = false;
    for (index, line) in sheet.lines().enumerate() {
        let mut code = String::new();
        let mut rest = line;
        while !rest.is_empty() {
            let end = if in_comment { "*/" } else { "/*" };
            let (part, next) = rest
                .split_once(end)
                .map_or((rest, None), |(a, b)| (a, Some(b)));
            if !in_comment {
                code.push_str(part);
                code.push(' ');
            }
            let Some(next) = next else { break };
            in_comment = !in_comment;
            rest = next;
        }
        let words =
            code.split(|sign: char| !(sign.is_ascii_alphanumeric() || "-_.#".contains(sign)));
        for word in words {
            let number = word.strip_suffix("ms").or_else(|| word.strip_suffix('s'));
            if number.is_some_and(|number| number.parse::<f64>().is_ok()) {
                found.push((index + 1, word.to_owned()));
            }
        }
    }
    found
}
