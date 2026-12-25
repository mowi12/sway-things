// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The window around the pages: the sidebar from the keyboard, links, search, the page change and
//! narrow windows.

use gtk::glib::translate::IntoGlib;
use sway_things_core::pushln;

use super::*;

/// The button of `page` in the sidebar.
pub(crate) fn sidebar_row(window: &Window, page: Page) -> Result<gtk::Button, String> {
    let index = Page::ALL.iter().position(|other| *other == page);
    all::<gtk::Button>(window.sidebar().upcast_ref())
        .into_iter()
        .filter(|button| button.has_css_class("st-page"))
        .nth(index.unwrap_or(usize::MAX))
        .ok_or_else(|| format!("  no {} in the sidebar", page.id()))
}

/// Presses `key` in the list of the sidebar of `window`.
pub(crate) fn press_in_sidebar(window: &Window, key: gtk::gdk::Key) -> Outcome {
    let panel = all::<gtk::Box>(window.sidebar().upcast_ref())
        .into_iter()
        .find(|part| part.has_css_class("st-sidebar"))
        .ok_or("  the sidebar has no list")?;
    let controllers = panel.observe_controllers();
    for index in 0..controllers.n_items() {
        if let Some(keys) = controllers
            .item(index)
            .and_downcast::<gtk::EventControllerKey>()
        {
            let none = gtk::gdk::ModifierType::empty();
            let _: bool = keys.emit_by_name("key-pressed", &[&key.into_glib(), &0_u32, &none]);
        }
    }
    Ok(())
}

/// Every page is in the sidebar, and every group has its heading and its icon. Arrow keys move the
/// focus without opening pages, also from one group to the next; a click or Enter opens one.
pub(crate) fn check_sidebar_keyboard() -> Outcome {
    let fixture = fixture(SWAYFX, STORED, USERS, true)?;
    let window = Window::with_model(&fixture.model);
    window.present();
    settle(&window)?;
    let sidebar = window.sidebar();
    let first = Page::ALL[0];
    ensure(window.page() == Some(first), "the first page isn't open")?;
    ensure(sidebar.selected() == Some(first), "it isn't marked")?;
    ensure(sidebar.focus_selected(), "the sidebar can't take the focus")?;
    ensure(
        sidebar_row(&window, first)?.is_focus(),
        "the focus isn't on the open page",
    )?;
    for page in Page::ALL.into_iter().skip(1) {
        press_in_sidebar(&window, gtk::gdk::Key::Down)?;
        ensure(
            sidebar_row(&window, page)?.is_focus(),
            &format!("Down doesn't move the focus to {}", page.id()),
        )?;
        let title = all::<gtk::Label>(sidebar_row(&window, page)?.upcast_ref());
        ensure(
            title
                .iter()
                .any(|label| label.text() == sway_things_gui::i18n::tr(page.title())),
            &format!("{} has another name", page.id()),
        )?;
    }
    ensure(
        window.page() == Some(first),
        "moving the focus opened a page",
    )?;
    let headings: Vec<_> = all::<gtk::Button>(sidebar.upcast_ref())
        .into_iter()
        .filter(|button| button.has_css_class("st-group"))
        .collect();
    let theme = gtk::IconTheme::for_display(&gtk::prelude::WidgetExt::display(&window));
    ensure(
        headings.len() == sway_things_core::registry::Group::ALL.len()
            && headings.iter().all(|heading| {
                all::<gtk::Image>(heading.upcast_ref())
                    .iter()
                    .any(|icon| icon.icon_name().is_some_and(|name| theme.has_icon(&name)))
            }),
        "a group has no heading, or no icon that exists",
    )?;

    let second = Page::ALL[1];
    sidebar_row(&window, second)?.emit_clicked();
    ensure(
        window.page() == Some(second) && sidebar.selected() == Some(second),
        "a click doesn't open the page and mark it",
    )?;
    window.destroy();
    Ok(())
}

/// Esc on the page moves the focus back to the open page in the sidebar.
pub(crate) fn check_escape() -> Outcome {
    let fixture = fixture(SWAYFX, STORED, USERS, true)?;
    let window = Window::with_model(&fixture.model);
    window.present();
    settle(&window)?;
    window.show_page(Page::Keyboard);
    ensure(
        !window.back_to_sidebar(),
        "Esc acted with the focus in the sidebar",
    )?;

    // Unbuilt pages have nothing to focus, so a stand-in takes the focus in the content pane.
    let content = window
        .content()
        .ok_or_else(|| "  no content pane".to_owned())?;
    content.set_focusable(true);
    ensure(
        content.grab_focus(),
        "the content pane can't take the focus",
    )?;
    ensure(
        window.back_to_sidebar(),
        "Esc didn't go back to the sidebar",
    )?;
    ensure(
        sidebar_row(&window, Page::Keyboard)?.is_focus(),
        "the focus isn't on the open page's row",
    )?;
    window.destroy();
    Ok(())
}

/// The checks of the deep links.
pub(crate) fn check_links() -> Vec<(String, Outcome)> {
    vec![
        ("deep links: page and setting".to_owned(), check_open_link()),
        (
            "deep links: a hidden row only opens the page".to_owned(),
            check_open_hidden_link(),
        ),
        (
            "deep links: a member of a group expands it".to_owned(),
            check_open_group_link(),
        ),
    ]
}

/// A link to a page opens it; a link to a setting opens its page, tints its row and gives its
/// control the focus, and the tint goes again.
pub(crate) fn check_open_link() -> Outcome {
    let fixture = fixture(SWAYFX, STORED, USERS, true)?;
    let window = Window::with_model(&fixture.model);
    window.present();
    settle(&window)?;
    let registry = Registry::builtin();

    let link = Link::parse("windows", registry).map_err(|error| error.to_string())?;
    window.open_link(&link);
    ensure(
        window.page() == Some(Page::Windows),
        "  the page didn't open",
    )?;

    let key = "input.keyboard.repeat_rate";
    let link = Link::parse(key, registry).map_err(|error| error.to_string())?;
    window.open_link(&link);
    ensure(
        window.page() == Some(Page::Keyboard),
        "  the setting's page didn't open",
    )?;
    let row = row(&window, key)?;
    let tinted = || {
        row.parent()
            .is_some_and(|item| item.has_css_class(style::HIGHLIGHT))
    };
    ensure(tinted(), "  the row isn't tinted")?;
    let focused = run_until(Duration::from_secs(5), || {
        gtk::prelude::GtkWindowExt::focus(&window).is_some_and(|focus| focus.is_ancestor(&row))
    });
    ensure(focused, "  the row's control didn't get the focus")?;
    ensure(
        run_until(Duration::from_secs(5), || !tinted()),
        "  the tint didn't go",
    )?;
    window.destroy();
    Ok(())
}

/// A link to a setting of an input type without devices opens the page and points to nothing.
pub(crate) fn check_open_hidden_link() -> Outcome {
    let sway = obedient_with_inputs(SWAY_1_10, format!("[{KEYBOARD}, {MOUSE}]"));
    let fixture = live_fixture(&sway, "version = 1\n")?;
    let window = Window::with_model(&fixture.model);
    window.present();
    settle(&window)?;
    let link = Link::parse("input.touchpad.tap", Registry::builtin())
        .map_err(|error| error.to_string())?;
    window.open_link(&link);
    ensure(
        window.page() == Some(Page::MouseTouchpad),
        "  the page didn't open",
    )?;
    let row = row(&window, "input.touchpad.tap")?;
    ensure(
        row.parent()
            .is_none_or(|item| !item.has_css_class(style::HIGHLIGHT)),
        "  a hidden row is tinted",
    )?;
    window.destroy();
    Ok(())
}

/// The checks of the search in the sidebar.
pub(crate) fn check_searches() -> Vec<(String, Outcome)> {
    vec![
        (
            "search: a result opens its setting".to_owned(),
            check_search(),
        ),
        (
            "search: pages are found by name".to_owned(),
            check_search_pages(),
        ),
        (
            "search: a member of a group".to_owned(),
            check_search_group(),
        ),
        (
            "search: the sidebar keeps its width".to_owned(),
            check_search_width(),
        ),
    ]
}

/// A member of a group is found by the group's title, its result says where it is, and opening
/// it expands the group and tints the member's row.
pub(crate) fn check_search_group() -> Outcome {
    let fixture = fixture(SWAYFX, STORED, USERS, true)?;
    let window = Window::with_model(&fixture.model);
    window.present();
    settle(&window)?;
    let sidebar = window.sidebar();
    sidebar.search("focused window border");
    let first = sidebar
        .results()
        .row_at_index(0)
        .ok_or("  \"focused window border\" finds nothing")?;
    let texts: Vec<String> = all::<gtk::Label>(first.upcast_ref())
        .iter()
        .map(|label| label.label().to_string())
        .collect();
    ensure(
        texts == ["Title bar border", "Windows › Focused window"],
        &format!("  the first result reads {texts:?}"),
    )?;
    first.activate();
    ensure(
        window.page() == Some(Page::Windows),
        "  the result's page didn't open",
    )?;
    ensure(
        group(&window, "windows.focused")?.is_expanded(),
        "  the result didn't expand its group",
    )?;
    let row = row(&window, "windows.focused.border")?;
    ensure(
        row.parent()
            .is_some_and(|item| item.is_visible() && item.has_css_class(style::HIGHLIGHT)),
        "  the member's row isn't shown and tinted",
    )?;
    window.destroy();
    Ok(())
}

/// Searching shows results instead of the pages; a result opens its page and tints and focuses
/// its row. Esc goes from the page back to the result, then ends the search.
pub(crate) fn check_search() -> Outcome {
    let fixture = fixture(SWAYFX, STORED, USERS, true)?;
    let window = Window::with_model(&fixture.model);
    window.present();
    settle(&window)?;
    let sidebar = window.sidebar();
    let results = sidebar.results();

    ensure(!sidebar.is_searching(), "  the sidebar starts searching")?;
    sidebar.search("DPI");
    ensure(sidebar.is_searching(), "  the results aren't shown")?;
    ensure(
        results.row_at_index(1).is_some(),
        "  \"DPI\" doesn't find the pointer speed of mice and touchpads",
    )?;

    ensure(
        sidebar.focus_selected(),
        "  the results can't take the focus",
    )?;
    let focused = results.focus_child().and_downcast::<gtk::ListBoxRow>();
    ensure(
        focused.as_ref().map(gtk::ListBoxRow::index) == Some(0),
        "  the first result doesn't get the focus",
    )?;
    results.emit_activate_cursor_row();
    ensure(
        window.page() == Some(Page::MouseTouchpad),
        "  the result's page didn't open",
    )?;
    ensure(
        sidebar.is_searching(),
        "  opening a result ended the search",
    )?;
    let key = "input.pointer.pointer_accel";
    let row = row(&window, key)?;
    ensure(
        row.parent()
            .is_some_and(|item| item.has_css_class(style::HIGHLIGHT)),
        "  the setting's row isn't tinted",
    )?;
    let focused = run_until(Duration::from_secs(5), || {
        gtk::prelude::GtkWindowExt::focus(&window).is_some_and(|focus| focus.is_ancestor(&row))
    });
    ensure(focused, "  the setting's control didn't get the focus")?;

    ensure(
        window.back_to_sidebar(),
        "  Esc didn't go back to the results",
    )?;
    let focus = gtk::prelude::GtkWindowExt::focus(&window);
    ensure(
        focus
            .and_downcast::<gtk::ListBoxRow>()
            .is_some_and(|row| row.index() == 0 && row.is_ancestor(results)),
        "  the focus isn't on the opened result",
    )?;
    ensure(sidebar.stop_search(), "  Esc didn't end the search")?;
    ensure(!sidebar.is_searching(), "  the pages aren't shown again")?;
    ensure(
        sidebar.search_entry().text().is_empty(),
        "  the search field isn't cleared",
    )?;
    ensure(
        gtk::prelude::GtkWindowExt::focus(&window)
            .is_some_and(|focus| focus.is_ancestor(&sidebar.search_entry())),
        "  the search field doesn't have the focus",
    )?;
    ensure(
        !sidebar.stop_search(),
        "  Esc ended a search that wasn't there",
    )?;

    sidebar.search("no such setting anywhere");
    ensure(
        sidebar.is_searching() && results.row_at_index(0).is_none(),
        "  a query that matches nothing shows results",
    )?;
    window.destroy();
    Ok(())
}

/// A page without settings is found by its name, and Enter in the search field opens the best
/// result.
pub(crate) fn check_search_pages() -> Outcome {
    let fixture = fixture(SWAYFX, STORED, USERS, true)?;
    let window = Window::with_model(&fixture.model);
    window.present();
    settle(&window)?;
    let sidebar = window.sidebar();
    sidebar.search("bluetooth");
    ensure(
        sidebar.results().row_at_index(0).is_some(),
        "  \"bluetooth\" finds nothing",
    )?;
    sidebar.search_entry().emit_activate();
    ensure(
        window.page() == Some(Page::Bluetooth),
        "  Enter didn't open the page",
    )?;
    ensure(
        !sidebar.is_searching() && sidebar.selected() == Some(Page::Bluetooth),
        "  the pages don't come back once one is found",
    )?;
    window.destroy();
    Ok(())
}

/// The sidebar is as wide with long results, and with none, as with the pages, and doesn't ask
/// for more, which a wider window would give it. Large text makes the results longer than the
/// sidebar is wide.
pub(crate) fn check_search_width() -> Outcome {
    let settings = gtk::Settings::default().ok_or("  no GTK settings")?;
    settings.set_gtk_font_name(Some("Sans 14"));
    let outcome = search_widths();
    settings.reset_property("gtk-font-name");
    outcome
}

/// The problems of [`check_search_width`].
pub(crate) fn search_widths() -> Outcome {
    let fixture = fixture(SWAYFX, STORED, USERS, true)?;
    let window = Window::with_model(&fixture.model);
    window.present();
    settle(&window)?;
    let sidebar = window.sidebar();
    let list = all::<gtk::Box>(sidebar.upcast_ref())
        .into_iter()
        .find(|part| part.has_css_class("st-sidebar"))
        .ok_or("  the sidebar has no list")?;
    let pages = list.width();
    let mut problems = String::new();
    for query in ["", "trackpoint", "", "no such setting anywhere"] {
        sidebar.search(query);
        settle(&window)?;
        let width = list.width();
        let (least, _, _, _) = list.measure(gtk::Orientation::Horizontal, -1);
        if width != pages || least > pages {
            pushln!(
                problems,
                "    the sidebar is {width} px wide and needs {least} px after searching \
                 \"{query}\", {pages} px with the pages"
            );
        }
    }
    window.destroy();
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

/// The sidebar with search results, and with none, checked like the pages.
pub(crate) fn check_search_screens(screenshots: Option<&Path>, scheme: &str) -> Outcome {
    let fixture = fixture(SWAYFX, STORED, USERS, true)?;
    let window = Window::with_model(&fixture.model);
    window.present();
    let mut problems = String::new();
    for (query, name) in [("scroll", "search"), ("no such setting", "search-nothing")] {
        window.sidebar().search(query);
        let directory = screenshots.map(|dir| dir.join(name));
        if let Err(problem) = check_page(&window, Page::MouseTouchpad, directory.as_deref(), scheme)
        {
            problems.push_str(&problem);
        }
    }
    window.destroy();
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

/// A link to a member of a collapsed group expands the group, then tints the member's row and
/// gives its control the focus.
pub(crate) fn check_open_group_link() -> Outcome {
    let fixture = fixture(SWAYFX, STORED, USERS, true)?;
    let window = Window::with_model(&fixture.model);
    window.present();
    settle(&window)?;
    window.show_page(Page::Windows);
    let group = group(&window, "windows.focused")?;
    ensure(!group.is_expanded(), "  the group starts expanded")?;

    let key = "windows.focused.indicator";
    let link = Link::parse(key, Registry::builtin()).map_err(|error| error.to_string())?;
    window.open_link(&link);
    ensure(group.is_expanded(), "  the link didn't expand the group")?;
    let row = row(&window, key)?;
    ensure(
        row.parent()
            .is_some_and(|item| item.is_visible() && item.has_css_class(style::HIGHLIGHT)),
        "  the member's row isn't shown and tinted",
    )?;
    let focused = run_until(Duration::from_secs(5), || {
        gtk::prelude::GtkWindowExt::focus(&window).is_some_and(|focus| focus.is_ancestor(&row))
    });
    ensure(focused, "  the member's control didn't get the focus")?;
    window.destroy();
    Ok(())
}

/// The checks of narrow mode.
pub(crate) fn check_narrow() -> Vec<(String, Outcome)> {
    vec![
        (
            "narrow: the real pages fit next to the sidebar at the threshold".to_owned(),
            check_narrow_threshold(),
        ),
        (
            "narrow: every page fits a third of a laptop screen".to_owned(),
            check_tile_width(),
        ),
        (
            "narrow: a narrow row puts its controls below its text".to_owned(),
            check_row_wrap(),
        ),
        (
            "narrow: a row's text that can't wrap keeps its minimum width".to_owned(),
            check_row_wide_text(),
        ),
        (
            "narrow: icons, the list over the page, and Esc".to_owned(),
            check_narrow_icons(),
        ),
        (
            "narrow: switching keeps the page and the focus".to_owned(),
            check_narrow_switch(),
        ),
        (
            "narrow: search and deep links".to_owned(),
            check_narrow_search(),
        ),
        (
            "narrow: the list and the results can be read in light".to_owned(),
            check_shell_look(false),
        ),
        (
            "narrow: the list and the results can be read in dark".to_owned(),
            check_shell_look(true),
        ),
    ]
}

/// The pages of v0.1, whose widths decide the threshold.
pub(crate) const REAL_PAGES: [Page; 4] = [
    Page::MouseTouchpad,
    Page::Keyboard,
    Page::Windows,
    Page::WindowBehavior,
];

/// Makes `window` narrow or wide, as resizing it across the threshold does, and waits for the new
/// layout.
pub(crate) fn set_narrow(window: &Window, narrow: bool) -> Outcome {
    let view = window.sidebar().view();
    view.set_least(if narrow { i32::MAX } else { 0 });
    let switched = run_until(Duration::from_secs(5), || view.is_narrow() == narrow);
    ensure(
        switched,
        if narrow {
            "  the window didn't get narrow"
        } else {
            "  the window didn't get wide"
        },
    )?;
    rest(window)
}

/// Waits until the list of pages and the page of `window` have their places.
pub(crate) fn rest(window: &Window) -> Outcome {
    settle(window)?;
    let view = window.sidebar().view();
    ensure(
        run_until(Duration::from_secs(5), || {
            !view.is_moving() && !window.is_page_moving()
        }),
        "  the window never rests",
    )?;
    settle(window)
}

/// The widget with the keyboard focus in `window`.
pub(crate) fn focus(window: &Window) -> Option<gtk::Widget> {
    gtk::prelude::GtkWindowExt::focus(window)
}

/// A third of a laptop screen 1646 px wide (2880 px at 175 %), less the borders of a tiled window:
/// every page fits in it, beside the icons of the sidebar, without scrolling sideways.
pub(crate) const TILE_WIDTH: i32 = 544;

/// Every real page, with its groups expanded, fits next to the sidebar in a window as wide as
/// the threshold with the controls of every row beside their text, and the window can get
/// narrower than that.
///
/// The width a page needs is measured, not tried: in a tiled window the compositor sets the size.
/// A row needs [`SettingRow::beside_width`], plus what the page puts around it (its padding, the
/// indent of a group's member), plus the page's margins.
pub(crate) fn check_narrow_threshold() -> Outcome {
    let fixture = fixture(SWAYFX, &format!("{STORED}{DIRECTIVES}"), USERS, true)?;
    let window = Window::with_model(&fixture.model);
    window.present();
    settle(&window)?;
    let sidebar = sway_things_ui::sidebar::WIDTHS.1;
    let mut problems = String::new();
    for page in REAL_PAGES {
        window.show_page(page);
        for group in page_view(&window).iter().flat_map(PageView::groups) {
            group.set_expanded(true);
        }
        settle(&window)?;
        let view = page_view(&window).ok_or("  no page view")?;
        // The rows of a page shown just now get their widths with the next layout.
        run_until(Duration::from_secs(5), || {
            rows(view.upcast_ref())
                .iter()
                .any(|row| row.is_mapped() && row.width() > 0)
        });
        let content = view.content();
        let Some((needed, row)) = rows(view.upcast_ref())
            .into_iter()
            .filter(|row| row.is_mapped() && row.width() > 0)
            .map(|row| {
                let around = content.width() - row.width();
                (row.beside_width() + around, row)
            })
            .max_by_key(|(needed, _)| *needed)
        else {
            pushln!(problems, "    {} shows no rows", page.id());
            continue;
        };
        let width = view.width_for(needed);
        if sidebar + width > NARROW_WIDTH {
            pushln!(
                problems,
                "    {} needs {width} px next to the {sidebar} px sidebar for the controls of {} \
                 beside its text, more than the {NARROW_WIDTH} px of the threshold",
                page.id(),
                row.setting().map_or("a row", |setting| setting.key())
            );
        }
    }
    let (minimum, _, _, _) = window.sidebar().measure(gtk::Orientation::Horizontal, -1);
    if minimum >= NARROW_WIDTH {
        pushln!(
            problems,
            "    the window can't get narrower than {minimum} px, not below the threshold"
        );
    }
    window.destroy();
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

/// Every page, with its groups expanded, fits in a window a third of a laptop screen wide
/// without scrolling sideways; narrower still, it scrolls sideways instead of being cut off.
pub(crate) fn check_tile_width() -> Outcome {
    let fixture = fixture(SWAYFX, &format!("{STORED}{DIRECTIVES}"), USERS, true)?;
    let window = Window::with_model(&fixture.model);
    // The Sound page with its devices and apps, each with long names, if the stand-in runs.
    let sound = sound_stand_in().and_then(|stand_in| {
        let long =
            "Tiger_Lake-LP_Smart_Sound_Technology_Audio_Controller_HDMI_DisplayPort_3_Output";
        stand_in
            .add_output("long", long)
            .map_err(|error| error.to_string())?;
        stand_in
            .pactl(&["set-default-sink", "long"])
            .map_err(|error| error.to_string())?;
        Ok(stand_in)
    });
    if let Ok(sound) = &sound {
        window.use_sound_server(SoundServer::Address(sound.server()));
    }
    window.present();
    settle(&window)?;
    let mut problems = String::new();
    for page in Page::ALL {
        window.show_page(page);
        let view = page_view(&window).ok_or("  no page view")?;
        for group in view.groups() {
            group.set_expanded(true);
        }
        settle(&window)?;
        if page == Page::Sound && sound.is_ok() {
            // Until the server's devices are shown.
            run_until(Duration::from_secs(5), || false);
            settle(&window)?;
        }
        if !view.fits(TILE_WIDTH - sway_things_ui::sidebar::WIDTHS.0) {
            let (content, _, _, _) = view.content().measure(gtk::Orientation::Horizontal, -1);
            pushln!(
                problems,
                "    {} needs {} px beside the icons, more than {TILE_WIDTH} px",
                page.id(),
                view.width_for(content) + sway_things_ui::sidebar::WIDTHS.0
            );
        }
        let scroller = find::<gtk::ScrolledWindow>(view.upcast_ref()).ok_or("  no scroller")?;
        if scroller.hscrollbar_policy() != gtk::PolicyType::Automatic {
            pushln!(problems, "    {} can't scroll sideways", page.id());
        }
    }
    let (minimum, _, _, _) = window.sidebar().measure(gtk::Orientation::Horizontal, -1);
    // Half as wide, beside the icons.
    if minimum > TILE_WIDTH / 2 + sway_things_ui::sidebar::WIDTHS.0 {
        pushln!(
            problems,
            "    the window can't get narrower than {minimum} px, so a narrower tile cuts it off"
        );
    }
    window.destroy();
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

/// A slider row has its controls beside its text down to its [`SettingRow::beside_width`], with
/// the slider shrinking first; narrower, the controls are below the text, so the row gets
/// higher, and it can get narrower than that.
pub(crate) fn check_row_wrap() -> Outcome {
    let fixture = fixture(SWAYFX, &format!("{STORED}{DIRECTIVES}"), USERS, true)?;
    let window = Window::with_model(&fixture.model);
    window.present();
    window.show_page(Page::MouseTouchpad);
    settle(&window)?;
    let view = page_view(&window).ok_or("  no page view")?;
    let row = rows(view.upcast_ref())
        .into_iter()
        .find(|row| {
            row.controls()
                .iter()
                .any(ObjectExt::is::<sway_things_ui::Slider>)
        })
        .ok_or("  no slider row")?;
    let beside = row.beside_width();
    let (minimum, natural, _, _) = row.measure(gtk::Orientation::Horizontal, -1);
    let height = |width: i32| row.measure(gtk::Orientation::Vertical, width).0;
    let mut problems = String::new();
    if natural <= beside {
        pushln!(
            problems,
            "    the slider doesn't shrink before the controls move: natural {natural} px, beside \
             down to {beside} px"
        );
    }
    if height(beside - 1) <= height(beside) {
        pushln!(
            problems,
            "    at {} px the row is {} px high, not higher than {} px at {beside} px: the \
             controls didn't move below the text",
            beside - 1,
            height(beside - 1),
            height(beside)
        );
    }
    if minimum >= beside {
        pushln!(
            problems,
            "    the row can't get narrower than {minimum} px, the width it needs beside"
        );
    }
    window.destroy();
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

/// A row whose text can't wrap below a width wider than the text keeps beside its controls (the
/// Wallpaper page's tabs, a stack switcher, beside the tab's buttons): the controls stay beside it
/// only while it gets its minimum width, and move below it on a narrower row. Measuring it below
/// its minimum makes GTK warn, which the group of these checks fails on.
pub(crate) fn check_row_wide_text() -> Outcome {
    let stack = gtk::Stack::new();
    for title in ["Pictures with a long name", "Collections", "Colors"] {
        stack.add_titled(&gtk::Label::new(None), Some(title), title);
    }
    let switcher = gtk::StackSwitcher::new();
    switcher.set_stack(Some(&stack));
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.append(&gtk::Button::with_label("Add Pictures…"));
    buttons.append(&gtk::Button::with_label("Remove"));
    let layout = RowLayout::default();
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.set_layout_manager(Some(layout.clone()));
    row.append(&switcher);
    row.append(&buttons);
    let window = gtk::Window::new();
    window.set_child(Some(&row));
    window.present();
    let (text_minimum, _, _, _) = switcher.measure(gtk::Orientation::Horizontal, -1);
    let (controls_minimum, _, _, _) = buttons.measure(gtk::Orientation::Horizontal, -1);
    let beside = layout.beside_width(&row);
    let height = |width: i32| row.measure(gtk::Orientation::Vertical, width).0;
    let mut problems = String::new();
    if text_minimum <= sway_things_gui::widgets::TEXT_WIDTH {
        pushln!(
            problems,
            "    the switcher needs only {text_minimum} px, so this checks nothing"
        );
    }
    if beside < text_minimum + controls_minimum {
        pushln!(
            problems,
            "    the controls stay beside the text down to {beside} px, but the text needs \
             {text_minimum} px and the controls {controls_minimum} px"
        );
    }
    let (minimum, _, _, _) = row.measure(gtk::Orientation::Horizontal, -1);
    for width in [minimum, beside - 1, beside, beside + 40] {
        let _ = height(width);
    }
    if height(beside - 1) <= height(beside) {
        pushln!(
            problems,
            "    at {} px the row isn't higher than at {beside} px: the controls didn't move below \
             the text",
            beside - 1
        );
    }
    window.destroy();
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

/// Narrow, the icons of the groups stay beside the page. One opens the list over the page, and a
/// page picked there takes it away again and has the focus. Esc closes the list, and goes from the
/// page to the icon of its group.
pub(crate) fn check_narrow_icons() -> Outcome {
    let fixture = fixture(SWAYFX, STORED, USERS, true)?;
    let window = window_at(&fixture, Page::Keyboard)?;
    let view = window.sidebar().view();
    set_narrow(&window, true)?;
    let content = window.content().ok_or("  no page")?;
    ensure(
        content.is_mapped() && !view.is_open(),
        "  the page isn't beside the icons",
    )?;
    ensure(
        !sidebar_row(&window, Page::Keyboard)?.is_mapped(),
        "  the names of the pages show beside the icons",
    )?;
    let icons: Vec<_> = all::<gtk::Button>(window.sidebar().upcast_ref())
        .into_iter()
        .filter(|button| button.has_css_class("st-group"))
        .collect();
    let icon = |index: usize| icons.get(index).ok_or("  no icon");
    icon(1)?.emit_clicked();
    rest(&window)?;
    ensure(
        view.is_open() && sidebar_row(&window, Page::Network)?.is_mapped(),
        "  an icon doesn't open the list",
    )?;
    ensure(
        content.is_mapped() && window.page() == Some(Page::Keyboard),
        "  the page below the list goes away",
    )?;
    // In a window without a display that draws, no page needs a service.
    sidebar_row(&window, Page::Windows)?.emit_clicked();
    rest(&window)?;
    ensure(
        window.page() == Some(Page::Windows) && !view.is_open(),
        "  the page doesn't open, or the list stays over it",
    )?;
    let content = window.content().ok_or("  no page")?;
    ensure(
        focus(&window).is_some_and(|focus| focus.is_ancestor(&content)),
        "  the focus isn't on the page",
    )?;
    ensure(window.back_to_sidebar(), "  Esc doesn't leave the page")?;
    ensure(
        icon(3)?.is_focus(),
        "  Esc doesn't go to the icon of the page's group",
    )?;
    ensure(!window.back_to_sidebar(), "  Esc goes on from the sidebar")?;

    set_narrow(&window, false)?;
    ensure(
        sidebar_row(&window, Page::Windows)?.is_mapped() && window.page() == Some(Page::Windows),
        "  wide again, the list isn't beside the page",
    )?;
    window.destroy();
    Ok(())
}

/// A window of `fixture` with `page` open, shown and laid out.
pub(crate) fn window_at(fixture: &Fixture, page: Page) -> Result<Window, String> {
    let window = Window::with_model(&fixture.model);
    window.present();
    settle(&window)?;
    window.show_page(page);
    settle(&window)?;
    Ok(window)
}

/// Switching between narrow and wide keeps the open page and the focus, on the page and in the
/// list, which lies over the page then.
pub(crate) fn check_narrow_switch() -> Outcome {
    let fixture = fixture(SWAYFX, STORED, USERS, true)?;
    let window = window_at(&fixture, Page::Keyboard)?;
    let row = row(&window, "input.keyboard.repeat_rate")?;
    ensure(
        row.child_focus(gtk::DirectionType::TabForward),
        "  the row's control can't take the focus",
    )?;
    let focused = focus(&window).ok_or("  nothing has the focus")?;
    for (narrow, name) in [(true, "narrow"), (false, "wide")] {
        set_narrow(&window, narrow)?;
        ensure(
            window.page() == Some(Page::Keyboard) && !window.sidebar().view().is_open(),
            &format!("  getting {name} changes the page or opens the list"),
        )?;
        ensure(
            focus(&window).as_ref() == Some(&focused),
            &format!("  getting {name} moved the focus"),
        )?;
    }
    window.sidebar().focus_selected();
    set_narrow(&window, true)?;
    ensure(
        window.sidebar().view().is_open() && sidebar_row(&window, Page::Keyboard)?.is_focus(),
        "  the list doesn't stay for whoever is in it",
    )?;
    window.destroy();
    Ok(())
}

/// Narrow, a search typed on the page opens the list with the results, a result opens its page and
/// points to its row, Ctrl+F opens the field, and a deep link opens its page below the list, which
/// goes away.
pub(crate) fn check_narrow_search() -> Outcome {
    let fixture = fixture(SWAYFX, STORED, USERS, true)?;
    let window = window_at(&fixture, Page::Keyboard)?;
    set_narrow(&window, true)?;
    let sidebar = window.sidebar();
    let view = sidebar.view();
    let in_field =
        || focus(&window).is_some_and(|focus| focus.is_ancestor(&sidebar.search_entry()));
    sidebar.search("DPI");
    rest(&window)?;
    ensure(
        view.is_open() && sidebar.is_searching() && sidebar.results().is_mapped(),
        "  a search doesn't show the results",
    )?;
    ensure(in_field(), "  the search field doesn't have the focus")?;
    ensure(
        sidebar.focus_selected(),
        "  the results can't take the focus",
    )?;
    sidebar.results().emit_activate_cursor_row();
    ensure(
        window.page() == Some(Page::MouseTouchpad) && !view.is_open(),
        "  the result doesn't show its page",
    )?;
    let points_to = |key: &str| -> Result<bool, String> {
        let row = row(&window, key)?;
        Ok(run_until(Duration::from_secs(5), || {
            focus(&window).is_some_and(|focus| focus.is_ancestor(&row))
        }))
    };
    ensure(
        points_to("input.pointer.pointer_accel")?,
        "  the setting's control didn't get the focus",
    )?;
    rest(&window)?;
    ensure(
        !sidebar.is_searching(),
        "  the search stays behind the icons",
    )?;

    // Ctrl+F on the page.
    ensure(
        sidebar.focus_search() && view.is_open() && in_field(),
        "  the search field doesn't come out",
    )?;
    let key = "windows.focused.indicator";
    let link = Link::parse(key, Registry::builtin()).map_err(|error| error.to_string())?;
    window.open_link(&link);
    ensure(
        window.page() == Some(Page::Windows) && !view.is_open(),
        "  a deep link doesn't show its page",
    )?;
    ensure(
        points_to(key)?,
        "  the deep link's row didn't get the focus",
    )?;
    window.destroy();
    Ok(())
}

/// A page comes in when another one is picked, also when it is the one from before that was still on
/// its way. A window nobody uses draws no frames, on a page or with the list open, and sway draws
/// its title bar.
pub(crate) fn check_window_rests() -> Outcome {
    let fixture = fixture(SWAYFX, STORED, USERS, true)?;
    let window = window_at(&fixture, Page::Keyboard)?;
    ensure(
        window.is_decorated() && window.titlebar().is_none(),
        "  the window draws a title bar of its own",
    )?;
    let settings = gtk::Settings::default().ok_or("  no GTK settings")?;
    settings.set_gtk_enable_animations(true);
    let outcome = moves_and_rests(&window);
    settings.set_gtk_enable_animations(false);
    window.destroy();
    outcome
}

/// The problems of [`check_window_rests`], while things move.
fn moves_and_rests(window: &Window) -> Outcome {
    for page in [Page::Windows, Page::Keyboard] {
        window.show_page(page);
        ensure(
            window.is_page_moving() && window.page() == Some(page),
            "  a page doesn't come in",
        )?;
        ensure(
            window.content().is_some_and(|page| page.is_mapped()),
            "  the page isn't there from the start",
        )?;
    }
    let clock = window.frame_clock().ok_or("  no frame clock")?;
    // The examples in the search field have their time, and then nothing is left to do.
    let quiet = |what: &str| -> Outcome {
        let frames = std::rc::Rc::new(std::cell::Cell::new(0));
        let count = std::rc::Rc::clone(&frames);
        let handler = clock.connect_after_paint(move |_| count.set(count.get() + 1));
        let rests = (0..15).any(|_| {
            frames.set(0);
            run_until(Duration::from_secs(1), || false);
            frames.get() == 0
        });
        clock.disconnect(handler);
        ensure(
            rests,
            &format!("  {what} it still draws {} frames a second", frames.get()),
        )
    };
    let row = row(window, "input.keyboard.repeat_rate")?;
    row.child_focus(gtk::DirectionType::TabForward);
    quiet("on a page")?;
    set_narrow(window, true)?;
    quiet("beside the icons")?;
    window.sidebar().view().open(2);
    quiet("with the list open")
}

/// The sidebar in each of its states, wide and narrow: every text has enough contrast.
pub(crate) fn check_shell_look(dark: bool) -> Outcome {
    let settings = gtk::Settings::default().ok_or("  no GTK settings")?;
    set_dark(&settings, dark);
    let outcome = shell_states(if dark { "dark" } else { "light" });
    set_dark(&settings, false);
    outcome
}

/// Shows the states of [`check_shell_look`] one after the other.
fn shell_states(scheme: &str) -> Outcome {
    let fixture = fixture(SWAYFX, STORED, USERS, true)?;
    let window = window_at(&fixture, Page::Keyboard)?;
    let sidebar = window.sidebar();
    let look = |state: &str| -> Outcome {
        rest(&window)?;
        shoot(window.upcast_ref(), &format!("shell-{state}-{scheme}"))?;
        // What is under the open list and its shade isn't there to be read.
        let covered = window.content().filter(|_| sidebar.view().is_open());
        if let Some(page) = &covered {
            page.set_opacity(0.0);
        }
        let problems = check_screen(&window, None)?;
        if let Some(page) = &covered {
            page.set_opacity(1.0);
        }
        ensure(problems.is_empty(), &format!("  {state}:\n{problems}"))
    };
    look("wide")?;
    sidebar.search("speed");
    look("wide-results")?;
    sidebar.search("qwertz uiop");
    look("wide-nothing")?;
    sidebar.search("");
    set_narrow(&window, true)?;
    look("icons")?;
    sidebar.view().open(3);
    look("list")?;
    sidebar.search("speed");
    look("list-results")?;
    window.destroy();
    Ok(())
}
