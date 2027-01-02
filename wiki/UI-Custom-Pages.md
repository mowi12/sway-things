# UI Architecture: Custom Pages

> Part of the [UI Architecture](UI-Architecture.md). How the pages with more than rows from the registry are built:
> their widgets, page parts and what they read. The behavior they implement is in the pages of the
> [UX Concept](UX-Concept.md#pages).

## Custom pages

- **Wallpaper page** (`crates/gui/src/widgets/wallpaper/`: `preview`, `stage`, `pictures`, `collections`, `open`,
  `options`, `rows`, `colors`, `images` and `notices` around the state in `mod.rs`), a page of its own rather than rows:
  the notices about wallpaper tools; a preview with a tile per output that shows a wallpaper (on, not mirroring
  another), with its wallpaper and the output's number as on the Displays page in a corner, in a `Stage` that places the
  tiles in `size_allocate` with the canvas's `View` (`displays/canvas/view.rs`: the room around the layout, the fit and
  the pixel between tiles, shared so both pages place the outputs alike); _Same wallpaper on all displays_, which edits
  the values for every output, or while off those of the tile clicked (switching back removes the values of single
  outputs, after asking); what the edited output shows, in three lines that are always there, so nothing below moves:
  its name, who took it with where it comes from, and until when it stays (`wallpaper::outlook`, asked again every 20
  seconds while the page is seen, when the page also notices a picture the timer changed); the buttons to the previous
  and the next picture of a collection (queued on the model, `Model::previous_picture` and `next_picture`), off without
  another one; the fit as segments below the preview and the background color at its end. The preview has 12 px around
  the displays and is as tall as they need at its width (between 120 and 220 px, so the pictures below stay in view), as
  minimum and natural height alike: a scrolled page gets its content's minimum height, so a larger natural height would
  shrink the preview when the tab shown makes the page scroll. The default of a display is what it shows once Sway
  Things stores no wallpaper for it (`Fallback`): for one display, the wallpaper of all of them if that is stored; else
  the `bg` line of the user's config (`Model::report`); else sway's, none. While it shows, the third line says where it
  comes from and _Use Default_ is off; else that (its tooltip names the default) removes the display's stored values,
  with `Model::let_config_win` so the user's line is sent at once, or for a display that falls back to all of them with
  `Model::reset`. A change of the fit or the color while the user's picture shows first stores the picture, fit and
  color of their line (`take_over`), so the generated line draws their picture with the change. A picture whose file is
  missing or can't be decoded (`images::when_readable`; swaybg reads pictures with the same gdk-pixbuf loaders) gets a
  warning below, naming `webp-pixbuf-loader`; such a tile shows an icon in place of the thumbnail. The tiles draw the
  fit as swaybg does: `center` and `tile` show the picture at its own size against the output's pixels (a
  `gtk::DrawingArea` with cairo). Below, tabs, each with one button at the end of the row of the tabs (a `RowLayout`): a
  row for `app.wallpaper_folder` (else the XDG pictures folder, `~/Pictures`), which begins with the _Default_ tile (the
  default's picture or color with a _Default_ badge, marked while it shows; a click does what _Use Default_ does), and
  one for each of its subfolders, with the folder's button, whose menu chooses another folder or goes back to the
  pictures folder (the setting lives on this page, with no row, and _Reset Page_ resets it too); a row per collection,
  with _New Collection…_; and colors, with _Other Color…_. A row (`rows::Row`) has the name, a line about it, its
  buttons and a `Shelf` with up to 60 pictures; “Show All” puts all of them in place of the rows, in a `Scene` that
  keeps at least its height. A click on a picture shows it: one of a folder as the picture, one of a collection with
  `Model::show_picture` on the edited output, which gets the collection first if it shows another. The rows stay while
  the collections change, and only what is new in them is drawn.
  - The + on the corner of a picture of a folder adds it to a collection, or to a new one. Its menu is made when it
    opens, and a new one is named in it with the form of _New Collection…_ (`naming`). Pictures and folders dropped on a
    collection join it.
  - _Options_ of a collection (`options`): when the picture changes, the interval, which is off rather than gone while
    it doesn't count, and the order. Another unit keeps the time, to the nearest whole number of it. Without a systemd
    user manager, only _At login_ and _Never_ are there.
  - An open collection (`open`): the name, which a click changes (`Model::rename_collection` stores the settings under
    the new name and points the displays at it, all in one step; that of the photos stays), _Options_, _Add Pictures…_,
    and _Add Folder…_ and _Delete Collection…_ in the ⋮ menu; its folders, each with a button that takes it out, but not
    that of the photos; and all of its pictures. The box on a picture's corner leaves it out or takes it back in, and
    one that shows makes place for the next one. A picture added on its own has a button that takes it out, as Delete
    does. What is taken out comes back with the _Undo_ of the note, in its place. In order, dragging sorts them, as do
    Alt and the arrow keys.
  - Pictures are 16:10 tiles without a caption, their path as tooltip, over the background color of the edited output
    (`images::frame`: a picture of the color under the frame's content, all of them given the new color when it changes,
    since a stylesheet for it would restyle the whole window).

  The tabs stay in place (`Pages::set_still`).

  The page has no rows of settings, so `lead` shows and returns the part that stands for one, for search and links
  (`PageView::set_finder`).

  What changes a setting stands in a box of `lock::Guards`, which `Ui::lock` grays with the reason as its tooltip while
  the include line isn't there; the pictures of a row are locked on their own (`Row::lock`), so the shelf still goes on.
  There is one error message (`trouble`): each action says where it happens (`Trouble::acts_at`, `Ui::acts_on` for a
  collection), and what fails is said below that, or below the card with the displays when that isn't on the screen.

  What the collections hold is read off the main loop each time the page is brought to the model, and kept
  (`contents::Kept`, with the core's `wallpaper::Contents`: per entry, a picture, a folder with its pictures, or gone).
  Everything the page says about a collection comes from there, so an edit shows at once and a slow disk holds up
  nothing; what isn't read yet is missing until then. Folders are listed and thumbnails decoded and scaled off the main
  loop as well (`gio::spawn_blocking`; a pixbuf can't leave its thread, so its pixels become a `gdk::MemoryTexture`),
  once per picture. A picked picture is stored with `~/` for the home folder; picking one, or a color, stops a
  collection on that output.
- **Keyboard page** (`crates/gui/src/widgets/keyboard.rs`): `PageView` adds the page's own widgets below some rows. The
  XKB rules come from `crates/gui/src/xkb.rs`, read once at startup in `gio::spawn_blocking` while the model loads
  (`xkb::preload`), before the window is built. Below the layouts, a `LayoutList` (a `Reorder` with a row per layout: a
  drag handle, its name, a drop-down of its variants and ✕; Alt+↑/↓ move the focused layout and Delete removes it; the
  last layout can't be removed) and _Add Layout…_, a popover with the results of the core's `XkbRules::find`, the best
  first (exotic ones only in search results). Every change tries the layouts and the variants as one change
  (`Model::try_risky_all`), compared with all stored variants, so one left over from a layout that is gone doesn't come
  back with the next one. Below it, the `LayoutPicture` shows the core's `xkb::picture` of a layout in a `KeyPicture`.
  It compiles the keymap in `gio::spawn_blocking` and drops an answer that comes after another question. For characters
  no installed font has, `packages::fonts_with` names the Noto package. _Active layout_ lists the layouts sway reports
  for the keyboard (for all keyboards, the first usable one) and switches them (`Model::switch_layout`, only in a
  session). The keyboard model is a drop-down of the rules' models, and _Try it_ is a field to type in at the end of the
  section.
- **Keyboard Shortcuts page** (`crates/gui/src/widgets/shortcuts/`): `PageView` starts the page with a `ShortcutList`
  section: a search field, _Add Shortcut…_, the ⋮ `MenuButton` of the cheat sheet, and a `ListBox` per group (the
  categories, "other" under "system", then one per mode) of the rows of `Model::bindings` (the core's `Listing` for the
  model's status and state, with a `GdkKeymap` from `gdk::Display::map_keycode`), rebuilt when the model changes and the
  listing, the search or whether the include line is there differ from what the rows were built from (`Listing` compares
  by value). The rebuild keeps the place on the page (`widgets::Place`, also used by the `WorkspaceMap`): before the
  rows go, it notes the scroll position and where the focused widget is in the page's content, and takes the focus off
  (a focused widget that is removed makes GTK move the focus to the next one of the window, which scrolls the page
  there); after, it gives the focus to the row of the same binding (or the next one) and, in a handler of the frame
  clock's `layout` signal that runs after the window's, scrolls so that row is where the old one was, or to the old
  position after a removal. Several rebuilds before the next frame (the model says it changed when a change is queued
  and when it is applied) share the place taken first. A row (`row.rs`) is an activatable `ListBoxRow` with one line:
  what the binding does (`Row::description`, else the command) and the keycaps, between them only a warning sign (not in
  effect), a lock (`locked_reason`) or the ↶ button (`bindings::edit::restore`), the reasons as tooltips and accessible
  descriptions. Activating a row opens the `Editor` dialog for it, a modal `gtk::Window` with the keys, the line that
  says whether they are free, the clashes, the action, the details (`Folding`) and _Remove_ / _Back to Your Config's
  Binding_ / _Save_; their changes store the list `bindings::edit` makes (`Model::set` of `shortcuts.bindings`). A
  binding that isn't `Row::editable` opens it read only, with a button to the setting that owns it (`owner`, opened
  through `Window::open_link`). The binding of another page's setting (`RowKind::App`, `RowKind::Feature`) shows only
  the key field: _Save_ and _Remove_ store what `bindings::owned::rekey` and `owned::remove` return
  (`shortcuts::store_changes`, which sets or resets each setting). The list leaves a `Finder` behind
  (`shortcuts::take_finder`), which the page view keeps: `PageView::point_to_binding` tints the row of the binding whose
  keys are a given setting (`owned::row_of`) like a link's, focuses it and scrolls it to the middle of the page, looking
  it up and centering it again on each frame until it stays put (the rows above a page just built still change height,
  and the list may be built again), for the window's `show-binding` action (`widgets::show_binding`). Its key field
  listens with an `EventControllerKey` in the capture phase and asks for every key
  (`gdk::Toplevel::inhibit_system_shortcuts`) while it does, taking the keysym of the key's first level in the event's
  layout, so Shift+1 is `Shift+1` as sway's raw keysyms see it; the modifiers held meanwhile list the keys taken with
  them. The apps it offers are `gio::AppInfo::all()` with the field codes of their command lines left out. The list item
  has no row; a media key switch has what its keys clash with below it, and the switch of its on-screen display the note
  of `shortcuts/osd.rs` below it (`swayosd::server`, read again on each change of the model, when the note is mapped and
  when the window becomes active). The cheat sheet (`sheet.rs`) is a `Sheet` of the rows in effect in the page's groups,
  drawn by one `gtk::PrintOperation` in points for both entries of the menu: `PrintDialog` to print, `Export` for the
  PDF, into a new hidden file next to the one picked in a `gtk::FileDialog` that is then renamed over it. `begin-print`
  lays the blocks out with Pango (pangocairo draws them) and `paginate` puts them in two columns per page, keeping a
  heading with its first line; `balanced` shortens the columns of a one-page sheet.
- **Touchpad gestures** (`shortcuts/gestures.rs`, `gesture_dialog.rs`): a section after the shortcuts with a
  `GestureList`: the line that offers the suggested swipes (`bindings::gestures::add_suggested`) while no gesture is in
  effect, a `ListBox` of the rows of `Model::gestures` (the core's `GestureListing`) rebuilt when it or whether the
  include line is there changes, and _Add Gesture…_. A row shows what the gesture does and the gesture in words, a lock
  (`GestureRow::lock`) and the ↶ button (`gestures::restore`). The `GestureDialog` has drop-downs of the type, the
  fingers of its range and the directions that fit it, the `ActionPicker` the shortcut dialog uses too, the line that
  says which gesture it takes the place of, and stores through `gestures::save` and `gestures::remove`.
- **Screenshots & Clipboard page** (`crates/gui/src/widgets/capture.rs`): rows from the registry, with the page's parts
  through `page_view/parts.rs`. A row of keys shows the keys of its binding (`owned::row_of`) as keycaps with a chevron
  on a flat button in place of its text field (`key_link`); the button, which takes the focus, and its list item, which
  is activatable but not focusable, open the binding on Keyboard Shortcuts (`widgets::show_binding`). Below it, the
  clashes of its `RowKind::Feature` row in `Model::bindings`. Below the switches: the missing programs and their
  packages (`capture::tools`), the launcher, recorder and editor in use; below a file name, the next name (every second
  while on screen); below the history, the password note, the user's own history (`clipboard::own_history`, or a foreign
  watcher) and _Clear History…_ after a question, with whether it worked below it; below the recording switch, while
  `record::running` finds a recording (looked for every two seconds while on screen), _Stop_, which runs
  `sway-things record --stop` and says below itself why that failed. The history's watcher follows its switch and size
  through the model's `Op::AfterChange`. Its footer names `50-bindings.conf` and `80-hooks.conf`.
- **Brightness & Night Light page** (`crates/gui/src/widgets/brightness.rs`, `night_light.rs`): `PageView` starts the
  page with a "Brightness" section (`brightness::panel`), then the night light's rows from the registry with its parts
  through `page_view/parts.rs`. The panel builds a row for the screen's backlight and one for the keyboard light from
  `brightness::devices` (`panel_for` takes another sysfs root and logind for the tests), sends through `Logind` one
  request at a time (the newest value waits) and reads sysfs every second while on screen, a slider moved in the last
  1.5 s keeping its place; both reads run in `gio::spawn_blocking`. Each time it is mapped, the look for external
  displays and DDC/CI access, `ddc::detect` and `ddc::get` run there too; a monitor's slider sends `ddc::set` 0.5 s
  after it stood still. The notes below the night light's switch rebuild only when what they say changes, and walk the
  switch's list to show the rows of the schedule chosen and lock them while a night light of the user's runs (every
  three seconds while on screen, and at each change of the model). The tool follows the settings through the model's
  `Op::AfterChange`; the notes show why it didn't start (`Model::connect_followed`) while the settings are those it
  followed. Its footer names `80-hooks.conf`.
- **Displays page** (`crates/gui/src/widgets/displays/`): `PageView` starts the page with an `Arrangement` section, a
  `Canvas` of toggle buttons (a tile per output, placed in `size_allocate` by the layout scaled to fit with `View`, the
  dragged one drawn last, and two guide lines as widgets in the accent) with a `GestureDrag` in the capture phase, so a
  press that moves becomes a drag instead of a click. Snapping, settling, the slot between two outputs (`slot_at`,
  `insert`) and moving the layout to 0,0 come from `outputs::layout`; after a drop the tiles slide to their places in a
  tick callback (200 ms, eased; not with `gtk-enable-animations` off), and so do the others when a dragged tile comes
  over a slot or leaves it (the drag keeps where `place` would put them, worked out only when the slot changes). The
  picked tile has a grip in its corner: dragging it projects the movement onto the tile's diagonal, so the tile keeps
  its proportions, and stores the scale on release; a drop stores the position of every output that is on
  (`Model::set`), shows the dropped layout until sway reports it or for three seconds, and keeps the arrangement before
  it for Ctrl+Z (on the whole page). While a risky change waits, the tiles can be picked but not moved
  (`Canvas::set_locked`), and a trial that changes a display's size has the others follow it at once: the canvas works
  out the flowed layout against the one before the trial and sends their new places with `Applier::move_along`, which
  records how to put them back in the trial's undo and stores them on Keep (`Pending::along`); `Applier::try_risky_all`
  gives a display that is switched on a place right of the others in the same trial. Revert puts back everything that
  changed. When outputs' sizes change with what is stored for them, the layout flows so that what touched still touches
  (`outputs::layout::reflow`, for one output or several, like a scale for all of them); the layout to compare with is
  held while the model is busy or a risky change waits, and for up to three seconds until what is stored catches up with
  sway's report, so a change from elsewhere (`swaymsg`) moves nothing. An `OutputPicker` before the rows of the outputs
  picks the output they are for (`SettingRow::set_device`), and the mode row has two drop-downs whose entries follow the
  output: the resolutions (`SettingRow::set_choices`, each a whole mode) and beside it the refresh rates of that
  resolution (`SettingRow::add_control`), each a whole mode as sway reports it, so no rate is rounded. The model keeps
  an `OutputWatch` like the `DeviceWatch`, and gives the rows the outputs as `Known`, so a value nothing sets shows what
  sway chose. _Identify_ shows each output's number on it for three seconds: a window per output on the overlay layer of
  `wlr-layer-shell` (gtk4-layer-shell), on the GDK monitor whose connector is the output's name, taking no keyboard and
  no input region; the tiles are outlined in the accent meanwhile. Without `wlr-layer-shell` (not sway) the button can't
  be pressed and says why.
- **Apps & Autostart page** (`crates/gui/src/widgets/apps/`): the default app, terminal and launcher rows are drop-downs
  of the installed apps, drawn with their icons by factories of their own (the open list adds a line below an item, such
  as where the default comes from). The installed apps and the icon of each program they run come from
  `crates/gui/src/apps.rs`, read once at startup in `gio::spawn_blocking` while the model loads (`apps::preload`),
  before the window is built. Their choices follow the model (`SettingRow::set_choices`, from `apps::below`): the first
  item, no choice, is named after the app or command in effect without one, which isn't offered twice. The note below a
  row says only what goes wrong. A choice of the terminal or launcher, and its reset, go through `apps::choose`, which
  `apps::follow` gives the row to store with (`SettingRow::store_with`): it stores what `bindings::owned::choose`
  returns, so the choice takes over the binding that opens it already. The keys of the terminal and launcher use the key
  rows of Screenshots & Clipboard (`capture::follow`). The `AutostartList` (`apps/autostart.rs`), above the runner's row
  in the "Autostart" section, puts Sway Things' entries, the XDG autostart entries and the user's `exec` lines in one
  section list (`widgets::list`) and the entries that don't start in this session in a second one that unfolds, a line
  each, rebuilt when the model changes; its switches change `autostart.entries` and `autostart.hidden` item by item
  (`Model::list`, `Model::set`). A click on a line opens its details (`apps/dialogs.rs`), where _Remove_ changes
  `autostart.entries` and _Start Now_ starts the entry (`Model::start_autostart`, whose queue has the core start it:
  `sessions_mut().autostart()`, an `autostart::StartNow`); _Add App…_ and the command it asks for use the Network page's
  `Dialog`. The two lists have no rows of their own.
- **XKB options** (`crates/gui/src/widgets/xkb_options.rs`): below the options row, drop-downs for what Caps Lock does
  (`ctrl:nocaps`, `caps:escape`, `caps:swapescape`, `caps:none`), the Compose key (`compose:`) and the layout switching
  shortcut (`grp:`), a switch for `ctrl:swap_lalt_lctl`, and the `OptionBrowser`: every option of the rules by group,
  with a search (exotic ones only in search results), check buttons, and radio buttons with _None_ for groups whose
  options exclude each other. Each changes the one options list through the row, so each change goes through the safety
  net, and options they don't know stay as they are.
- **Live pages** (`crates/gui/src/widgets/bluetooth/`, `network/`, `sound/`): Bluetooth, Network and Sound show state
  that a service owns (BlueZ, NetworkManager, the sound server), not settings, so they aren't built from the registry.
  `widgets::build_page` (`pages.rs`, the one exhaustive `match` over the pages that builds every page, so a new page
  can't be forgotten) builds each one around a handle from the core ([Backends](Backends.md)) at the endpoint the
  window's `Services` name (the About section reads the system details there too; a test points one at a stand-in with
  `Window::use_network_bus` and its siblings), hands it the one preference it follows (`app.bluetooth_search`,
  `app.wifi_search`, `app.sound_above_100`) and puts its _Advanced…_ button, which starts the specialist tool, in the
  page header. Each page follows the service's change stream on the main loop (`glib::spawn_future_local`, holding the
  page by a `WeakRef`), reads a new snapshot at most every 200 ms (Sound 100 ms, `live::follow_changes`) and updates its
  rows in place; the tasks end in `dispose`. What such a page shares is in `widgets/live.rs`, and a new one starts from
  it: `on_screen` and `follow_screen` say whether the user sees the page (a window on a hidden workspace is suspended,
  but still mapped) for every timer, search and stream that only runs then, `Reader` lets one read run at a time and
  reads once more if asked meanwhile, and `Works` knows what runs on which row and whether it was canceled, a mark that
  ends with the work. Power & Battery (`power/`) is built the same way around `power::PowerProfiles` and `power::Upower`
  (100 ms, no _Advanced…_ button): a battery's rows are kept by its UPower object and updated in place, so a switch
  keeps its focus. Lock Screen (`LockScreenPage`, in `power/` too) has rows from the registry instead, like Region &
  Time: the Lock and Turn Off section (`power/idle.rs`) builds a `SettingRow` per idle setting, which `build_page` hands
  to the view for search, the indicators and the page's reset; below the switch, notes like the night light's say
  whether swayidle runs, why not, or that the user's config starts one, and lock the rows meanwhile. The Style section
  (`power/lock_screen.rs`) does the same for the look and shows the custom rows only while _Custom_ is chosen; its
  preview (`power/preview.rs`) is a `gtk::DrawingArea` that draws the core's `lock_screen::Look` with cairo (the picture
  read off the main loop at a third of a screen's width, swaylock-effects' blur as a small copy drawn large, the blurred
  screen's with `lock_screen::blurred`, kept until the picture or the strength changes), and _Lock Now to Try_ runs
  `lock_screen::lock_with` on the look of the model. Bluetooth follows UPower's changes too and, while the snapshot says
  `ChargeSource::Kernel` (no UPower, and a paired device connected or a device's battery among the kernel's power
  supplies, which report nothing), reads a snapshot every 30 s; `bluetooth/rows.rs` turns a battery into the row's text
  and icon. The sections, rows and hints are the shared ones of `widgets/list.rs` (the messages of every page are
  `widgets/message.rs`, every command or line to copy a `widgets::CopyBlock`), the forget dialog is
  `live::confirm_forget`, a dialog that answers with a value is `widgets::dialog::Dialog` (Escape in any window of its
  own is `dialog::on_escape`), and `window::live_view` puts each page under its title with its _Advanced…_ button.
  Bluetooth and Network search only while the page is on screen and the radio is on, or after _Search_ with the
  preference set to manual. Their dialogs (`dialogs.rs`) take the pairing agent's and the secret agent's questions
  (Wi-Fi passwords, a VPN plugin's fields, the steps of an OpenConnect sign-in), renaming, passwords, hidden networks
  and forgetting. Device, network and app names are untrusted and only ever set as plain label text. The tests run the
  pages against the stand-ins of `bluetooth::stand_in`, `network::stand_in` and `sound::stand_in`.
- **Printers page** (`crates/gui/src/widgets/printers/`; its rows in `rows.rs`, what they do in `actions.rs`, the
  dialogs for adding and removing a printer in `dialogs.rs`, its details in `details.rs` with the default options in
  `defaults.rs`, the ink and toner bars in `supplies.rs`): live like the pages above, but CUPS has no change stream to
  follow, so it reads a snapshot every 2 s while it is on screen (`live::on_screen`), at once when it comes on screen,
  and after each action ([Backends](Backends.md)). `window::live_view` puts it under its title with its _Advanced…_
  button (system-config-printer, else CUPS's web interface), and its sections, rows and hints are those of
  `widgets/list.rs`. Printer names, models, locations, job titles and owners are only ever set as plain label text. The
  tests run it against the stand-ins of `printers::stand_in`.
- **Notifications page** (`crates/gui/src/widgets/notifications.rs`): the Do Not Disturb section's panel (the switch,
  the daemon that runs and what started it, _Send Test Notification_ and the notes with what to do) and the checklist
  (`Checklist`) below the row of swaync's widgets. `notification_panel.rs` has the picture of swaync's panel
  (`SmallDesktop`, from the core's `notifications::look`) and the divided `Checklist` that stores both lists of buttons;
  the row of those that fold out isn't shown, and links to it lead to the list. The section's panel reads the daemon
  through `Model::daemon_bus` on each change it reports (`live::follow_changes`), every three seconds while on screen
  (`live::on_screen`) and after every change of the settings, one read at a time (`live::Reader`), and tells the page
  which daemon it is about, so only that daemon's sections show
  ([Notifications](Backends-Session-Tools.md#notifications)).
- **Bar page** (`crates/gui/src/widgets/bar/`): its parts share a `Ctx` while the page is built (the model and the steps
  Ctrl+Z takes back, each the values of the settings it changed before). What the page reads of files is the model's bar
  part (`Model::bar`, a `BarController` in `crates/gui/src/model/bar.rs`): the module definitions in `bar.jsonc`, the
  user's own stylesheet, the bars of the user's sway config (`bar::takeover::bars`), where their waybar config is and
  whether waybar is installed are read in `gio::spawn_blocking` once the page is built and after every change of the
  model (`BarController::follow`, one read at a time, another after it if the model changed meanwhile), kept, and the
  model says it changed when a read found something else. The parts and the actions read what is kept, never the files;
  a change of the module definitions made on the page is kept at once (`BarController::set_modules`), before it is
  written. On a `changed` the preview, the lanes and the looks take the kept module definitions and stylesheet once,
  through `Ctx::shown_modules` and `Ctx::shown_user_css`, and hand them to `BarController::preview_css` and
  `BarController::preset_css`, with the stylesheets confined last (`Ctx::scoped`, a `bar::preview::Scoped`). The box of
  how the bar runs (`status.rs`) reads what it shows besides the settings in one `gio::spawn_blocking` per update
  (`Reads`: the running waybars, what starts waybar, the swaybars of the user's config, the handover's commands, the
  bar's last problem, `PATH`). Another bar as a whole waits to be kept in the model (`BarController::try_out`,
  `model/bar_trial.rs`), so it outlives the page: it looks twice a second off the main loop whether waybar runs or sway
  has the swaybar, and goes back by itself. One that can't show yet is stored with `BarController::replace`, without a
  question. The window's banner follows it (`keep.rs`). Its check of waybar's log stays on the main context: it looks at
  the modification time and reads the log of our own launcher, a few lines, twice a second only while a new bar waits to
  be kept. Whether a module can work here (a battery, a program in `$PATH`, …) and which programs the templates miss is
  checked once per build of the page, off the main loop (`bar::catalog::Present::check` in `gio::spawn_blocking`); until
  it returns everything counts as there, then the preview, the lanes and the looks draw again (`follow_present`), and
  the picker asks `Ctx::present`. Above the rows (`parts::before_rows`) the preview, which the page keeps in view
  (`Before::pinned`, a `sway_things_ui::Pinned` around it and the body; `preview.rs`: for waybar, `mimic.rs` builds the
  widgets waybar builds, with its names and classes, a `widget` node per module from a `Box` subclass and a label that
  can be turned (`TurnedLabel`; GTK 4's own can't), and draws them with the stylesheet waybar gets, ours and the user's
  own, confined to the preview by `bar::preview` and loaded above the user's `gtk.css` after a rule that unsets every
  property; for swaybar a CSS provider of its own from the look, `bar::style::preview`; over the wallpaper of the
  Wallpaper page, drawn from a scaled copy read off the main loop; its text summary is the accessible description; on a
  `changed` it loads a stylesheet only when its text changed, since that restyles the window, and builds the items again
  only when what they are built from changed: the names, the definitions, the stylesheets and the bar program) and the
  card of the bar program (`backend.rs`: its state in one line, the dialog that sets up a bar and says what the choice
  does (`setup.rs`), the one that goes back to an earlier bar (`earlier.rs`: the history read in `gio::spawn_blocking`,
  a `sway_things_ui::PictureRow` per bar, and the pictures after the rows, one per turn of the main loop, made as the
  looks' cards are, with all rules in one provider; _Restore_ goes through `setup::set_up`), what became of the last one
  (`outcome.rs`), and in _Details_ how the bar runs, `status.rs`, read again every three seconds while shown and built
  again only where something changed, so the focus and the scroll position stay). `bar::shown_while_it_matters` hides a
  row while what its setting depends on is set otherwise, and `PageView::row_or_cause` leads a link to the row that
  decides it. The rows of the bar program and the item lists are built but not shown (`parts::is_hidden`); their widgets
  stand for them in deep links (`parts::anchors`). In their place the lanes (`lanes.rs`, and in `lanes/` what they draw,
  the drag, the menus, the folds, the focus and the changes): three `ListBox`es side by side, the same width each; a row
  is dragged (`DragSource` with the lane and place, `DropTarget` on the lane, and a `Room` where it lands), moved with
  Alt and the arrows, or from its ⋯ menu; the focus follows a moved row, a move is announced, and a removal shows a note
  with _Undo_ (`note.rs`). A folded lane or group hides its list; what is folded is kept with the collapsed sections
  (`Model::set_collapsed`), and `lanes::folding::Folding` holds what a drag or _Find an Item_ opens for the moment,
  which is never stored. _Add Item…_ opens the picker (`picker.rs`: a search, the catalog and the templates by category,
  badges for what is missing). An item's dialog (`dialog.rs`) has basic rows per item that fill in the advanced form: a
  field per option of the catalog, numbers checked against their range, drop-downs with waybar's default first, and the
  options the catalog doesn't know (or a value of another type, like `"interval": "once"`) as JSON; a command of the
  user's has its own rows (`script.rs`) with _Test_, which runs it off the main loop. Above the height the sizes, above
  the colors the looks as cards (`presets.rs`: each card's bar is `mimic::mini_bar` of the first items, with the look's
  stylesheet from `Model::bar_preset_css` confined to a class of its own in one provider, loaded again only when its
  text changed, at real size, scaled down by a CSS `transform` and cut to the card), below the text color its contrast,
  below the status command the files (`files.rs`). Module and file names, the user's config lines, Waybar's options and
  a command's output are only ever set as plain label text.
- **Workspaces page** (`crates/gui/src/widgets/workspaces.rs`): below the rows of `workspaces.placement`,
  `workspaces.order` and `workspaces.count`, a map (`Places`) with a screen per display that takes workspaces, holding
  the numbers the placement rule gives it (`DisplaysController::placement`). A click on a number sends it to the next
  display, a drag onto another one puts it there; either makes the placement fixed for this combination
  (`DisplaysController::fix_placement`), and once the rule changed with it, a `Note` undoes both, see
  [Outputs](Outputs.md#workspace-placement). While a change is stored, the map isn't updated, or the number would glide
  back for a moment. While sway places the workspaces itself, the map is hidden. Below each switch of the Keys section
  (`workspace_keys.rs`): the clashes of its `RowKind::Fixed` rows in `Model::bindings` (`capture::clashes`), and while
  it is on and an XKB option in effect switches the layout with Ctrl+Shift (`outputs::keys::ctrl_shift_switch`, for
  every keyboard and each one connected), a note naming the option.
- **Cursor & Tablet and Apps Look & Feel** (`crates/gui/src/widgets/cursor.rs`, `look.rs`): rows from the registry with
  page parts that `PageView` adds: drop-downs of the installed cursor themes (each with its arrow) and of the sizes the
  picked theme ships, of the screens a tablet or touchscreen can map to (following the outputs), of the installed GTK
  themes and of the icon themes (each with a few of its icons); notes at the top of Apps Look & Feel when GSettings has
  no `org.gnome.desktop.interface` or no Settings portal reports the style
  ([GSettings](Backends-Desktop-Integration.md#gsettings)), and when the session didn't read Sway Things' environment.d
  file (`environment::note`). The looks of Qt apps that no Qt can load are insensitive in their drop-down with the
  packages they need (`SettingRow::mark_unavailable`, shared with the output chooser of the Environment page); below the
  row (`look::below`), the command that installs the look in use, or which Qt alone loads it, and a button that opens
  qt6ct, qt5ct or Kvantum Manager. The installed themes, the looks of Qt apps and the arrow of each cursor theme come
  from `crates/gui/src/themes.rs`, read once at startup in `gio::spawn_blocking` while the model loads
  (`themes::preload`), before the window is built; the rows and indicators that name a theme take its title from there
  too.
