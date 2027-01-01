// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Taking the keys pressed on a dialog, for the dialogs of a shortcut and of a mode: sway passes
//! every key to the window while its field listens, and a key press becomes the keys of an item.

use gtk::gdk;
use gtk::prelude::*;
use sway_things_core::sway_config::bindings::Modifiers;

use super::parts;

/// What the key field made of a key press.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Captured {
    /// Only a modifier: the field waits for the key.
    Wait,
    /// Escape alone: the field stops listening and keeps the keys it had.
    Cancel,
    /// Backspace alone: the keys are cleared.
    Clear,
    /// The keys as an item writes them (`$mod+Shift+e`).
    Keys(String),
}

/// What the key press of `name` (the keysym of the key's first level) with the modifiers
/// `state` makes. `main` is the main modifier, which becomes `$mod`; `modifier` says whether the
/// key itself is a modifier. `level` is the shift level the key gave: GTK 4 has no mask for
/// `Mod5`, but a third level or above (`AltGr`, which XKB maps to `Mod5`) shows in it. GTK 4 has
/// none for `Mod3` either, which no common layout uses.
pub fn capture(
    name: &str,
    state: gdk::ModifierType,
    level: u32,
    main: Modifiers,
    modifier: bool,
) -> Captured {
    if modifier {
        return Captured::Wait;
    }
    let held = [
        (gdk::ModifierType::SUPER_MASK, Modifiers::SUPER, "Mod4"),
        (gdk::ModifierType::ALT_MASK, Modifiers::ALT, "Mod1"),
        (gdk::ModifierType::CONTROL_MASK, Modifiers::CTRL, "Ctrl"),
        (gdk::ModifierType::SHIFT_MASK, Modifiers::SHIFT, "Shift"),
    ];
    let mut parts: Vec<&str> = held
        .iter()
        .filter(|(mask, _, _)| state.contains(*mask))
        .map(|(_, modifier, word)| if *modifier == main { "$mod" } else { word })
        .collect();
    if level >= 2 {
        parts.push("Mod5");
    }
    if parts.is_empty() {
        match name {
            "Escape" => return Captured::Cancel,
            "BackSpace" => return Captured::Clear,
            _ => {}
        }
    }
    parts.push(name);
    Captured::Keys(parts.join("+"))
}

/// A key pressed on a window that listens.
pub(super) struct Press {
    /// What the key is called on its first level.
    name: String,
    /// The modifiers held with it.
    state: gdk::ModifierType,
    /// The shift level it gave.
    level: u32,
    /// The modifiers held once it is down, if it is a modifier itself.
    pub(super) held: Option<Modifiers>,
}

impl Press {
    /// The key press `controller` of `window` reports.
    pub(super) fn read(
        window: &gtk::Window,
        controller: &gtk::EventControllerKey,
        keyval: gdk::Key,
        keycode: u32,
        state: gdk::ModifierType,
    ) -> Self {
        let event = controller
            .current_event()
            .and_then(|event| event.downcast::<gdk::KeyEvent>().ok());
        let pressed = parts::modifier_key(keyval);
        let modifier = event
            .as_ref()
            .map_or(!pressed.is_empty(), gdk::KeyEvent::is_modifier);
        let layout = event.as_ref().map_or(0, gdk::KeyEvent::layout);
        Self {
            name: first_level(&WidgetExt::display(window), keycode, layout)
                .or_else(|| keyval.to_lower().name().map(|name| name.to_string()))
                .unwrap_or_default(),
            state,
            level: event.as_ref().map_or(0, gdk::KeyEvent::level),
            held: modifier.then(|| parts::held_in(state).union(pressed)),
        }
    }

    /// What it makes ([`capture`]), with the main modifier `main`.
    pub(super) fn capture(&self, main: Modifiers) -> Captured {
        capture(
            &self.name,
            self.state,
            self.level,
            main,
            self.held.is_some(),
        )
    }
}

/// Has sway pass every key to `window` from now on (`on`), or no longer; `was` says whether it
/// did.
pub(super) fn pass_keys(window: &gtk::Window, was: bool, on: bool) {
    let Some(toplevel) = window.surface().and_downcast::<gdk::Toplevel>() else {
        return;
    };
    if on && !was {
        toplevel.inhibit_system_shortcuts(None::<&gdk::Event>);
    } else if !on && was {
        toplevel.restore_system_shortcuts();
    }
}

/// The keysym of the first level of `keycode` in `layout`.
fn first_level(display: &gdk::Display, keycode: u32, layout: u32) -> Option<String> {
    display
        .map_keycode(keycode)?
        .into_iter()
        .find(|(key, _)| key.level() == 0 && key.group() == i32::try_from(layout).unwrap_or(0))
        .and_then(|(_, keyval)| keyval.name())
        .map(|name| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_presses_become_keys() {
        let none = gdk::ModifierType::empty();
        let super_shift = gdk::ModifierType::SUPER_MASK | gdk::ModifierType::SHIFT_MASK;
        let keys = |keys: &str| Captured::Keys(keys.to_owned());
        let cases = [
            (
                ("e", super_shift, 0, Modifiers::SUPER, false),
                keys("$mod+Shift+e"),
            ),
            (
                ("e", super_shift, 0, Modifiers::ALT, false),
                keys("Mod4+Shift+e"),
            ),
            (
                (
                    "Return",
                    gdk::ModifierType::CONTROL_MASK,
                    0,
                    Modifiers::SUPER,
                    false,
                ),
                keys("Ctrl+Return"),
            ),
            (
                (
                    "Super_L",
                    gdk::ModifierType::SUPER_MASK,
                    0,
                    Modifiers::SUPER,
                    true,
                ),
                Captured::Wait,
            ),
            (
                ("Escape", none, 0, Modifiers::SUPER, false),
                Captured::Cancel,
            ),
            (
                ("BackSpace", none, 0, Modifiers::SUPER, false),
                Captured::Clear,
            ),
            (
                (
                    "Escape",
                    gdk::ModifierType::SUPER_MASK,
                    0,
                    Modifiers::SUPER,
                    false,
                ),
                keys("$mod+Escape"),
            ),
            // AltGr gives the third level, which sway sees as Mod5.
            (
                (
                    "q",
                    gdk::ModifierType::SUPER_MASK,
                    2,
                    Modifiers::SUPER,
                    false,
                ),
                keys("$mod+Mod5+q"),
            ),
            (("a", none, 0, Modifiers::SUPER, false), keys("a")),
        ];
        for ((name, state, level, main, modifier), expected) in cases {
            assert_eq!(
                capture(name, state, level, main, modifier),
                expected,
                "{name}"
            );
        }
    }
}
