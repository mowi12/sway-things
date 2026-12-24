// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The text of a file or a command to read, with a button that copies it, and with its parts told apart by
//! color: [`parts`] finds them, for the few kinds of files the app writes and shows.

use std::ops::Range;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};
use sway_things_core::theme::{Rgb, text_on};

use crate::copy_button::{self, copy_button};

/// What a text is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Language {
    /// Nothing to tell apart, such as what a program says.
    #[default]
    Plain,
    /// A config of sway.
    Sway,
    /// JSON, also with comments, as Waybar reads it.
    Json,
    /// CSS.
    Css,
    /// A command for a terminal. A faint `$` before it says so, and it wraps if it is long.
    Command,
}

/// How thick the edge of the frame is, as in the CSS.
const BORDER: i32 = 1;

/// The room for the sign before a command, in pixels.
const PROMPT: i32 = 18;

/// What a part of a text is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// What the program leaves out.
    Comment,
    /// The name of a command, a key or a property.
    Name,
    /// Text in quotes.
    Text,
    /// A number, or a word such as `true`.
    Number,
    /// A variable, such as `$mod`.
    Variable,
    /// A color, such as `#2f74d0`.
    Color,
}

impl Kind {
    /// Those with a color of the look. A color code has its own.
    const ALL: [Self; 5] = [
        Self::Comment,
        Self::Name,
        Self::Text,
        Self::Number,
        Self::Variable,
    ];

    fn class(self) -> &'static str {
        match self {
            Self::Comment => "st-code-comment",
            Self::Name => "st-code-name",
            Self::Text => "st-code-text",
            Self::Number => "st-code-number",
            Self::Variable => "st-code-variable",
            Self::Color => "st-code-color",
        }
    }
}

/// The parts of `text` to tell apart, by their bytes, in their order. What is in none is as usual.
fn parts(text: &str, language: Language) -> Vec<(Range<usize>, Kind)> {
    let mut parts = Vec::new();
    if language == Language::Plain {
        return parts;
    }
    let mut place = 0;
    // Whether only white space came before on this line, and how many braces are open.
    let mut is_first = true;
    let mut depth = 0_usize;
    while let Some(sign) = text.get(place..).and_then(|rest| rest.chars().next()) {
        let rest = text.get(place..).unwrap_or_default();
        let (long, kind) = part(text, place, language, is_first, depth);
        // Always on, and never into the middle of a character.
        let long = long.max(sign.len_utf8()).min(rest.len());
        if let Some(kind) = kind {
            parts.push((place..place + long, kind));
        }
        match sign {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        is_first = sign == '\n' || (is_first && sign.is_whitespace());
        if language == Language::Css && matches!(sign, '{' | ';' | '}') {
            is_first = true;
        }
        if language == Language::Command {
            let word = rest.get(..long).unwrap_or_default();
            // After these comes the name of a program too.
            is_first |= matches!(word, "sudo" | "|" | ";" | "&");
        }
        place += long;
    }
    parts
}

/// How long the part at `place` is, and what it is.
fn part(
    text: &str,
    place: usize,
    language: Language,
    is_first: bool,
    depth: usize,
) -> (usize, Option<Kind>) {
    let rest = text.get(place..).unwrap_or_default();
    let line = rest.split('\n').next().unwrap_or_default();
    let until = |end: &str, from: usize| {
        let found = rest.get(from..).and_then(|rest| rest.find(end));
        found.map_or(rest.len(), |found| from + found + end.len())
    };
    let is_word = |sign: char| sign.is_alphanumeric() || matches!(sign, '_' | '-');
    let word = if language == Language::Command {
        rest.find(|sign: char| sign.is_whitespace() || "\"'$|;&".contains(sign))
            .unwrap_or(rest.len())
    } else {
        rest.find(|sign| !is_word(sign)).unwrap_or(rest.len())
    };
    let sign = rest.chars().next().unwrap_or_default();
    match (language, sign) {
        (Language::Sway, '#') if is_first => (line.len(), Some(Kind::Comment)),
        (Language::Json, '/') if rest.starts_with("//") => (line.len(), Some(Kind::Comment)),
        (Language::Json | Language::Css, '/') if rest.starts_with("/*") => {
            (until("*/", 2), Some(Kind::Comment))
        }
        (Language::Sway | Language::Css, '#') => {
            let digits = rest.get(1..).unwrap_or_default();
            let long = digits
                .find(|sign: char| !is_word(sign))
                .unwrap_or(digits.len());
            let digits = digits.get(..long).unwrap_or_default();
            let sizes: &[usize] = if language == Language::Sway {
                &[6, 8]
            } else {
                &[3, 4, 6, 8]
            };
            // Outside of braces it is a name in CSS.
            let is_color = sizes.contains(&long)
                && digits.bytes().all(|byte| byte.is_ascii_hexdigit())
                && (language == Language::Sway || depth > 0);
            (long + 1, is_color.then_some(Kind::Color))
        }
        (_, '"') | (Language::Sway | Language::Css | Language::Command, '\'') => {
            let long = quoted(line, sign);
            let after = line.get(long..).unwrap_or_default().trim_start();
            let is_key = language == Language::Json && after.starts_with(':');
            let kind = if is_key { Kind::Name } else { Kind::Text };
            (long, Some(kind))
        }
        (Language::Sway | Language::Command, '$') => {
            let name = rest.get(1..).unwrap_or_default();
            let long = name.find(|sign| !is_word(sign)).unwrap_or(name.len());
            (long + 1, (long > 0).then_some(Kind::Variable))
        }
        (Language::Css, '@') => {
            let name = rest.get(1..).unwrap_or_default();
            let long = name.find(|sign| !is_word(sign)).unwrap_or(name.len());
            let kind = if is_first { Kind::Name } else { Kind::Variable };
            (long + 1, (long > 0).then_some(kind))
        }
        _ if word > 0 => {
            let name = rest.get(..word).unwrap_or_default();
            let is_number = name
                .trim_start_matches('-')
                .starts_with(|sign: char| sign.is_ascii_digit());
            let kind = match language {
                Language::Sway | Language::Command if is_first => Some(Kind::Name),
                Language::Command => None,
                Language::Css if is_first && depth > 0 => {
                    let after = rest.get(word..).unwrap_or_default().trim_start();
                    after.starts_with(':').then_some(Kind::Name)
                }
                Language::Json if matches!(name, "true" | "false" | "null") => Some(Kind::Number),
                // A selector such as `.a1` is no number.
                Language::Css if depth == 0 => None,
                _ => is_number.then_some(Kind::Number),
            };
            // With what is behind the point.
            let long = if kind == Some(Kind::Number) {
                let more = |sign: char| sign == '.' || sign == '%' || is_word(sign);
                rest.find(|sign| !more(sign)).unwrap_or(rest.len())
            } else {
                word
            };
            (long, kind)
        }
        _ => (sign.len_utf8(), None),
    }
}

/// How long the text in quotes at the start of `line` is, with both of them. It ends with the line
/// at the latest.
fn quoted(line: &str, quote: char) -> usize {
    let mut is_escaped = false;
    for (place, sign) in line.char_indices().skip(1) {
        if is_escaped {
            is_escaped = false;
        } else if sign == '\\' {
            is_escaped = true;
        } else if sign == quote {
            return place + sign.len_utf8();
        }
    }
    line.len()
}

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use super::{BORDER, Kind, Language};

    pub struct Parts {
        /// Around the frame, for what lies on its edge.
        pub whole: gtk::Overlay,
        pub frame: gtk::Box,
        /// Around the text, for what lies in its corner.
        pub inside: gtk::Overlay,
        pub copy: gtk::Button,
        pub scroller: gtk::ScrolledWindow,
    }

    #[derive(Default)]
    pub struct Code {
        pub parts: OnceCell<Parts>,
        pub view: OnceCell<gtk::TextView>,
        pub language: Cell<Language>,
        /// Their colors are those of the kinds.
        pub colors: OnceCell<Vec<(Kind, gtk::Box, gtk::TextTag)>>,
        /// The tags of the color codes in the text.
        pub shown: RefCell<Vec<gtk::TextTag>>,
        /// Whether long lines break.
        pub wraps: Cell<bool>,
        waits: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Code {
        const NAME: &'static str = "StCode";
        type Type = super::Code;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-code");
        }
    }

    impl ObjectImpl for Code {
        fn dispose(&self) {
            for (_, color, _) in self.colors.get().into_iter().flatten() {
                color.unparent();
            }
            if let Some(parts) = self.parts.get() {
                parts.whole.unparent();
            }
        }
    }

    impl WidgetImpl for Code {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            if self.wraps.get() {
                gtk::SizeRequestMode::HeightForWidth
            } else {
                gtk::SizeRequestMode::ConstantSize
            }
        }

        fn measure(&self, orientation: gtk::Orientation, width: i32) -> (i32, i32, i32, i32) {
            let (Some(parts), Some(view)) = (self.parts.get(), self.view.get()) else {
                return (0, 0, -1, -1);
            };
            if !self.wraps.get() {
                return parts.whole.measure(orientation, width);
            }
            // GTK's text view doesn't know how high its text is before it was that wide once.
            let buffer = view.buffer();
            let (start, end) = buffer.bounds();
            let layout = view.create_pango_layout(Some(&buffer.text(&start, &end, true)));
            let beside = view.left_margin() + view.right_margin() + 2 * BORDER;
            let (least, wide, ..) = parts.whole.measure(gtk::Orientation::Horizontal, -1);
            if orientation == gtk::Orientation::Horizontal {
                return (least, wide.max(layout.pixel_size().0 + beside), -1, -1);
            }
            if width >= 0 {
                layout.set_wrap(gtk::pango::WrapMode::WordChar);
                layout.set_width((width - beside).max(1).saturating_mul(gtk::pango::SCALE));
            }
            let above = view.top_margin() + view.bottom_margin() + 2 * BORDER;
            let high = layout.pixel_size().1 + above + parts.frame.margin_top();
            let (button, ..) = parts.copy.measure(gtk::Orientation::Vertical, -1);
            let high = high.max(button + 2 * BORDER);
            (high, high, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            if let Some(parts) = self.parts.get() {
                parts.whole.allocate(width, height, baseline, None);
            }
            for (_, color, _) in self.colors.get().into_iter().flatten() {
                color.allocate(0, 0, -1, None);
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            self.parent_snapshot(snapshot);
            // It is drawn again when the colors change, but a text can't change meanwhile.
            let is_old = self
                .colors
                .get()
                .into_iter()
                .flatten()
                .any(|(_, color, tag)| tag.foreground_rgba().as_ref() != Some(&color.color()));
            if !is_old || self.waits.replace(true) {
                return;
            }
            glib::idle_add_local_once(glib::clone!(
                #[weak(rename_to = code)]
                self.obj(),
                move || {
                    code.imp().waits.set(false);
                    code.imp().take_colors();
                }
            ));
        }
    }

    impl Code {
        fn take_colors(&self) {
            for (_, color, tag) in self.colors.get().into_iter().flatten() {
                tag.set_foreground_rgba(Some(&color.color()));
            }
        }
    }
}

glib::wrapper! {
    /// The text in its frame. In CSS it is `st-code`.
    pub struct Code(ObjectSubclass<imp::Code>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Code {
    /// `text`, which `name` names for screen readers, with a button to copy all of it.
    pub fn new(name: &str, text: &str, language: Language, copy: copy_button::Names) -> Self {
        let code: Self = glib::Object::new();
        let imp = code.imp();
        imp.language.set(language);
        let view = gtk::TextView::builder()
            .editable(false)
            .cursor_visible(false)
            .monospace(true)
            .left_margin(14)
            // Room for the button.
            .right_margin(52)
            .top_margin(12)
            .bottom_margin(12)
            .build();
        view.update_property(&[gtk::accessible::Property::Label(name)]);
        let buffer = view.buffer();
        let colors = Kind::ALL
            .map(|kind| {
                let color = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                color.add_css_class(kind.class());
                color.set_can_target(false);
                color.set_halign(gtk::Align::Start);
                color.set_valign(gtk::Align::Start);
                color.set_parent(&code);
                let tag = gtk::TextTag::new(None);
                buffer.tag_table().add(&tag);
                (kind, color, tag)
            })
            .into();
        imp.colors.get_or_init(|| colors);
        let scroller = gtk::ScrolledWindow::builder()
            .child(&view)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .build();
        let button = copy_button(
            copy,
            glib::clone!(
                #[weak]
                code,
                move |button| button.clipboard().set_text(&code.text())
            ),
        );
        button.set_halign(gtk::Align::End);
        button.set_valign(gtk::Align::Start);
        let inside = gtk::Overlay::builder().child(&scroller).build();
        inside.add_overlay(&button);
        // The frame has the height of the text, which the view may not know yet.
        inside.set_vexpand(true);
        code.set_vexpand(false);
        let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
        frame.add_css_class("st-code-frame");
        frame.set_overflow(gtk::Overflow::Hidden);
        frame.append(&inside);
        let whole = gtk::Overlay::builder().child(&frame).build();
        whole.set_parent(&code);
        let parts_of = imp.parts.get_or_init(|| imp::Parts {
            whole,
            frame,
            inside,
            copy: button,
            scroller: scroller.clone(),
        });
        // Files and commands are written from left to right in every language.
        for part in [
            parts_of.whole.upcast_ref::<gtk::Widget>(),
            parts_of.inside.upcast_ref(),
            view.upcast_ref(),
        ] {
            part.set_direction(gtk::TextDirection::Ltr);
        }
        if language == Language::Command {
            imp.wraps.set(true);
            wrap(&scroller, &view);
            let prompt = gtk::Label::builder()
                .label("$")
                .halign(gtk::Align::Start)
                .valign(gtk::Align::Start)
                .margin_start(view.left_margin())
                .margin_top(view.top_margin())
                .can_target(false)
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build();
            prompt.add_css_class("st-code-prompt");
            view.set_left_margin(view.left_margin() + PROMPT);
            parts_of.inside.add_overlay(&prompt);
        }
        imp.view.get_or_init(|| view);
        code.set_text(text);
        code
    }

    /// Shows `title`, such as where the file is, on the edge of the frame. To be called once.
    pub fn set_title(&self, title: &str) {
        let Some(parts) = self.imp().parts.get() else {
            return;
        };
        let label = gtk::Label::builder()
            .label(title)
            // The name of a file is at the end of its path.
            .ellipsize(gtk::pango::EllipsizeMode::Start)
            .xalign(0.0)
            .build();
        label.add_css_class("st-code-title");
        label.set_can_target(false);
        label.set_halign(gtk::Align::Start);
        label.set_valign(gtk::Align::Start);
        label.set_margin_start(12);
        let (_, high, _, _) = label.measure(gtk::Orientation::Vertical, -1);
        parts.frame.set_margin_top(high / 2);
        parts.whole.add_overlay(&label);
    }

    /// Breaks long lines instead of scrolling to their end: for a line or two among other text.
    pub fn set_wraps(&self) {
        if let (Some(parts), Some(view)) = (self.imp().parts.get(), self.imp().view.get()) {
            self.imp().wraps.set(true);
            wrap(&parts.scroller, view);
            self.queue_resize();
        }
    }

    /// Takes the height it gets and scrolls in it: for a whole file in a window.
    pub fn set_fills(&self) {
        if let Some(parts) = self.imp().parts.get() {
            parts
                .scroller
                .set_vscrollbar_policy(gtk::PolicyType::Automatic);
            self.set_vexpand(true);
        }
    }

    /// The button that copies the text.
    pub fn copy_button(&self) -> Option<gtk::Button> {
        Some(self.imp().parts.get()?.copy.clone())
    }

    /// The whole text.
    pub fn text(&self) -> String {
        let Some(view) = self.imp().view.get() else {
            return String::new();
        };
        let buffer = view.buffer();
        let (start, end) = buffer.bounds();
        buffer.text(&start, &end, true).to_string()
    }

    /// Shows another text of the same language.
    pub fn set_text(&self, text: &str) {
        let imp = self.imp();
        let (Some(view), Some(colors)) = (imp.view.get(), imp.colors.get()) else {
            return;
        };
        let buffer = view.buffer();
        buffer.set_text(text);
        self.queue_resize();
        for tag in imp.shown.take() {
            buffer.tag_table().remove(&tag);
        }
        // GTK counts characters.
        let (mut bytes, mut chars) = (0, 0_i32);
        let mut count = |to: usize| {
            let passed = text.get(bytes..to).map_or(0, |part| part.chars().count());
            bytes = to;
            chars += i32::try_from(passed).unwrap_or_default();
            chars
        };
        for (range, kind) in parts(text, imp.language.get()) {
            let (start, end) = (count(range.start), count(range.end));
            let (start, end) = (buffer.iter_at_offset(start), buffer.iter_at_offset(end));
            if let Some((_, _, tag)) = colors.iter().find(|(of, _, _)| *of == kind) {
                buffer.apply_tag(tag, &start, &end);
            } else if let Some(color) = text.get(range).and_then(|code| code.parse().ok()) {
                let tag = shows(&color);
                buffer.tag_table().add(&tag);
                buffer.apply_tag(&tag, &start, &end);
                imp.shown.borrow_mut().push(tag);
            }
        }
    }
}

/// Breaks long lines of `view` instead of scrolling to their end.
fn wrap(scroller: &gtk::ScrolledWindow, view: &gtk::TextView) {
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    view.set_wrap_mode(gtk::WrapMode::WordChar);
}

/// The code of a color lies on that color.
fn shows(color: &gdk::RGBA) -> gtk::TextTag {
    let on = Rgb {
        r: color.red().into(),
        g: color.green().into(),
        b: color.blue().into(),
    };
    let text = if text_on(on).luminance() > 0.5 {
        gdk::RGBA::WHITE
    } else {
        gdk::RGBA::BLACK
    };
    gtk::TextTag::builder()
        .background_rgba(&color.with_alpha(1.0))
        .foreground_rgba(&text)
        .build()
}

#[cfg(test)]
mod tests {
    use super::{Kind, Language, parts};

    fn found(text: &str, language: Language) -> Vec<(&str, Kind)> {
        parts(text, language)
            .into_iter()
            .filter_map(|(range, kind)| Some((text.get(range)?, kind)))
            .collect()
    }

    #[test]
    fn a_config_of_sway() {
        let text = "# Colors\nset $mod Mod4\n  gaps inner 8\nclient.focused #2f74d0 $x \"a \\\" b\"\nbindsym $mod+1 workspace 1 # no";
        assert_eq!(
            found(text, Language::Sway),
            [
                ("# Colors", Kind::Comment),
                ("set", Kind::Name),
                ("$mod", Kind::Variable),
                ("gaps", Kind::Name),
                ("8", Kind::Number),
                ("client", Kind::Name),
                ("#2f74d0", Kind::Color),
                ("$x", Kind::Variable),
                ("\"a \\\" b\"", Kind::Text),
                ("bindsym", Kind::Name),
                ("$mod", Kind::Variable),
                ("1", Kind::Number),
                ("1", Kind::Number),
            ]
        );
    }

    #[test]
    fn json_with_comments() {
        let text =
            "{ // top\n \"height\": 30, \"on\": true, \"at\": [\"a:b\", -1.5] /* two\nlines */ }";
        assert_eq!(
            found(text, Language::Json),
            [
                ("// top", Kind::Comment),
                ("\"height\"", Kind::Name),
                ("30", Kind::Number),
                ("\"on\"", Kind::Name),
                ("true", Kind::Number),
                ("\"at\"", Kind::Name),
                ("\"a:b\"", Kind::Text),
                ("-1.5", Kind::Number),
                ("/* two\nlines */", Kind::Comment),
            ]
        );
    }

    #[test]
    fn css() {
        let text = "@define-color x #fff;\n#clock:hover { color: @x; border: 1.5px solid #2f74d0; font: 'A'; } .a1 {}";
        assert_eq!(
            found(text, Language::Css),
            [
                ("@define-color", Kind::Name),
                ("color", Kind::Name),
                ("@x", Kind::Variable),
                ("border", Kind::Name),
                ("1.5px", Kind::Number),
                ("#2f74d0", Kind::Color),
                ("font", Kind::Name),
                ("'A'", Kind::Text),
            ]
        );
    }

    #[test]
    fn a_command() {
        let text = "sudo zypper install wlsunset-2 && echo \"a b\" $HOME | wc -l";
        assert_eq!(
            found(text, Language::Command),
            [
                ("sudo", Kind::Name),
                ("zypper", Kind::Name),
                ("echo", Kind::Name),
                ("\"a b\"", Kind::Text),
                ("$HOME", Kind::Variable),
                ("wc", Kind::Name),
            ]
        );
    }

    #[test]
    fn any_text_is_read_to_its_end() {
        for text in [
            "",
            "\"",
            "'",
            "\"ä\\",
            "/*",
            "#",
            "$",
            "@",
            "ünï €# {",
            "}}}",
            "\n\n#",
            "-",
            "1.",
            "/* ü",
            "\"\\\n\"",
        ] {
            for language in [
                Language::Plain,
                Language::Sway,
                Language::Json,
                Language::Css,
                Language::Command,
            ] {
                let mut end = 0;
                for (range, _) in parts(text, language) {
                    assert!(
                        range.start >= end && text.get(range.clone()).is_some(),
                        "{text:?}"
                    );
                    end = range.end;
                }
                assert!(end <= text.len());
            }
        }
        assert_eq!(parts("set $a 1", Language::Plain), []);
    }
}
