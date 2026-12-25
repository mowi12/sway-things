// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A short note with _Undo_ over the bottom of the page: an item of the bar was removed, a preset
//! was applied, the page was reset. It stays ten seconds, is announced to screen readers, and
//! _Undo_ or Ctrl+Z takes the change back.
//!
//! A page has one place for it ([`NotePlace`]), so a new note replaces the one before. While a
//! risky change waits there is no note, and what would show one is greyed out
//! ([`not_while_risky`]): only one thing at a time offers to undo something.

use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use sway_things_ui::message::Kind;

use crate::i18n::{msg, tr};
use crate::model::Model;

/// How long a note stays.
const SHOWN: Duration = Duration::from_secs(10);

/// What takes a change back.
type Undo = Rc<dyn Fn()>;

mod imp {
    use std::cell::RefCell;

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use sway_things_ui::Message;
    use sway_things_ui::message::{Kind, Placement};

    use crate::i18n::{msg, tr};

    pub struct NotePlace {
        pub message: Message,
        pub undo: RefCell<Option<super::Undo>>,
        pub timer: RefCell<Option<glib::SourceId>>,
    }

    impl Default for NotePlace {
        fn default() -> Self {
            Self {
                message: Message::new(Kind::Plain, Placement::Note, ""),
                undo: RefCell::default(),
                timer: RefCell::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for NotePlace {
        const NAME: &'static str = "StNotePlace";
        type Type = super::NotePlace;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for NotePlace {
        fn constructed(&self) {
            self.parent_constructed();
            let place = self.obj();
            let button = gtk::Button::with_label(tr(msg!("Undo")));
            button.connect_clicked(glib::clone!(
                #[weak]
                place,
                move |_| {
                    place.undo();
                }
            ));
            self.message.add_button(&button);
            self.message.set_closable(tr(msg!("Dismiss")));
            self.message.connect_dismissed(glib::clone!(
                #[weak]
                place,
                move |_| place.close()
            ));
            self.message.set_halign(gtk::Align::Center);
            self.message.set_valign(gtk::Align::End);
            place.add_shortcut();
        }

        fn dispose(&self) {
            if let Some(timer) = self.timer.take() {
                timer.remove();
            }
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for NotePlace {}
}

glib::wrapper! {
    /// A page with the place for its note, over its bottom.
    pub struct NotePlace(ObjectSubclass<imp::NotePlace>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl NotePlace {
    /// Over the bottom of `page`.
    pub fn new(page: &impl IsA<gtk::Widget>) -> Self {
        let place: Self = glib::Object::new();
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(page));
        overlay.add_overlay(&place.imp().message);
        overlay.set_parent(&place);
        place
    }

    /// The place around `widget`, on a page.
    fn around(widget: &gtk::Widget) -> Option<Self> {
        widget.ancestor(Self::static_type()).and_downcast()
    }

    /// Takes the note away when a risky change of `model` begins to wait.
    pub fn follow(&self, model: &Model) {
        model.connect_changed(glib::clone!(
            #[weak(rename_to = place)]
            self,
            move |model| {
                if model.pending_change().is_some() {
                    place.close();
                }
            }
        ));
    }

    /// Says `text` for a while; `undo` takes back what it says.
    pub fn show(&self, text: &str, undo: Undo) {
        let imp = self.imp();
        imp.undo.replace(Some(undo));
        imp.message.say(Kind::Plain, text);
        let timer = glib::timeout_add_local_once(
            SHOWN,
            glib::clone!(
                #[weak(rename_to = place)]
                self,
                move || {
                    // The timer ends with this call.
                    place.imp().timer.take();
                    place.close();
                }
            ),
        );
        if let Some(old) = imp.timer.replace(Some(timer)) {
            old.remove();
        }
    }

    /// Takes the note away; its change stays.
    pub fn close(&self) {
        let imp = self.imp();
        if let Some(timer) = imp.timer.take() {
            timer.remove();
        }
        imp.undo.take();
        imp.message.set_open(false);
    }

    /// Takes the change of the note back, and the note away. Says whether there was one.
    fn undo(&self) -> bool {
        let undo = self.imp().undo.take();
        self.close();
        undo.map(|undo| undo()).is_some()
    }

    /// Ctrl+Z, wherever the focus is in the window, but not while a text is typed: there it takes
    /// back what was typed.
    fn add_shortcut(&self) {
        let shortcuts = gtk::ShortcutController::new();
        shortcuts.set_scope(gtk::ShortcutScope::Global);
        // Before a part of the page takes its own last change back.
        shortcuts.set_propagation_phase(gtk::PropagationPhase::Capture);
        shortcuts.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("<Control>z"),
            Some(gtk::CallbackAction::new(|place, _| {
                let types = place
                    .root()
                    .and_then(|root| root.focus())
                    .is_some_and(|focus| focus.is::<gtk::Text>() || focus.is::<gtk::TextView>());
                let place = place.downcast_ref::<Self>().filter(|_| !types);
                if place.is_some_and(Self::undo) {
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            })),
        ));
        self.add_controller(shortcuts);
    }
}

/// A note about what happened in one part of a page.
#[derive(Clone)]
pub struct Note {
    part: glib::WeakRef<gtk::Widget>,
    undo: Undo,
}

impl std::fmt::Debug for Note {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Note")
            .field("part", &self.part)
            .finish_non_exhaustive()
    }
}

impl Note {
    /// A note about `part` of a page, whose _Undo_ calls `undo`.
    pub fn new(part: &impl IsA<gtk::Widget>, undo: impl Fn() + 'static) -> Self {
        Self {
            part: part.as_ref().downgrade(),
            undo: Rc::new(undo),
        }
    }

    /// Says `text` over the bottom of the page the part is on.
    pub fn show(&self, text: &str) {
        let part = self.part.upgrade();
        if let Some(place) = part.as_ref().and_then(NotePlace::around) {
            place.show(text, Rc::clone(&self.undo));
        }
    }
}

/// Takes the note of the page `part` is on away, as something else changed since.
pub fn close(part: &gtk::Widget) {
    if let Some(place) = NotePlace::around(part) {
        place.close();
    }
}

/// Greys `part` out while a risky change of `model` waits, as what it does offers to undo it.
pub fn not_while_risky(model: &Model, part: &impl IsA<gtk::Widget>) {
    let part = part.as_ref();
    let follow = glib::clone!(
        #[weak]
        part,
        move |model: &Model| {
            let waits = model.pending_change().is_some();
            part.set_sensitive(!waits);
            part.set_tooltip_text(why_greyed_out(waits));
        }
    );
    follow(model);
    model.connect_changed(follow);
}

/// Why something that offers to undo itself is greyed out while a risky change `waits`.
pub fn why_greyed_out(waits: bool) -> Option<&'static str> {
    waits.then(|| tr(msg!("Keep or revert the change first")))
}
