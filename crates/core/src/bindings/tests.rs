// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::HashMap;
use std::path::Path;

use proptest::prelude::*;

use super::ours::{self, BINDINGS, MODIFIER, PLAYER, PLAYER_OSD, VOLUME, VOLUME_OSD};
use super::*;
use crate::command::Target;
use crate::command::model;
use crate::generate::Locations;
use crate::include::IncludeStatus;
use crate::paths::Paths;
use crate::registry::{Registry, Value};
use crate::state::State;
use crate::sway_config::bindings::keys::{self, Key, Modifiers};
use crate::sway_config::bindings::*;
use crate::sway_config::{MemoryFiles, parse};

fn words(text: &str) -> Vec<String> {
    text.split(' ').map(str::to_owned).collect()
}

fn line(text: &str) -> Line {
    let mut words = words(text);
    let name = words.remove(0);
    Line::read(&name, &words).unwrap()
}

fn id(text: &str) -> Identity {
    line(text).identity(None)
}

#[test]
fn reads_options_keys_and_command() {
    let line = line("bindsym --locked --to-code --no-repeat Mod4+Shift+e exec swaynag -m bye");
    assert!(line.flags.locked && line.flags.to_code && line.flags.no_repeat);
    assert!(!line.unbind && !line.code);
    assert_eq!(line.keys, "Mod4+Shift+e");
    assert_eq!(
        line.combo.modifiers,
        Modifiers::SUPER.union(Modifiers::SHIFT)
    );
    assert_eq!(line.combo.keys, [Key::Sym("e".to_owned())]);
    assert_eq!(line.command.as_deref(), Some("exec swaynag -m bye"));
}

#[test]
fn spellings_of_one_binding_are_the_same_binding() {
    let base = id("bindsym Mod4+Shift+e exit");
    for other in [
        "bindsym Super+Shift+e kill",
        "bindsym shift+mod4+E kill",
        "bindsym Shift+SUPER+e kill",
        "bindsym Mod4++Shift+e kill",
        "bindsym --no-repeat Mod4+Shift+e kill",
        "bindsym --no-warn Mod4+Shift+e kill",
    ] {
        assert_eq!(id(other), base, "{other}");
    }
    assert_eq!(id("bindsym Mod1+x a"), id("bindsym Alt+x b"));
    assert_eq!(id("bindsym Ctrl+x a"), id("bindsym control+x b"));
    assert_eq!(id("bindsym Mod4+a+b a"), id("bindsym Mod4+b+a b"));
    assert_eq!(id("bindsym Prior a"), id("bindsym Page_Up b"));
}

#[test]
fn options_and_kinds_make_other_bindings() {
    let base = id("bindsym Mod4+e exit");
    for other in [
        "bindsym --locked Mod4+e exit",
        "bindsym --release Mod4+e exit",
        "bindsym --inhibited Mod4+e exit",
        "bindsym --input-device=1:1:kbd Mod4+e exit",
        "bindsym Mod4+Shift+e exit",
        "bindcode Mod4+26 exit",
        "bindsym Mod4+Group2+e exit",
    ] {
        assert_ne!(id(other), base, "{other}");
    }
    // Without a keymap a `--to-code` binding stays a keysym binding, as when sway can't
    // translate it.
    assert_eq!(id("bindsym --to-code Mod4+e exit"), base);
}

#[test]
fn mouse_bindings_are_read_like_sway() {
    let button = line("bindsym --whole-window Mod4+button3 kill");
    assert_eq!(button.combo.device, Device::Mouse);
    assert_eq!(button.combo.keys, [Key::Button(0x111)]);
    assert_eq!(
        line("bindsym Mod4+BTN_RIGHT kill").identity(None),
        line("bindsym Mod4+button3 kill").identity(None),
    );
    // A button on the title bar is another binding than over the whole window.
    assert_ne!(
        id("bindsym Mod4+button3 kill"),
        id("bindsym --whole-window Mod4+button3 kill")
    );
    assert_eq!(line("bindcode 272 kill").combo.device, Device::Mouse);
    assert_eq!(line("bindcode 38 kill").combo.keys, [Key::Code(38)]);
    assert!(Line::read("bindsym", &words("button0 kill")).is_err());
}

#[test]
fn lines_sway_rejects_are_errors() {
    for text in [
        "bindsym Mod4+x",
        "bindsym --locked",
        "bindsym $mod+x exec foot",
        "bindsym Group5+x kill",
        "bindsym Group1+Group2+x kill",
    ] {
        let mut words = words(text);
        let name = words.remove(0);
        assert!(Line::read(&name, &words).is_err(), "{text}");
    }
    assert!(matches!(
        Line::read("exec", &words("foot")),
        Err(LineError::NotABinding)
    ));
    // An unbind needs no command.
    assert!(line("unbindsym Mod4+x").unbind);
}

#[test]
fn labels_read_like_people_read_them() {
    let shown = |text: &str| -> Vec<String> {
        line(text)
            .labels(Modifiers::SUPER, None)
            .iter()
            .map(crate::i18n::Text::english)
            .collect()
    };
    assert_eq!(shown("bindsym Shift+Mod4+e exit"), ["Super", "Shift", "E"]);
    assert_eq!(
        shown("bindsym Ctrl+Mod1+Delete x"),
        ["Ctrl", "Alt", "Delete"]
    );
    assert_eq!(shown("bindsym Mod4+Return x"), ["Super", "Enter"]);
    assert_eq!(shown("bindsym XF86AudioRaiseVolume x"), ["Volume Up"]);
    assert_eq!(shown("bindsym Mod4+KP_1 x"), ["Super", "Keypad 1"]);
    assert_eq!(shown("bindsym Mod4+minus x"), ["Super", "-"]);
    assert_eq!(shown("bindcode Mod4+38 x"), ["Super", "key 38"]);
    assert_eq!(shown("bindsym --whole-window button4 x"), ["Scroll Up"]);
}

#[test]
fn every_named_key_has_its_label() {
    for (name, label) in [
        ("Return", "Enter"),
        ("space", "Space"),
        ("Escape", "Esc"),
        ("BackSpace", "Backspace"),
        ("Delete", "Delete"),
        ("Insert", "Insert"),
        ("Tab", "Tab"),
        ("Home", "Home"),
        ("End", "End"),
        ("Prior", "Page Up"),
        ("Next", "Page Down"),
        ("Left", "Left"),
        ("Right", "Right"),
        ("Up", "Up"),
        ("Down", "Down"),
        ("Print", "Print"),
        ("XF86AudioRaiseVolume", "Volume Up"),
        ("XF86AudioLowerVolume", "Volume Down"),
        ("XF86AudioMute", "Mute"),
        ("XF86AudioMicMute", "Microphone Mute"),
        ("XF86MonBrightnessUp", "Brightness Up"),
        ("XF86MonBrightnessDown", "Brightness Down"),
        ("XF86AudioPlay", "Play"),
        ("XF86AudioPause", "Pause"),
        ("XF86AudioStop", "Stop"),
        ("XF86AudioNext", "Next Track"),
        ("XF86AudioPrev", "Previous Track"),
        ("minus", "-"),
        ("equal", "="),
        ("plus", "+"),
        ("comma", ","),
        ("period", "."),
        ("slash", "/"),
        ("backslash", "\\"),
        ("semicolon", ";"),
        ("apostrophe", "'"),
        ("grave", "`"),
        ("bracketleft", "["),
        ("bracketright", "]"),
        ("exclam", "!"),
        ("asterisk", "*"),
    ] {
        assert_eq!(keys::key_label(name).english(), label, "{name}");
    }
    // A named key's label is translated, not its keysym shown as it is.
    assert_eq!(
        keys::key_label("Delete"),
        crate::i18n::Text::new(crate::msg!("Delete"))
    );
}

#[test]
fn the_no_warn_option_is_read() {
    let warned = line("bindsym --no-warn Mod4+Return exec foot");
    assert!(warned.flags.no_warn);
    assert_eq!(warned.keys, "Mod4+Return");
    assert!(!line("bindsym Mod4+Return exec foot").flags.no_warn);
}

struct Us;

impl Keymap for Us {
    fn keycode(&self, name: &str) -> Option<u32> {
        match name {
            "a" => Some(38),
            "e" => Some(26),
            "return" => Some(36),
            _ => None,
        }
    }

    fn keysym(&self, code: u32) -> Option<String> {
        match code {
            38 => Some("a".to_owned()),
            26 => Some("e".to_owned()),
            _ => None,
        }
    }
}

#[test]
fn a_keymap_names_keycodes_and_translates_to_code() {
    let labels: Vec<String> = line("bindcode Mod4+38 x")
        .labels(Modifiers::SUPER, Some(&Us))
        .iter()
        .map(crate::i18n::Text::english)
        .collect();
    assert_eq!(labels, ["Super", "A"]);
    assert_eq!(
        line("bindsym --to-code Mod4+a x").identity(Some(&Us)),
        line("bindcode Mod4+38 y").identity(Some(&Us)),
    );
}

#[test]
fn commands_are_kept_as_sway_keeps_them() {
    let command = BindCommand::new("  exec   foot  -e 'a  b'  ").unwrap();
    assert_eq!(command.as_str(), "exec foot -e 'a  b'");
    assert_eq!(BindCommand::new(""), Err(CommandError::Empty));
    assert_eq!(BindCommand::new("exec a\\b"), Err(CommandError::Backslash));
    assert_eq!(
        BindCommand::new("exec a\nb"),
        Err(CommandError::ControlCharacter)
    );
    assert_eq!(
        BindCommand::new("exec echo {"),
        Err(CommandError::OpensBlock)
    );
    assert_eq!(BindCommand::new("exec \"a "), Err(CommandError::Unbalanced));
    assert_eq!(
        BindCommand::new("[app_id=x kill"),
        Err(CommandError::Unbalanced)
    );
    // A bracket inside quotes neither opens nor closes criteria.
    assert!(BindCommand::new("exec \"a [b\"").is_ok());
    assert!(BindCommand::new("exec 'a [b'").is_ok());
    assert_eq!(
        BindCommand::new("[title=\"]\" kill"),
        Err(CommandError::Unbalanced)
    );
    assert!(BindCommand::checked("focus left; kill").is_ok());
    assert!(BindCommand::checked("[app_id=foot] kill").is_ok());
    assert_eq!(
        BindCommand::checked("fokus left"),
        Err(CommandError::UnknownCommand("fokus".to_owned()))
    );
}

#[test]
fn actions_make_commands_and_are_read_back() {
    let cases = [
        (
            Action::Run("foot -e htop".to_owned()),
            "exec \"foot -e htop\"",
        ),
        (
            Action::Run("notify-send \"a b\"".to_owned()),
            "exec 'notify-send \"a b\"'",
        ),
        (Action::Run("echo $HOME".to_owned()), "exec \"echo $$HOME\""),
        (Action::Focus(Direction::Left), "focus left"),
        (Action::Move(Direction::Down), "move down"),
        (Action::Workspace(3), "workspace number 3"),
        (
            Action::MoveToWorkspace(10),
            "move container to workspace number 10",
        ),
        (Action::Close, "kill"),
        (Action::Fullscreen, "fullscreen toggle"),
        (Action::Floating, "floating toggle"),
        (Action::Lock, "exec \"sway-things hook idle lock\""),
        (Action::NotificationPanel, "exec \"sway-things hook panel\""),
        (
            Action::DoNotDisturb,
            "exec \"sway-things notifications dnd toggle\"",
        ),
        (Action::Sway("layout tabbed".to_owned()), "layout tabbed"),
    ];
    for (action, command) in cases {
        let built = action.command().unwrap();
        assert_eq!(built.as_str(), command);
        assert_eq!(Action::of(&built), action, "{command}");
    }
    assert_eq!(
        Action::Workspace(0).command(),
        Err(CommandError::InvalidWorkspace)
    );
    assert_eq!(
        Action::Run(" ".to_owned()).command(),
        Err(CommandError::NotAProgram)
    );
    // A hand-written exec without quotes is read as the line it runs.
    let plain = BindCommand::new("exec foot -e htop").unwrap();
    assert_eq!(Action::of(&plain), Action::Run("foot -e htop".to_owned()));
    // An exec without a program stays sway's command.
    let bare = BindCommand::new("exec").unwrap();
    assert_eq!(Action::of(&bare), Action::Sway("exec".to_owned()));
}

#[test]
fn swayosd_commands_are_described_with_their_display() {
    let described = |command: &str| describe(command).map(|text| text.english());
    for (command, text) in [
        (
            "exec swayosd-client --output-volume raise",
            "Raise the volume, with an on-screen display",
        ),
        (
            "exec swayosd-client --output-volume -10 --device alsa_output.x",
            "Lower the volume, with an on-screen display",
        ),
        (
            "exec swayosd-client --output-volume=mute-toggle",
            "Mute or unmute the sound, with an on-screen display",
        ),
        (
            "exec swayosd-client --input-volume mute-toggle",
            "Mute or unmute the microphone, with an on-screen display",
        ),
        (
            "exec swayosd-client --monitor DP-1 --brightness +10",
            "Brighten the display, with an on-screen display",
        ),
        (
            "exec /usr/bin/swayosd-client --brightness lower",
            "Dim the display, with an on-screen display",
        ),
        (
            "exec swayosd-client --playerctl play-pause",
            "Play or pause, with an on-screen display",
        ),
        (
            "exec swayosd-client --playerctl play",
            "Play or pause, with an on-screen display",
        ),
        (
            "exec swayosd-client --playerctl pause",
            "Play or pause, with an on-screen display",
        ),
        (
            "exec swayosd-client --playerctl next",
            "Next track, with an on-screen display",
        ),
        (
            "exec swayosd-client --playerctl prev",
            "Previous track, with an on-screen display",
        ),
        (
            "exec swayosd-client --playerctl previous",
            "Previous track, with an on-screen display",
        ),
        (
            "exec swayosd-client --playerctl stop",
            "Stop playing, with an on-screen display",
        ),
    ] {
        assert_eq!(described(command).as_deref(), Some(text), "{command}");
        assert_eq!(Category::of(command), Category::Media, "{command}");
    }
    // A brightness without a sign sets it, and the caps lock only shows: the command shows.
    assert_eq!(
        described("exec swayosd-client --brightness 40").as_deref(),
        Some("Run swayosd-client --brightness 40")
    );
    assert_eq!(
        described("exec swayosd-client --caps-lock").as_deref(),
        Some("Run swayosd-client --caps-lock")
    );
}

#[test]
fn the_bindings_of_workspaces_go_by_number() {
    let mut commands = vec![
        "workspace back_and_forth",
        "move container to workspace number 11",
        "workspace number 11",
        "move workspace to output left",
        "workspace mail",
        "workspace number \"12:web\"",
        "move container to workspace number 2",
        "workspace number 10",
        "workspace number 2",
        "move to workspace next",
    ];
    commands.sort_by_key(|command| workspace_order(command));
    assert_eq!(
        commands,
        [
            "workspace number 2",
            "workspace number 10",
            "workspace number 11",
            "workspace number \"12:web\"",
            "workspace mail",
            "move container to workspace number 2",
            "move container to workspace number 11",
            "workspace back_and_forth",
            "move workspace to output left",
            "move to workspace next",
        ]
    );
}

#[test]
fn moves_and_the_tools_of_sound_and_notifications_are_described() {
    let described = |command: &str| describe(command).map(|text| text.english());
    for (command, text) in [
        ("focus child", "Focus the child container"),
        ("move left", "Move the window left"),
        ("move down", "Move the window down"),
        ("move scratchpad", "Move the window to the scratchpad"),
        (
            "move container to scratchpad",
            "Move the window to the scratchpad",
        ),
        (
            "move window to scratchpad",
            "Move the window to the scratchpad",
        ),
        (
            "exec pactl set-source-mute @DEFAULT_SOURCE@ toggle",
            "Mute or unmute the microphone",
        ),
        (
            "exec wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle",
            "Mute or unmute the sound",
        ),
        ("exec wpctl status", "Run wpctl status"),
        (
            "exec swaync-client -t",
            "Open or close the notification panel",
        ),
        (
            "exec swaync-client --toggle-panel",
            "Open or close the notification panel",
        ),
        ("exec swaync-client -C", "Clear the notifications"),
        ("exec swaync-client --close-all", "Clear the notifications"),
        ("exec swaync-client -R", "Run swaync-client -R"),
        (
            "exec makoctl mode -t do-not-disturb",
            "Switch Do Not Disturb",
        ),
        (
            "exec makoctl mode -s do-not-disturb",
            "Run makoctl mode -s do-not-disturb",
        ),
        ("exec dunstctl set-paused toggle", "Switch Do Not Disturb"),
        ("exec dunstctl close", "Run dunstctl close"),
    ] {
        assert_eq!(described(command).as_deref(), Some(text), "{command}");
    }
}

#[test]
fn commands_are_described_and_grouped() {
    let described = |command: &str| describe(command).map(|text| text.english());
    assert_eq!(described("kill").as_deref(), Some("Close the window"));
    assert_eq!(
        described("focus left").as_deref(),
        Some("Focus the window to the left")
    );
    assert_eq!(
        described("workspace number 4").as_deref(),
        Some("Go to workspace 4")
    );
    assert_eq!(
        described("move container to workspace number 4").as_deref(),
        Some("Move the window to workspace 4")
    );
    assert_eq!(described("exec \"foot\"").as_deref(), Some("Run foot"));
    assert_eq!(
        described("move workspace to output left").as_deref(),
        Some("Move the workspace to the display on the left")
    );
    assert_eq!(
        described("move workspace output up").as_deref(),
        Some("Move the workspace to the display above")
    );
    assert_eq!(described("move workspace to output DP-1"), None);
    // The words sway gives a meaning are not names of workspaces.
    for (command, text) in [
        ("workspace next", "Go to the next workspace"),
        ("workspace next_on_output", "Go to the next workspace"),
        ("workspace prev", "Go to the previous workspace"),
        ("workspace prev_on_output", "Go to the previous workspace"),
        ("workspace back_and_forth", "Go back to the last workspace"),
        ("workspace mail", "Go to workspace mail"),
    ] {
        assert_eq!(described(command).as_deref(), Some(text), "{command}");
    }
    for (command, text) in [
        (
            "exec wpctl set-volume -l 1.0 @DEFAULT_AUDIO_SINK@ 5%+",
            "Raise the volume",
        ),
        (
            "exec pactl set-sink-volume @DEFAULT_SINK@ -5%",
            "Lower the volume",
        ),
        (
            "exec wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle",
            "Mute or unmute the microphone",
        ),
        (
            "exec pactl set-sink-mute @DEFAULT_SINK@ toggle",
            "Mute or unmute the sound",
        ),
        (
            "exec brightnessctl --min-value=1 set 5%-",
            "Dim the display",
        ),
        ("exec playerctl play-pause", "Play or pause"),
        ("exec playerctl previous", "Previous track"),
        ("exec playerctl stop", "Stop playing"),
        ("scratchpad show", "Show the scratchpad"),
        ("layout stacking", "Stacked layout"),
        ("exec swaylock -f", "Lock the screen"),
        (
            "exec swaynag -t warning -m 'Exit?' -B 'Yes' 'swaymsg exit'",
            "Exit sway, after asking",
        ),
        ("exec grim -g \"$(slurp)\"", "Take a screenshot of an area"),
        ("resize shrink width 10px", "Make the window narrower"),
    ] {
        assert_eq!(described(command).as_deref(), Some(text), "{command}");
    }
    // A step the words don't tell stays the command.
    assert_eq!(
        described("exec wpctl set-volume @DEFAULT_AUDIO_SINK@ 0.5").as_deref(),
        Some("Run wpctl set-volume @DEFAULT_AUDIO_SINK@ 0.5")
    );
    assert_eq!(
        described("mode \"resize\"").as_deref(),
        Some("Enter the mode resize")
    );
    assert_eq!(described("focus left; kill"), None);
    let category = |command: &str| Category::of(command);
    assert_eq!(category("kill"), Category::Windows);
    assert_eq!(
        category("move container to workspace 3"),
        Category::Workspaces
    );
    assert_eq!(category("workspace back_and_forth"), Category::Workspaces);
    assert_eq!(category("exec foot"), Category::Apps);
    assert_eq!(
        category("exec wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle"),
        Category::Media
    );
    assert_eq!(
        category("exec 'pactl set-sink-mute @DEFAULT_SINK@ toggle'"),
        Category::Media
    );
    assert_eq!(category("exec swaylock -f"), Category::System);
    assert_eq!(category("reload"), Category::System);
    assert_eq!(category("nop"), Category::Other);
}

#[test]
fn commands_split_at_separators_outside_quotes_like_sway() {
    let count = |command: &str| BindCommand::new(command).unwrap().parts().len();
    // Inside either quotes, `;` and `,` are text.
    assert_eq!(count("exec notify-send \"a; b, c\""), 1);
    assert_eq!(count("exec notify-send 'a; b, c'"), 1);
    // A quote of the other kind inside quotes neither opens nor closes them.
    assert_eq!(count("exec notify-send 'say \"hi'; kill"), 2);
    assert_eq!(count("exec notify-send \"it's\"; kill"), 2);
    assert_eq!(count("focus left, kill; fullscreen"), 3);
}

fn config(text: &str) -> Vec<crate::sway_config::Directive> {
    let files = MemoryFiles::new().file("/c/config", text);
    parse(Path::new("/c/config"), &files).directives
}

#[test]
fn the_table_follows_sway_through_a_config() {
    let directives = config(
        "bindsym $mod+x kill\n\
         set $mod Mod4\n\
         bindsym $mod+Return exec foot\n\
         bindsym Super+return exec alacritty\n\
         bindsym $mod+d exec menu\n\
         unbindsym Mod4+d\n\
         unbindsym Mod4+q\n\
         mode \"resize\" {\n\
             bindsym Return mode default\n\
         }\n\
         mode resize bindsym Escape mode default\n\
         mode --pango_markup \"two words\" bindsym Escape mode default\n",
    );
    let table = Table::read(user_lines(&directives, None), None);
    // `$mod` wasn't set yet on the first line, which sway rejects.
    let keys: Vec<(&str, &str)> = table
        .entries
        .iter()
        .map(|entry| {
            (
                entry.bound.line.mode.as_str(),
                entry.bound.line.keys.as_str(),
            )
        })
        .collect();
    assert_eq!(
        keys,
        [
            ("default", "Mod4+Return"),
            ("default", "Super+return"),
            ("default", "Mod4+d"),
            ("resize", "Return"),
            ("resize", "Escape"),
            ("two words", "Escape"),
        ]
    );
    assert_eq!(table.entries[0].fate, Fate::Replaced(1));
    assert_eq!(table.entries[1].replaces, [0]);
    assert!(matches!(table.entries[2].fate, Fate::Removed(_)));
    assert_eq!(table.failed.len(), 1);
    assert_eq!(table.entries[3].fate, Fate::InEffect);
    assert_eq!(table.entries[1].bound.source.line, 4);
}

fn state(dir: &tempfile::TempDir) -> State {
    let paths = Paths::new(
        &dir.path().join("config"),
        &dir.path().join("state"),
        "host",
    )
    .unwrap();
    State::load(Registry::builtin(), paths)
}

fn set_items(state: &mut State, items: &[&str]) {
    state
        .set(
            BINDINGS,
            None,
            Value::List(items.iter().map(|item| (*item).to_owned()).collect()),
            None,
        )
        .unwrap();
}

#[test]
fn items_are_checked_and_written_back() {
    for item in [
        "bindsym $mod+Return exec foot",
        "bindsym --locked --to-code $mod+Shift+e exec \"swaynag -m 'bye'\"",
        "unbindsym Mod4+d",
        "unbindcode --locked 121",
        "bindsym --input-device=1:1:AT_Translated_Set_2_keyboard Mod4+x kill",
        "mode \"resize\" bindsym h resize shrink width 10px",
        "mode \"two words\" unbindsym Escape",
        "mode \"resize\" unbindsym x => mode \"launch\" bindsym f exec firefox",
    ] {
        let parsed = ours::parse(item).unwrap();
        assert_eq!(parsed.text(), item);
        assert_eq!(ours::check_item(item), Ok(()));
    }
    // The mode's name may come without quotes; it is written with them.
    let line = ours::parse_item("mode resize bindsym x kill").unwrap();
    assert_eq!(line.mode, "resize");
    assert_eq!(ours::item_text(&line), "mode \"resize\" bindsym x kill");
    for item in [
        "exec foot",
        "bindsym $mod+Return",
        "bindsym \"$mod+Return\" exec foot",
        "bindsym $mod+Return exec a\\b",
        "mode --pango_markup \"x\" bindsym x kill",
        "mode \"\" bindsym x kill",
        "mode \"$m\" bindsym x kill",
        "mode resize",
        "mode resize mode default",
        "bindsym --input-device=\"a b\" x kill",
        "",
    ] {
        assert!(ours::check_item(item).is_err(), "{item}");
    }
    let registry = Registry::builtin();
    let setting = registry.get(BINDINGS).unwrap();
    assert!(
        setting
            .check(&Value::List(vec![
                "bindsym x kill".to_owned(),
                "nope".to_owned()
            ]))
            .is_err()
    );
}

#[test]
fn the_generated_file_unbinds_safely_then_binds() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = state(&dir);
    set_items(
        &mut state,
        &[
            "bindsym $mod+Return exec \"foot\"",
            "unbindsym --to-code Mod4+d",
            "bindsym $mod+space exec \"echo $HOME\"",
        ],
    );
    state.set(VOLUME, None, Value::Bool(true), None).unwrap();
    state
        .set(MODIFIER, None, Value::Choice("alt".to_owned()), None)
        .unwrap();
    let lines: Vec<String> = ours::file_lines(&state)
        .iter()
        .map(|line| line.command().unwrap().render(Target::Config).unwrap())
        .collect();
    assert_eq!(
        lines,
        [
            "bindsym --to-code --no-warn Mod4+d nop",
            "unbindsym --to-code Mod4+d",
            "bindsym --locked --no-warn XF86AudioRaiseVolume exec \"wpctl set-volume -l 1.0 @DEFAULT_AUDIO_SINK@ 5%+\"",
            "bindsym --locked --no-warn XF86AudioLowerVolume exec \"wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%-\"",
            "bindsym --locked --no-warn XF86AudioMute exec \"wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle\"",
            "bindsym --locked --no-warn XF86AudioMicMute exec \"wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle\"",
            "bindsym Mod1+Return exec \"foot\"",
            "bindsym Mod1+space exec \"echo $$HOME\"",
        ]
    );
    let ipc: Vec<String> = ours::file_lines(&state)
        .iter()
        .map(|line| line.command().unwrap().render(Target::Ipc).unwrap())
        .collect();
    assert_eq!(ipc[6], "bindsym Mod1+Return 'exec \"foot\"'");
    assert_eq!(ipc[0], "bindsym --to-code --no-warn Mod4+d \"nop\"");
}

#[test]
fn the_media_keys_show_an_on_screen_display_with_swayosd() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = state(&dir);
    state.set(VOLUME, None, Value::Bool(true), None).unwrap();
    state
        .set(VOLUME_OSD, None, Value::Bool(true), None)
        .unwrap();
    state.set(PLAYER, None, Value::Bool(true), None).unwrap();
    // The display of the player keys alone binds nothing: their switch is off.
    state
        .set(PLAYER_OSD, None, Value::Bool(false), None)
        .unwrap();
    state
        .set(
            "shortcuts.media.brightness_osd",
            None,
            Value::Bool(true),
            None,
        )
        .unwrap();
    let lines: Vec<String> = ours::file_lines(&state)
        .iter()
        .map(|line| line.command().unwrap().render(Target::Config).unwrap())
        .collect();
    assert_eq!(
        lines,
        [
            "bindsym --locked --no-warn XF86AudioRaiseVolume exec \"swayosd-client --output-volume raise\"",
            "bindsym --locked --no-warn XF86AudioLowerVolume exec \"swayosd-client --output-volume lower\"",
            "bindsym --locked --no-warn XF86AudioMute exec \"swayosd-client --output-volume mute-toggle\"",
            "bindsym --locked --no-warn XF86AudioMicMute exec \"swayosd-client --input-volume mute-toggle\"",
            "bindsym --locked --no-warn XF86AudioPlay exec \"playerctl play-pause\"",
            "bindsym --locked --no-warn XF86AudioPause exec \"playerctl play-pause\"",
            "bindsym --locked --no-warn XF86AudioNext exec \"playerctl next\"",
            "bindsym --locked --no-warn XF86AudioPrev exec \"playerctl previous\"",
            "bindsym --locked --no-warn XF86AudioStop exec \"playerctl stop\"",
        ]
    );
    // Each group binds the same keys either way, so switching the display swaps the commands.
    for group in ours::GROUPS {
        let keys = |osd: bool| -> Vec<String> {
            group
                .lines(osd)
                .iter()
                .map(|line| line.keys.clone())
                .collect()
        };
        assert_eq!(keys(false), keys(true), "{}", group.key);
        assert_eq!(keys(true).len(), group.osd_keys.len(), "{}", group.key);
        assert_eq!(ours::Group::of_osd(group.osd), Some(group));
        let setting = Registry::builtin().get(group.osd).unwrap();
        assert_eq!(
            setting.dependency().map(|dependency| dependency.key),
            Some(group.key)
        );
    }
    // The listing says the keys are the group's, in words with the display.
    let locations = locations();
    let listing = Listing::new(
        &status(USER, &locations),
        &state,
        &locations.path(crate::registry::ConfigFile::Bindings),
        None,
    );
    let raise = listing
        .rows()
        .iter()
        .find(|row| row.line.keys == "XF86AudioRaiseVolume")
        .unwrap();
    assert_eq!(raise.kind, RowKind::Group { key: VOLUME });
    assert_eq!(
        raise.description().map(|text| text.english()).as_deref(),
        Some("Raise the volume, with an on-screen display")
    );
    assert_eq!(raise.category(), Category::Media);
}

/// The arguments a config line gives its handler, as text.
fn config_args(line: &str) -> Vec<String> {
    model::config_command(line.as_bytes())
        .unwrap()
        .iter()
        .map(|arg| String::from_utf8_lossy(arg).into_owned())
        .collect()
}

/// The arguments of each command of an IPC message, as text.
fn ipc_args(message: &str) -> Vec<Vec<String>> {
    model::execute_command(message.as_bytes())
        .unwrap()
        .into_iter()
        .map(|parsed| {
            parsed
                .argv
                .iter()
                .map(|arg| String::from_utf8_lossy(arg).into_owned())
                .collect()
        })
        .collect()
}

/// The command sway keeps for a binding line given its handler's arguments.
fn kept(args: &[String]) -> String {
    let start = crate::sway_config::bindings::keys_index(&args[1..]) + 2;
    args[start..].join(" ")
}

fn command_text() -> impl Strategy<Value = String> {
    proptest::collection::vec(
        prop_oneof![
            Just("exec".to_owned()),
            Just(" ".to_owned()),
            Just("  ".to_owned()),
            Just("\"".to_owned()),
            Just("'".to_owned()),
            Just(";".to_owned()),
            Just(",".to_owned()),
            Just("$".to_owned()),
            Just("$$".to_owned()),
            Just("[".to_owned()),
            Just("]".to_owned()),
            Just("=".to_owned()),
            "[a-z]{1,4}",
            Just("é".to_owned()),
        ],
        1..12,
    )
    .prop_map(|parts| parts.concat())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// Whatever a command is, sway keeps exactly it from the line in the generated file and
    /// from the IPC message.
    #[test]
    fn commands_arrive_unchanged(text in command_text(), locked in any::<bool>()) {
        let Ok(command) = BindCommand::new(&text) else {
            return Ok(());
        };
        let mut binding = line("bindsym Mod4+x nop");
        binding.flags.locked = locked;
        binding.command = Some(command.as_str().to_owned());
        let config = binding.config(Modifiers::SUPER, false).unwrap();
        prop_assert_eq!(kept(&config_args(&config)), command.as_str());
        let ipc = binding.ipc(Modifiers::SUPER, false).unwrap();
        let commands = ipc_args(&ipc);
        prop_assert_eq!(commands.len(), 1);
        prop_assert_eq!(kept(&commands[0]), command.as_str());
    }

    /// A program to run reaches the shell as it was typed.
    #[test]
    fn programs_reach_the_shell_unchanged(text in "[a-z \"'$;,|&]{1,20}") {
        let Ok(command) = Action::Run(text.clone()).command() else {
            return Ok(());
        };
        // When the keys are pressed, sway runs the command like an IPC message. The model
        // refuses to look up variables; every `$` is doubled, so there are none.
        let runs = model::execute_command(command.as_str().as_bytes()).unwrap();
        prop_assert_eq!(runs.len(), 1);
        let argv = &runs[0].argv;
        prop_assert_eq!(argv.len(), 2);
        let line = model::strip_quotes(&argv[1]);
        prop_assert_eq!(String::from_utf8_lossy(&line), text.trim());
    }
}

fn status(text: &str, locations: &Locations) -> IncludeStatus {
    let files = MemoryFiles::new()
        .var("HOME", "/home/me")
        .file("/home/me/.config/sway/config", text);
    IncludeStatus::detect(
        Some(Path::new("/home/me/.config/sway/config")),
        &files,
        locations,
    )
}

fn locations() -> Locations {
    Locations::new(
        Path::new("/home/me/.config/sway/sway-things"),
        Path::new("/home/me/.local/state/sway-things"),
    )
}

const USER: &str = "set $mod Mod4\n\
    bindsym $mod+Return exec foot\n\
    bindsym $mod+d exec menu\n\
    bindsym $mod+Shift+q kill\n\
    bindsym --locked XF86AudioMute exec pactl mute\n\
    bindsym $mod+Shift+q exec other\n\
    include ~/.config/sway/sway-things/*.conf\n\
    bindsym $mod+f fullscreen\n";

#[test]
fn locking_and_notifications_are_described_and_grouped() {
    for (command, text) in [
        ("exec sway-things hook idle lock", "Lock the screen"),
        ("exec loginctl lock-session", "Lock the screen"),
        (
            "exec swaync-client -t -sw",
            "Open or close the notification panel",
        ),
        ("exec swaync-client -d -sw", "Switch Do Not Disturb"),
        (
            "exec makoctl mode -t do-not-disturb",
            "Switch Do Not Disturb",
        ),
        ("exec dunstctl set-paused toggle", "Switch Do Not Disturb"),
        ("exec swaync-client -C -sw", "Clear the notifications"),
        (
            "exec sway-things notifications dnd toggle",
            "Switch Do Not Disturb",
        ),
    ] {
        let described = describe(command).map(|text| text.english());
        assert_eq!(described.as_deref(), Some(text), "{command}");
    }
    for action in [
        Action::Lock,
        Action::NotificationPanel,
        Action::DoNotDisturb,
    ] {
        let command = action.command().unwrap();
        assert_eq!(
            Category::of(command.as_str()),
            Category::System,
            "{action:?}"
        );
    }
}

#[test]
fn the_binding_that_does_an_action_is_found() {
    let dir = tempfile::tempdir().unwrap();
    let locations = locations();
    let status = status(
        "mode \"away\" {\nbindsym l exec swaylock\n}\nbindsym Mod4+y exec swaylock -f\n\
         include ~/.config/sway/sway-things/*.conf\n",
        &locations,
    );
    let mut state = state(&dir);
    let listing = |state: &State| {
        let path = locations.path(crate::registry::ConfigFile::Bindings);
        Listing::new(&status, state, &path, None)
    };
    let keys = |listing: &Listing, action: Action| {
        let index = listing.doing(&action)?;
        Some(listing.rows()[index].line.keys.clone())
    };
    // The user's own lock counts, the one of a mode doesn't.
    let before = listing(&state);
    assert_eq!(keys(&before, Action::Lock).as_deref(), Some("Mod4+y"));
    assert_eq!(keys(&before, Action::NotificationPanel), None);
    // One that is removed is not in effect.
    set_items(
        &mut state,
        &[
            "unbindsym Mod4+y",
            "bindsym $mod+n exec \"swaync-client -t -sw\"",
        ],
    );
    let after = listing(&state);
    assert_eq!(keys(&after, Action::Lock), None);
    assert!(keys(&after, Action::NotificationPanel).is_some());
}

#[test]
fn the_binding_a_new_one_replaces_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = state(&dir);
    set_items(&mut state, &["bindsym $mod+x exec \"firefox\""]);
    let locations = locations();
    let status = status(USER, &locations);
    let path = locations.path(crate::registry::ConfigFile::Bindings);
    let listing = Listing::new(&status, &state, &path, None);
    let replaced = |text: &str, skip: Option<usize>| {
        listing
            .replaced_by(&ours::parse_item(text).unwrap(), None, skip)
            .and_then(|row| row.line.command.clone())
    };
    // One of the user's and one of Sway Things.
    let menu = replaced("bindsym $mod+d exec foot", None);
    assert_eq!(menu.as_deref(), Some("exec menu"));
    assert!(replaced("bindsym $mod+x exec foot", None).is_some());
    // Free keys, the same command, and a line after the include that can't be replaced.
    assert_eq!(replaced("bindsym $mod+z exec foot", None), None);
    assert_eq!(replaced("bindsym $mod+d exec menu", None), None);
    assert_eq!(replaced("bindsym $mod+f exec foot", None), None);
    // The binding being edited isn't replaced by itself.
    let own = listing
        .rows()
        .iter()
        .position(|row| row.line.command.as_deref() == Some("exec menu"));
    assert_eq!(replaced("bindsym $mod+d exec foot", own), None);
}

#[test]
fn the_listing_shows_changes_removals_and_clashes() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = state(&dir);
    set_items(
        &mut state,
        &[
            "unbindsym Mod4+d => bindsym $mod+p exec menu",
            "bindsym $mod+x exec \"firefox\"",
            "bindsym $mod+f floating toggle",
            "unbindsym Mod4+Return",
        ],
    );
    state.set(VOLUME, None, Value::Bool(true), None).unwrap();
    let locations = locations();
    let status = status(USER, &locations);
    assert!(status.is_active());
    let listing = Listing::new(
        &status,
        &state,
        &locations.path(crate::registry::ConfigFile::Bindings),
        None,
    );
    let rows: Vec<(&str, &RowKind, bool)> = listing
        .rows()
        .iter()
        .map(|row| (row.line.keys.as_str(), &row.kind, row.in_effect))
        .collect();
    let original = line("bindsym Mod4+d exec menu");
    assert_eq!(
        rows,
        [
            ("Mod4+Return", &RowKind::Removed { item: 3 }, false),
            ("Mod4+p", &RowKind::Changed { item: 0, original }, true),
            ("Mod4+Shift+q", &RowKind::Hand, false),
            ("XF86AudioMute", &RowKind::Hand, false),
            ("Mod4+Shift+q", &RowKind::Hand, true),
            (
                "XF86AudioRaiseVolume",
                &RowKind::Group { key: VOLUME },
                true
            ),
            (
                "XF86AudioLowerVolume",
                &RowKind::Group { key: VOLUME },
                true
            ),
            ("XF86AudioMute", &RowKind::Group { key: VOLUME }, true),
            ("XF86AudioMicMute", &RowKind::Group { key: VOLUME }, true),
            ("Mod4+x", &RowKind::Added { item: 1 }, true),
            ("Mod4+f", &RowKind::Added { item: 2 }, false),
            ("Mod4+f", &RowKind::Hand, true),
        ]
    );
    let rows = listing.rows();
    // The changed row is the user's line.
    assert_eq!(rows[1].source.line, 3);
    // The later of two lines on the same keys wins, and both say so.
    assert_eq!(rows[2].clashes[0].kind, ClashKind::ReplacedBy);
    assert_eq!(rows[4].clashes[0].kind, ClashKind::Replaces);
    // The media keys replace the user's mute key quietly.
    assert_eq!(rows[7].clashes[0].kind, ClashKind::Replaces);
    assert_eq!(rows[7].clashes[0].source.line, 5);
    // A line after the include wins over ours and can't be changed here.
    assert_eq!(rows[10].clashes[0].kind, ClashKind::ReplacedBy);
    assert!(rows[11].source.after_ours);
    assert!(!rows[11].editable());
    assert!(rows[4].editable());
    // What a new binding of Mod4+x would clash with.
    let new = ours::parse_item("bindsym $mod+x exec foot").unwrap();
    let users = listing.users_of(&new, None, None);
    assert_eq!(users.len(), 1);
    assert_eq!(users[0].kind, RowKind::Added { item: 1 });
}

#[test]
fn keysym_and_keycode_bindings_of_one_key_clash() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir);
    let locations = locations();
    let status = status(
        "bindsym Mod4+a exec one\n\
         bindcode Mod4+38 exec two\n\
         bindsym --locked Mod4+e exec three\n\
         bindsym Mod4+e exec four\n\
         include ~/.config/sway/sway-things/*.conf\n",
        &locations,
    );
    let path = locations.path(crate::registry::ConfigFile::Bindings);
    let listing = Listing::new(&status, &state, &path, Some(&Us));
    let kinds: Vec<Vec<ClashKind>> = listing
        .rows()
        .iter()
        .map(|row| row.clashes.iter().map(|clash| clash.kind).collect())
        .collect();
    assert_eq!(
        kinds,
        [
            vec![ClashKind::Shadowed],
            vec![ClashKind::Shadows],
            vec![ClashKind::LockScreenOnly],
            vec![],
        ]
    );
    let without = Listing::new(&status, &state, &path, None);
    assert!(
        without
            .rows()
            .iter()
            .take(2)
            .all(|row| row.clashes.is_empty())
    );
}

#[test]
fn live_changes_send_only_the_difference() {
    let dir = tempfile::tempdir().unwrap();
    let before = state(&dir);
    let locations = locations();
    let status = status(USER, &locations);
    let directives = &status.config().directives;
    let position = status.position(crate::registry::ConfigFile::Bindings);
    let sent = |from: &State, to: &State| -> Vec<String> {
        live::commands(directives, position, from, to)
            .unwrap()
            .iter()
            .map(|command| command.render(Target::Ipc).unwrap())
            .collect()
    };
    let mut changed = before.clone();
    set_items(
        &mut changed,
        &["unbindsym Mod4+d => bindsym $mod+p exec menu"],
    );
    assert_eq!(
        sent(&before, &changed),
        [
            "bindsym --no-warn Mod4+d \"nop\"",
            "unbindsym Mod4+d",
            "bindsym --no-warn Mod4+p \"exec menu\"",
        ]
    );
    // Undoing it binds the user's line again.
    assert_eq!(
        sent(&changed, &before),
        [
            "bindsym --no-warn Mod4+p \"nop\"",
            "unbindsym Mod4+p",
            "bindsym --no-warn Mod4+d \"exec menu\"",
        ]
    );
    // A new modifier moves the bindings of Sway Things only.
    let mut ours = before.clone();
    set_items(&mut ours, &["bindsym $mod+x kill"]);
    let mut alt = ours.clone();
    alt.set(MODIFIER, None, Value::Choice("alt".to_owned()), None)
        .unwrap();
    assert_eq!(
        sent(&ours, &alt),
        [
            "bindsym --no-warn Mod4+x \"nop\"",
            "unbindsym Mod4+x",
            "bindsym --no-warn Mod1+x \"kill\"",
        ]
    );
    // Nothing changes, nothing is sent; a line after the include still wins.
    assert_eq!(sent(&before, &before), Vec::<String>::new());
    let mut covered = before.clone();
    set_items(&mut covered, &["bindsym $mod+f floating toggle"]);
    assert_eq!(sent(&before, &covered), Vec::<String>::new());
}

#[test]
fn the_identity_ignores_what_sway_ignores() {
    let mut seen = HashMap::new();
    for text in ["bindsym Mod4+e a", "bindsym Super+E b"] {
        let identity = id(text);
        *seen.entry(identity).or_insert(0) += 1;
    }
    assert_eq!(seen.len(), 1);
    assert_eq!(keys::keysym_key("Page_Down"), "next");
    // A hexadecimal name is the keysym itself, a Unicode one above Latin-1 is moved up.
    assert_eq!(keys::keysym_key("0x1008ff13"), "0x1008ff13");
    assert_eq!(keys::keysym_key("0x60"), "grave");
    assert_eq!(keys::keysym_key("U20AC"), "0x10020ac");
    assert_eq!(keys::keysym_key("U0060"), "grave");
    assert!(keys::is_plain("$mod+Shift+e"));
    assert!(!keys::is_plain("$mod+\"e\""));
    assert_eq!(
        keys::with_mod("$mod+Shift+e", Modifiers::ALT),
        "Mod1+Shift+e"
    );
}

#[test]
fn edits_keep_the_users_file_and_can_be_undone() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = state(&dir);
    let locations = locations();
    let status = status(USER, &locations);
    let path = locations.path(crate::registry::ConfigFile::Bindings);
    let listing = |state: &State| Listing::new(&status, state, &path, None);
    let index_of = |listing: &Listing, keys: &str| {
        listing
            .rows()
            .iter()
            .position(|row| row.line.keys == keys && row.in_effect)
            .unwrap()
    };
    // Change the keys of a binding of the user's.
    let now = listing(&state);
    let row = index_of(&now, "Mod4+Return");
    let new = ours::parse_item("bindsym $mod+t exec foot").unwrap();
    let items = edit::change(&now, &ours::items(&state), row, &new, None);
    let change = "unbindsym Mod4+Return => bindsym $mod+t exec foot";
    assert_eq!(items, [change]);
    set_items(&mut state, &[change]);
    let now = listing(&state);
    let changed = now
        .rows()
        .iter()
        .position(|row| matches!(row.kind, RowKind::Changed { .. }))
        .unwrap();
    // Rows show the keys for the main modifier.
    assert_eq!(now.rows()[changed].line.keys, "Mod4+t");
    // Changed back to what the config has, the change goes.
    let original = line("bindsym Mod4+Return exec foot");
    assert_eq!(
        edit::change(&now, &ours::items(&state), changed, &original, None),
        Vec::<String>::new()
    );
    assert!(edit::can_restore(&now.rows()[changed]));
    assert_eq!(
        edit::restore(&now, &ours::items(&state), changed),
        Vec::<String>::new()
    );
    // Removing it keeps the unbind; removing a binding of the user's adds one.
    assert_eq!(
        edit::remove(&now, &ours::items(&state), changed),
        ["unbindsym Mod4+Return"]
    );
    let d = index_of(&now, "Mod4+d");
    assert_eq!(
        edit::remove(&now, &ours::items(&state), d),
        [change, "unbindsym Mod4+d"]
    );
    // A new binding on keys of the user's takes their place: a change of their binding.
    let on_d = ours::parse_item("bindsym $mod+d exec \"wofi\"").unwrap();
    assert_eq!(
        edit::add(&now, &ours::items(&state), &on_d, None),
        [change, "unbindsym Mod4+d => bindsym $mod+d exec \"wofi\""]
    );
    // A new binding on the keys a change binds: the user's binding stays removed.
    let on_t = ours::parse_item("bindsym $mod+t kill").unwrap();
    assert_eq!(
        edit::add(&now, &ours::items(&state), &on_t, None),
        ["unbindsym Mod4+Return", "bindsym $mod+t kill"]
    );
}

#[test]
fn a_row_is_found_again_while_other_changes_are_stored() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = state(&dir);
    let locations = locations();
    let status = status(USER, &locations);
    let path = locations.path(crate::registry::ConfigFile::Bindings);
    let listing = |state: &State| Listing::new(&status, state, &path, None);
    set_items(
        &mut state,
        &[
            "bindsym $mod+F1 exec one",
            "bindsym $mod+F2 exec two",
            "unbindsym Mod4+d",
        ],
    );
    let shown = listing(&state);
    let row = |command: &str| {
        shown
            .rows()
            .iter()
            .find(|row| row.line.command.as_deref() == Some(command))
            .unwrap()
    };
    let (one, two) = (row("exec one"), row("exec two"));
    let removed = shown
        .rows()
        .iter()
        .find(|row| matches!(row.kind, RowKind::Removed { .. }))
        .unwrap();
    // Two quick removals from the same view: the second doesn't meet its neighbor.
    let first = edit::remove(&shown, &ours::items(&state), shown.index_of(one).unwrap());
    set_items(
        &mut state,
        &first.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    let upcoming = listing(&state);
    assert_eq!(upcoming.index_of(one), None);
    let index = upcoming.index_of(two).unwrap();
    assert_eq!(
        edit::remove(&upcoming, &ours::items(&state), index),
        ["unbindsym Mod4+d"]
    );
    let index = upcoming.index_of(removed).unwrap();
    assert_eq!(
        edit::restore(&upcoming, &ours::items(&state), index),
        ["bindsym $mod+F2 exec two"]
    );
}

#[test]
fn a_removal_next_to_an_addition_is_no_change() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = state(&dir);
    // Remove Mod4+d, add Mod4+y, and an unbind whose line is gone from the config.
    set_items(
        &mut state,
        &[
            "unbindsym Mod4+d",
            "bindsym $mod+y kill",
            "unbindsym Mod4+z",
        ],
    );
    let locations = locations();
    let status = status(USER, &locations);
    let path = locations.path(crate::registry::ConfigFile::Bindings);
    let listing = Listing::new(&status, &state, &path, None);
    let kinds: Vec<(&str, &RowKind)> = listing
        .rows()
        .iter()
        .filter(|row| !matches!(row.kind, RowKind::Hand))
        .map(|row| (row.line.keys.as_str(), &row.kind))
        .collect();
    assert_eq!(
        kinds,
        [
            ("Mod4+d", &RowKind::Removed { item: 0 }),
            ("Mod4+y", &RowKind::Added { item: 1 }),
            ("Mod4+z", &RowKind::Removed { item: 2 }),
        ]
    );
    // Restoring the removal touches only its item.
    let d = listing
        .rows()
        .iter()
        .position(|row| row.kind == RowKind::Removed { item: 0 })
        .unwrap();
    assert_eq!(
        edit::restore(&listing, &ours::items(&state), d),
        ["bindsym $mod+y kill", "unbindsym Mod4+z"]
    );
}

#[test]
fn change_items_are_checked() {
    let change =
        "unbindsym --locked XF86AudioMute => bindsym --locked XF86AudioMute exec \"a => b\"";
    let Ok(ours::Item::Change { from, to }) = ours::parse(change) else {
        panic!("{change} isn't a change");
    };
    assert!(from.unbind && !to.unbind);
    assert_eq!(ours::parse(change).unwrap().text(), change);
    // A binding whose command has the separator stays a binding.
    assert!(matches!(
        ours::parse("bindsym Mod4+x exec \"a => b\""),
        Ok(ours::Item::Line(_))
    ));
    assert!(ours::check_item("unbindsym Mod4+x => unbindsym Mod4+y").is_err());
    // A command sway doesn't know is read from the file, but not written or set.
    for typo in [
        "unbindsym Mod4+x => bindsym Mod4+x exce foo",
        "bindsym Mod4+x exce foo",
        "bindsym Mod4+x fokus left",
    ] {
        assert_eq!(ours::check_item(typo), Ok(()), "{typo}");
        assert!(
            matches!(
                ours::parse_strict(typo),
                Err(LineError::Command(CommandError::UnknownCommand(_)))
            ),
            "{typo}"
        );
    }
    let dir = tempfile::tempdir().unwrap();
    let mut state = state(&dir);
    set_items(
        &mut state,
        &["bindsym Mod4+x exce foo", "bindsym Mod4+y kill"],
    );
    let lines = ours::file_lines(&state);
    assert!(lines[0].line.is_err());
    assert!(lines[1].line.is_ok());
    // Commands of SwayFX are known too.
    assert!(ours::parse_strict("bindsym Mod4+b blur enable").is_ok());
}

#[test]
fn toggling_to_code_is_sent_live() {
    let dir = tempfile::tempdir().unwrap();
    let mut plain = state(&dir);
    set_items(&mut plain, &["bindsym $mod+x kill"]);
    let mut to_code = plain.clone();
    set_items(&mut to_code, &["bindsym --to-code $mod+x kill"]);
    let locations = locations();
    let status = status(USER, &locations);
    let directives = &status.config().directives;
    let position = status.position(crate::registry::ConfigFile::Bindings);
    let sent: Vec<String> = live::commands(directives, position, &plain, &to_code)
        .unwrap()
        .iter()
        .map(|command| command.render(Target::Ipc).unwrap())
        .collect();
    assert_eq!(
        sent,
        [
            "bindsym --no-warn Mod4+x \"nop\"",
            "unbindsym Mod4+x",
            "bindsym --to-code --no-warn Mod4+x \"kill\"",
        ]
    );
}

#[test]
fn numeric_and_alias_names_are_the_same_keys() {
    for (a, b) in [
        ("grave", "quoteleft"),
        ("apostrophe", "quoteright"),
        ("grave", "U0060"),
        ("grave", "0x60"),
        ("grave", "u0060"),
        ("apostrophe", "0x0027"),
        ("e", "U0065"),
    ] {
        assert_eq!(keys::keysym_key(a), keys::keysym_key(b), "{a} {b}");
    }
    // The capital letter by number is another keysym than the name, which sway reads as lowercase.
    assert_ne!(keys::keysym_key("0x41"), keys::keysym_key("A"));
    assert_ne!(keys::keysym_key("U20AC"), keys::keysym_key("EuroSign"));
    assert_ne!(keys::keysym_key("Tab"), keys::keysym_key("ISO_Left_Tab"));
}

#[test]
fn only_keys_nobody_types_with_stand_alone() {
    let alone = |keys: &str| keys::leaves_typing(&keys::parse(keys, false, false).unwrap());
    for keys in [
        "Mod4+a",
        "Ctrl+Return",
        "F5",
        "XF86AudioMute",
        "Print",
        "Pause",
        "Menu",
    ] {
        assert!(alone(keys), "{keys}");
    }
    for keys in ["a", "Return", "space", "1", "Tab", "Shift+a", "Mod5+q"] {
        assert!(!alone(keys), "{keys}");
    }
    assert!(alone("Shift+F5"));
}

#[test]
fn bindings_of_modes_are_sent_live_like_config_lines() {
    let dir = tempfile::tempdir().unwrap();
    let before = state(&dir);
    let locations = locations();
    let status = status(USER_MODES, &locations);
    let directives = &status.config().directives;
    let position = status.position(crate::registry::ConfigFile::Bindings);
    let sent = |from: &State, to: &State| -> Vec<String> {
        live::commands(directives, position, from, to)
            .unwrap()
            .iter()
            .map(|command| command.render(Target::Ipc).unwrap())
            .collect()
    };

    // After `mode`, sway keeps the quotes of an IPC message, so the command goes unquoted,
    // read like a config line; one that sway would split at a comma waits for a reload.
    let mut leave = before.clone();
    set_items(
        &mut leave,
        &["mode \"launch\" bindsym Escape mode \"default\""],
    );
    assert_eq!(
        sent(&before, &leave),
        ["mode \"launch\" bindsym --no-warn Escape mode \"default\""]
    );
    let mut variable = before.clone();
    set_items(
        &mut variable,
        &["mode \"launch\" bindsym r exec \"echo $HOME; true\""],
    );
    assert_eq!(
        sent(&before, &variable),
        ["mode \"launch\" bindsym --no-warn r exec \"echo $$HOME; true\""]
    );
    let mut split = before.clone();
    set_items(
        &mut split,
        &["mode \"launch\" bindsym r resize grow width 10px, mode default"],
    );
    assert_eq!(
        live::commands(directives, position, &before, &split),
        Err(LineError::NotLive)
    );
    let lines: Vec<String> = ours::file_lines(&split)
        .iter()
        .map(|line| line.command().unwrap().render(Target::Config).unwrap())
        .collect();
    assert_eq!(
        lines,
        ["mode \"launch\" bindsym r resize grow width 10px, mode default"]
    );
}

const USER_MODES: &str = "set $mod Mod4\n\
    bindsym $mod+r mode resize\n\
    bindsym h focus left\n\
    mode \"resize\" {\n\
        bindsym h resize shrink width 10px\n\
        bindsym Escape mode default\n\
    }\n\
    include ~/.config/sway/sway-things/*.conf\n";

#[test]
fn bindings_of_modes_are_listed_changed_moved_and_sent_live() {
    let dir = tempfile::tempdir().unwrap();
    let before = state(&dir);
    let locations = locations();
    let status = status(USER_MODES, &locations);
    let path = locations.path(crate::registry::ConfigFile::Bindings);
    let listing = |state: &State| Listing::new(&status, state, &path, None);
    let row_of = |listing: &Listing, mode: &str, keys: &str| {
        listing
            .rows()
            .iter()
            .position(|row| row.mode() == mode && row.line.keys == keys && row.in_effect)
            .unwrap()
    };

    // The user's binding of a mode can be changed here, in its mode.
    let now = listing(&before);
    let h = row_of(&now, "resize", "h");
    assert!(now.rows()[h].editable());
    assert_eq!(now.modes(), ["resize"]);
    let wider = ours::parse_item("mode resize bindsym h resize shrink width 20px").unwrap();
    let items = edit::change(&now, &ours::items(&before), h, &wider, None);
    let change =
        "mode \"resize\" unbindsym h => mode \"resize\" bindsym h resize shrink width 20px";
    assert_eq!(items, [change]);

    // The same keys in another mode are another binding: nothing of the user's goes.
    let in_default = ours::parse_item("bindsym Escape exec \"swaylock\"").unwrap();
    assert_eq!(
        edit::add(&now, &[], &in_default, None),
        ["bindsym Escape exec \"swaylock\""]
    );
    assert_eq!(now.users_of(&in_default, None, None).len(), 0);
    assert_eq!(now.users_of(&wider, None, Some(h)).len(), 0);
    assert_eq!(now.users_of(&wider, None, None).len(), 1);

    // The generated file and a running sway get the lines in the mode.
    let mut changed = before.clone();
    set_items(&mut changed, &[change]);
    let lines: Vec<String> = ours::file_lines(&changed)
        .iter()
        .map(|line| line.command().unwrap().render(Target::Config).unwrap())
        .collect();
    assert_eq!(
        lines,
        [
            "mode \"resize\" bindsym --no-warn h nop",
            "mode \"resize\" unbindsym h",
            "mode \"resize\" bindsym h resize shrink width 20px",
        ]
    );
    let directives = &status.config().directives;
    let position = status.position(crate::registry::ConfigFile::Bindings);
    let sent = |from: &State, to: &State| -> Vec<String> {
        live::commands(directives, position, from, to)
            .unwrap()
            .iter()
            .map(|command| command.render(Target::Ipc).unwrap())
            .collect()
    };
    // Only the difference: the same keys bound again with the new command.
    assert_eq!(
        sent(&before, &changed),
        ["mode \"resize\" bindsym --no-warn h resize shrink width 20px"]
    );
    let now = listing(&changed);
    let h = row_of(&now, "resize", "h");
    assert!(matches!(now.rows()[h].kind, RowKind::Changed { .. }));
    assert!(edit::can_restore(&now.rows()[h]));
    // Changed again, the change gets the new command; changed back to exactly what the
    // user's config binds, the change goes.
    let narrower = ours::parse_item("mode resize bindsym h resize shrink width 30px").unwrap();
    assert_eq!(
        edit::change(&now, &ours::items(&changed), h, &narrower, None),
        ["mode \"resize\" unbindsym h => mode \"resize\" bindsym h resize shrink width 30px"]
    );
    let original = ours::parse_item("mode resize bindsym h resize shrink width 10px").unwrap();
    assert_eq!(
        edit::change(&now, &ours::items(&changed), h, &original, None),
        Vec::<String>::new()
    );

    // A binding of Sway Things moves to a mode of its own, which then is listed and sent.
    let mut ours_state = before.clone();
    set_items(&mut ours_state, &["bindsym $mod+x kill"]);
    let now = listing(&ours_state);
    let x = row_of(&now, DEFAULT_MODE, "Mod4+x");
    let moved = ours::parse_item("mode launch bindsym x kill").unwrap();
    let items = edit::change(&now, &ours::items(&ours_state), x, &moved, None);
    assert_eq!(items, ["mode \"launch\" bindsym x kill"]);
    let mut moved_state = before.clone();
    set_items(&mut moved_state, &["mode \"launch\" bindsym x kill"]);
    assert_eq!(listing(&moved_state).modes(), ["resize", "launch"]);
    assert_eq!(
        sent(&ours_state, &moved_state),
        [
            "bindsym --no-warn Mod4+x \"nop\"",
            "unbindsym Mod4+x",
            "mode \"launch\" bindsym --no-warn x kill",
        ]
    );
}

#[test]
fn a_new_mode_is_its_bindings_and_the_keys_that_enter_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = state(&dir);
    let locations = locations();
    let status = status(USER_MODES, &locations);
    let path = locations.path(crate::registry::ConfigFile::Bindings);
    let listing = Listing::new(&status, &state, &path, None);
    let enter = ours::parse_item("bindsym $mod+l nop").unwrap();

    let items = modes::add(
        &listing,
        &[],
        "launch",
        &enter,
        true,
        modes::Start::Nothing,
        None,
    )
    .unwrap();
    assert_eq!(
        items,
        [
            "bindsym $mod+l mode \"launch\"",
            "mode \"launch\" bindsym Return mode \"default\"",
            "mode \"launch\" bindsym Escape mode \"default\"",
        ]
    );
    for item in &items {
        assert_eq!(ours::check_item(item), Ok(()), "{item}");
    }
    // The keys that enter it are bound in the default mode, whatever line they come from.
    for from in ["mode \"resize\" bindsym $mod+l nop", "unbindsym $mod+l"] {
        let enter = ours::parse_item(from).unwrap();
        let items = modes::add(
            &listing,
            &[],
            "launch",
            &enter,
            false,
            modes::Start::Nothing,
            None,
        )
        .unwrap();
        assert_eq!(items, ["bindsym $mod+l mode \"launch\""], "{from}");
    }

    // The resize keys of sway's sample config; keys the user binds are changed, not edited.
    let on_r = ours::parse_item(&format!("bindsym {} nop", modes::RESIZE_KEYS)).unwrap();
    let items = modes::add(
        &listing,
        &[],
        "grow",
        &on_r,
        false,
        modes::Start::Resize,
        None,
    )
    .unwrap();
    assert_eq!(items[0], "unbindsym Mod4+r => bindsym $mod+r mode \"grow\"");
    assert_eq!(items[1], "mode \"grow\" bindsym h resize shrink width 10px");
    assert_eq!(items.len(), 9);
    set_items(
        &mut state,
        &items.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    let now = Listing::new(&status, &state, &path, None);
    assert_eq!(now.modes(), ["resize", "grow"]);
    assert!(
        now.rows()
            .iter()
            .filter(|row| row.mode() == "grow")
            .all(|row| row.in_effect)
    );

    // A name sway's mode can't take, the default mode, a mode there is.
    for name in ["", "--pango_markup", "a\"b", "$mode", "default", "resize"] {
        assert!(
            modes::add(
                &listing,
                &[],
                name,
                &enter,
                true,
                modes::Start::Nothing,
                None
            )
            .is_err(),
            "{name}"
        );
    }
}

#[test]
fn removing_a_mode_removes_its_bindings_and_the_keys_that_enter_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = state(&dir);
    let locations = locations();
    let status = status(USER_MODES, &locations);
    let path = locations.path(crate::registry::ConfigFile::Bindings);

    // The user's mode: its bindings and the keys that enter it get unbinds.
    let listing = Listing::new(&status, &state, &path, None);
    let removal = modes::removal(&listing, "resize");
    assert_eq!((removal.bindings.len(), removal.entries.len()), (2, 1));
    assert!(removal.kept.is_empty() && !removal.is_empty());
    let items = modes::remove(&listing, &[], "resize");
    assert_eq!(
        items,
        [
            "mode \"resize\" unbindsym h",
            "mode \"resize\" unbindsym Escape",
            "unbindsym Mod4+r",
        ]
    );
    set_items(
        &mut state,
        &items.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    let now = Listing::new(&status, &state, &path, None);
    assert!(modes::removal(&now, "resize").is_empty());
    assert!(
        now.rows()
            .iter()
            .filter(|row| row.mode() == "resize")
            .all(|row| matches!(row.kind, RowKind::Removed { .. }))
    );

    // A mode of Sway Things goes with its items; the others stay.
    let enter = ours::parse_item("bindsym $mod+l nop").unwrap();
    let mut items = modes::add(
        &now,
        &items,
        "launch",
        &enter,
        true,
        modes::Start::Nothing,
        None,
    )
    .unwrap();
    items.push("bindsym $mod+x kill".to_owned());
    set_items(
        &mut state,
        &items.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    let with_launch = Listing::new(&status, &state, &path, None);
    let removal = modes::removal(&with_launch, "launch");
    assert_eq!((removal.bindings.len(), removal.entries.len()), (2, 1));
    assert_eq!(
        modes::remove(&with_launch, &items, "launch"),
        [
            "mode \"resize\" unbindsym h",
            "mode \"resize\" unbindsym Escape",
            "unbindsym Mod4+r",
            "bindsym $mod+x kill",
        ]
    );
}

#[test]
fn a_binding_of_a_mode_read_after_the_generated_files_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir);
    let locations = locations();
    let config =
        format!("{USER_MODES}mode \"resize\" {{\n    bindsym l resize grow width 10px\n}}\n");
    let status = status(&config, &locations);
    let path = locations.path(crate::registry::ConfigFile::Bindings);
    let listing = Listing::new(&status, &state, &path, None);
    let removal = modes::removal(&listing, "resize");
    assert_eq!(
        (
            removal.bindings.len(),
            removal.entries.len(),
            removal.kept.len()
        ),
        (2, 1, 1)
    );
    let kept = &listing.rows()[removal.kept[0]];
    assert_eq!(kept.line.keys, "l");
    assert!(
        !modes::remove(&listing, &[], "resize")
            .iter()
            .any(|item| item.contains("unbindsym l"))
    );
}

#[test]
fn the_rows_of_workspaces_stand_by_their_number() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = state(&dir);
    set_items(
        &mut state,
        &[
            "bindsym $mod+3 workspace number 3",
            "bindsym $mod+Shift+2 move container to workspace number 2",
            "bindsym $mod+k kill",
        ],
    );
    let locations = locations();
    let status = status(USER, &locations);
    let path = locations.path(crate::registry::ConfigFile::Bindings);
    let listing = Listing::new(&status, &state, &path, None);
    let order = |command: &str| {
        listing
            .rows()
            .iter()
            .find(|row| row.line.command.as_deref() == Some(command))
            .map(Row::workspace_order)
    };
    assert_eq!(order("workspace number 3"), Some((0, 3)));
    assert_eq!(order("move container to workspace number 2"), Some((1, 2)));
    assert_eq!(order("kill"), Some((2, 0)));
}

/// Stores `changes` in `state`.
fn store(state: &mut State, changes: owned::Changes) {
    for (key, value) in changes {
        match value {
            Some(value) => state.set(key, None, value, None).map(drop).unwrap(),
            None => state.reset(key, None).map(drop).unwrap(),
        }
    }
}

const SAMPLE: &str = "set $mod Mod4\n\
    set $term foot\n\
    set $menu wmenu-run\n\
    bindsym $mod+Return exec $term\n\
    bindsym $mod+d exec $menu\n\
    include ~/.config/sway/sway-things/*.conf\n";

#[test]
fn choosing_a_launcher_takes_over_the_binding_that_opens_it() {
    use crate::apps::launchers::{Binding, LAUNCHER, LAUNCHER_KEYS};
    let dir = tempfile::tempdir().unwrap();
    let mut state = state(&dir);
    let locations = locations();
    let path = locations.path(crate::registry::ConfigFile::Bindings);
    let launcher = Binding::of(LAUNCHER).unwrap();
    let text = |state: &State, key: &str| match state.get(key, None) {
        Some(Value::Text(text)) => text.clone(),
        _ => String::new(),
    };
    let launchers = |listing: &Listing| {
        listing
            .rows()
            .iter()
            .filter(|row| {
                row.in_effect
                    && row
                        .line
                        .command
                        .as_deref()
                        .is_some_and(|c| c.contains("menu"))
                    || row.kind == (RowKind::App { key: LAUNCHER })
            })
            .map(|row| row.line.keys.clone())
            .collect::<Vec<_>>()
    };

    // The config's binding moved to other keys on the page, then a launcher chosen: one binding,
    // on the keys the user gave it.
    let status = status(SAMPLE, &locations);
    set_items(
        &mut state,
        &["unbindsym Mod4+d => bindsym $mod+space exec wmenu-run"],
    );
    let now = Listing::new(&status, &state, &path, None);
    // Without a choice, its keys are those of the binding a choice takes over.
    assert_eq!(
        owned::row_of(&now, LAUNCHER_KEYS).map(|row| row.line.keys.as_str()),
        Some("Mod4+space")
    );
    let changes = owned::choose(&now, &ours::items(&state), launcher, "fuzzel");
    store(&mut state, changes);
    assert_eq!(text(&state, LAUNCHER_KEYS), "$mod+space");
    assert_eq!(ours::items(&state), ["unbindsym Mod4+d"]);
    let now = Listing::new(&status, &state, &path, None);
    assert_eq!(launchers(&now), ["Mod4+space"]);

    // The keys of the launcher are those of its row.
    assert_eq!(
        owned::row_of(&now, LAUNCHER_KEYS).map(|row| &row.kind),
        Some(&RowKind::App { key: LAUNCHER })
    );
    // Another launcher keeps the keys.
    let changes = owned::choose(&now, &ours::items(&state), launcher, "wofi --show drun");
    store(&mut state, changes);
    assert_eq!(text(&state, LAUNCHER_KEYS), "$mod+space");

    // New keys on the page go to the setting; a binding of Sway Things there goes.
    set_items(&mut state, &["unbindsym Mod4+d", "bindsym $mod+p kill"]);
    let now = Listing::new(&status, &state, &path, None);
    let row = now
        .rows()
        .iter()
        .position(|row| row.kind == (RowKind::App { key: LAUNCHER }))
        .unwrap();
    assert!(now.rows()[row].editable());
    let changes = owned::rekey(&now, &ours::items(&state), row, "$mod+p", None);
    assert_eq!(
        changes,
        [
            (LAUNCHER_KEYS, Some(Value::Text("$mod+p".to_owned()))),
            (
                BINDINGS,
                Some(Value::List(vec!["unbindsym Mod4+d".to_owned()]))
            ),
        ]
    );
    store(&mut state, changes);

    // Removing it on the page clears the choice: the config's binding is back on its keys.
    let now = Listing::new(&status, &state, &path, None);
    let row = now
        .rows()
        .iter()
        .position(|row| row.kind == (RowKind::App { key: LAUNCHER }))
        .unwrap();
    let changes = owned::remove(&now, &ours::items(&state), row);
    store(&mut state, changes);
    assert_eq!(text(&state, LAUNCHER), "");
    assert_eq!(ours::items(&state), Vec::<String>::new());
    let now = Listing::new(&status, &state, &path, None);
    assert_eq!(launchers(&now), ["Mod4+d"]);
}

/// A new binding on the launcher's keys, then new keys for the launcher: they go to its setting,
/// and its binding stays the setting's.
#[test]
fn new_keys_for_a_launcher_whose_keys_another_binding_took_go_to_its_setting() {
    use crate::apps::launchers::{Binding, LAUNCHER, LAUNCHER_KEYS};
    let dir = tempfile::tempdir().unwrap();
    let mut state = state(&dir);
    let locations = locations();
    let path = locations.path(crate::registry::ConfigFile::Bindings);
    let status = status(SAMPLE, &locations);
    let now = Listing::new(&status, &state, &path, None);
    let launcher = Binding::of(LAUNCHER).unwrap();
    let changes = owned::choose(&now, &ours::items(&state), launcher, "fuzzel");
    store(&mut state, changes);

    // The launcher is what a new binding on its keys replaces, and its keys are a setting.
    let now = Listing::new(&status, &state, &path, None);
    let new = ours::parse_item("bindsym $mod+d exec foot").unwrap();
    let old = now.replaced_by(&new, None, None).unwrap();
    assert_eq!(owned::keys_setting(&old.kind), Some(LAUNCHER_KEYS));
    let items = edit::add(&now, &ours::items(&state), &new, None);
    set_items(
        &mut state,
        &items.iter().map(String::as_str).collect::<Vec<_>>(),
    );

    // Its row is still there, out of effect, and takes new keys through its setting.
    let now = Listing::new(&status, &state, &path, None);
    let row = now
        .rows()
        .iter()
        .position(|row| owned::keys_setting(&row.kind) == Some(LAUNCHER_KEYS))
        .unwrap();
    assert!(!now.rows()[row].in_effect);
    let changes = owned::rekey(&now, &ours::items(&state), row, "$mod+p", None);
    store(&mut state, changes);
    assert_eq!(
        state.get(LAUNCHER_KEYS, None),
        Some(&Value::Text("$mod+p".to_owned()))
    );
    assert_eq!(ours::items(&state), ["bindsym $mod+d exec foot"]);
    let now = Listing::new(&status, &state, &path, None);
    let in_effect: Vec<_> = now
        .rows()
        .iter()
        .filter(|row| row.in_effect && row.line.keys != "Mod4+Return")
        .map(|row| (row.kind.clone(), row.line.keys.as_str()))
        .collect();
    assert_eq!(
        in_effect,
        [
            (RowKind::App { key: LAUNCHER }, "Mod4+p"),
            (RowKind::Added { item: 0 }, "Mod4+d"),
        ]
    );
}

#[test]
fn a_launcher_takes_the_binding_on_the_default_keys_first_or_the_default_keys() {
    use crate::apps::launchers::{Binding, LAUNCHER_KEYS, TERMINAL, TERMINAL_KEYS};
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir);
    let locations = locations();
    let path = locations.path(crate::registry::ConfigFile::Bindings);
    let terminal = Binding::of(TERMINAL).unwrap();
    let keys_of = |config: &str, binding: Binding| {
        let status = status(config, &locations);
        let now = Listing::new(&status, &state, &path, None);
        owned::choose(&now, &[], binding, "kitty")
            .into_iter()
            .find(|(key, _)| *key == binding.keys_key)
            .and_then(|(_, value)| value)
    };
    let text = |text: &str| Some(Value::Text(text.to_owned()));
    // Two bindings of `$term`: the one on the default keys.
    let two = "set $mod Mod4\nset $term foot\n\
        bindsym $mod+t exec $term\nbindsym $mod+Return exec $term\n\
        include ~/.config/sway/sway-things/*.conf\n";
    assert_eq!(keys_of(two, terminal), text("$mod+Return"));
    // Not on the default keys: the first.
    let moved = "set $mod Mod4\nset $term foot\n\
        bindsym $mod+t exec $term\nbindsym Ctrl+Mod1+t exec $term\n\
        include ~/.config/sway/sway-things/*.conf\n";
    assert_eq!(keys_of(moved, terminal), text("$mod+t"));
    // None, or only after Sway Things' file: the default keys.
    let none = "set $mod Mod4\nbindsym $mod+Return exec foot\n\
        include ~/.config/sway/sway-things/*.conf\nbindsym $mod+y exec $term\n";
    assert_eq!(keys_of(none, terminal), None);
    assert_eq!(TERMINAL_KEYS, terminal.keys_key);
    assert_ne!(LAUNCHER_KEYS, terminal.keys_key);
}

#[test]
fn a_key_of_another_page_is_changed_and_emptied_on_the_page() {
    use crate::capture::{KEY_REGION, SCREENSHOTS};
    let dir = tempfile::tempdir().unwrap();
    let mut state = state(&dir);
    state
        .set(SCREENSHOTS, None, Value::Bool(true), None)
        .unwrap();
    let locations = locations();
    let path = locations.path(crate::registry::ConfigFile::Bindings);
    let status = status(USER, &locations);
    let now = Listing::new(&status, &state, &path, None);
    let row = now
        .rows()
        .iter()
        .position(|row| row.kind == (RowKind::Feature { key: KEY_REGION }))
        .unwrap();
    assert!(now.rows()[row].editable());
    assert_eq!(
        owned::rekey(&now, &[], row, "$mod+Print", None),
        [(KEY_REGION, Some(Value::Text("$mod+Print".to_owned())))]
    );
    assert_eq!(
        owned::remove(&now, &[], row),
        [(KEY_REGION, Some(Value::Text(String::new())))]
    );
    assert_eq!(
        owned::stored_keys(&line("bindsym Mod4+Shift+x nop"), Modifiers::SUPER),
        "$mod+Shift+x"
    );
}

#[test]
fn the_keys_of_a_named_workspace_are_changed_on_its_page_only() {
    use crate::registry::workspaces::NAME;
    let dir = tempfile::tempdir().unwrap();
    let mut state = state(&dir);
    state
        .set(NAME, Some("1"), Value::Text("web".to_owned()), None)
        .unwrap();
    let locations = locations();
    let path = locations.path(crate::registry::ConfigFile::Bindings);
    let status = status(USER, &locations);
    let now = Listing::new(&status, &state, &path, None);
    let rows: Vec<usize> = now
        .rows()
        .iter()
        .enumerate()
        .filter(|(_, row)| row.kind == (RowKind::Fixed { key: NAME }))
        .map(|(index, _)| index)
        .collect();
    assert_eq!(rows.len(), 2);
    for row in rows {
        assert!(!now.rows()[row].editable());
        assert_eq!(owned::keys_setting(&now.rows()[row].kind), None);
        assert_eq!(owned::rekey(&now, &[], row, "$mod+F1", None), []);
        assert_eq!(owned::remove(&now, &[], row), []);
        assert_eq!(edit::remove(&now, &[], row), Vec::<String>::new());
    }
}

#[test]
fn the_workspace_keys_replace_the_users_and_give_way_to_those_after_ours() {
    use crate::outputs::keys::{DISPLAY_KEYS, MORE_KEYS};
    let dir = tempfile::tempdir().unwrap();
    let mut state = state(&dir);
    for key in [MORE_KEYS, DISPLAY_KEYS] {
        state.set(key, None, Value::Bool(true), None).unwrap();
    }
    let locations = locations();
    let path = locations.path(crate::registry::ConfigFile::Bindings);
    let user = "set $mod Mod4\n\
        bindsym $mod+Ctrl+1 exec foot\n\
        include ~/.config/sway/sway-things/*.conf\n\
        bindsym $mod+Ctrl+Shift+Left exec menu\n";
    let now = Listing::new(&status(user, &locations), &state, &path, None);
    let fixed = |key: &'static str| {
        now.rows()
            .iter()
            .filter(move |row| row.kind == (RowKind::Fixed { key }))
    };
    assert_eq!(fixed(MORE_KEYS).count(), 20);
    assert_eq!(fixed(DISPLAY_KEYS).count(), 8);
    assert!(
        fixed(MORE_KEYS)
            .chain(fixed(DISPLAY_KEYS))
            .all(|row| !row.editable())
    );
    let first = fixed(MORE_KEYS).next().unwrap();
    assert!(first.in_effect);
    assert_eq!(first.clashes[0].kind, ClashKind::Replaces);
    assert_eq!(first.clashes[0].source.line, 2);
    let left = fixed(DISPLAY_KEYS).next().unwrap();
    assert!(!left.in_effect);
    assert_eq!(left.clashes[0].kind, ClashKind::ReplacedBy);
    assert_eq!(
        left.description().map(|text| text.english()).as_deref(),
        Some("Move the workspace to the display on the left")
    );
}

#[test]
fn a_new_binding_clashes_with_a_keycode_only_on_the_same_key() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir);
    let locations = locations();
    let status = status(
        "bindcode Mod4+38 exec one\nbindsym Mod4+Return exec two\n\
         include ~/.config/sway/sway-things/*.conf\n",
        &locations,
    );
    let path = locations.path(crate::registry::ConfigFile::Bindings);
    let listing = Listing::new(&status, &state, &path, Some(&Us));
    let users = |item: &str| -> Vec<String> {
        listing
            .users_of(&ours::parse_item(item).unwrap(), Some(&Us), None)
            .iter()
            .map(|row| row.line.keys.clone())
            .collect()
    };
    assert_eq!(users("bindsym Mod4+a exec foot"), ["Mod4+38"]);
    assert_eq!(users("bindsym Mod4+e exec foot"), Vec::<String>::new());
    assert_eq!(users("bindsym Mod4+Return exec foot"), ["Mod4+Return"]);
}

#[test]
fn only_the_binding_that_enters_a_mode_goes_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir);
    let locations = locations();
    let status = status(
        "bindsym Mod4+r mode \"resize\"\nbindsym Mod4+o mode \"other\"\n\
         bindsym Mod4+k kill resize\n\
         mode \"resize\" bindsym Escape mode default\n\
         mode \"other\" bindsym Escape mode default\n\
         include ~/.config/sway/sway-things/*.conf\n",
        &locations,
    );
    let path = locations.path(crate::registry::ConfigFile::Bindings);
    let listing = Listing::new(&status, &state, &path, None);
    let removal = modes::removal(&listing, "resize");
    let keys: Vec<&str> = removal
        .entries
        .iter()
        .map(|index| listing.rows()[*index].line.keys.as_str())
        .collect();
    assert_eq!(keys, ["Mod4+r"]);
}

#[test]
fn only_a_binding_of_the_users_changed_here_can_be_restored() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = state(&dir);
    set_items(
        &mut state,
        &[
            "unbindsym Mod4+d => bindsym $mod+p exec menu",
            "bindsym $mod+x exec foot",
        ],
    );
    let locations = locations();
    let status = status(USER, &locations);
    let path = locations.path(crate::registry::ConfigFile::Bindings);
    let listing = Listing::new(&status, &state, &path, None);
    for row in listing.rows() {
        let changed = matches!(row.kind, RowKind::Changed { .. } | RowKind::Removed { .. });
        assert_eq!(edit::can_restore(row), changed, "{row:?}");
    }
    assert!(listing.rows().iter().any(edit::can_restore));
}

#[test]
fn a_block_of_a_mode_with_markup_has_its_name() {
    let files = MemoryFiles::new().file(
        "/config",
        "mode --pango_markup \"resize\" {\n    bindsym h resize shrink width 10px\n}\n",
    );
    let config = parse(Path::new("/config"), &files);
    let parts: Vec<_> = config.directives.iter().filter_map(binding_parts).collect();
    assert_eq!(parts.len(), 1);
    assert_eq!((parts[0].0.as_str(), parts[0].1), ("resize", "bindsym"));
}

#[test]
fn other_commands_of_pactl_arent_described_as_mute() {
    let described = |command: &str| describe(command).map(|text| text.english());
    assert_eq!(
        described("exec pactl set-sink-mute @DEFAULT_SINK@ toggle").as_deref(),
        Some("Mute or unmute the sound")
    );
    assert_ne!(
        described("exec pactl set-default-sink headphones").as_deref(),
        Some("Mute or unmute the sound")
    );
}
