# UI Components

How the GUI's parts look and which helper draws them. Read it before building a page or a custom part of one: reuse a
component, follow a construction kit, and keep the foundations. The [UX Concept](UX-Concept.md) says how the app
behaves; the [UI Architecture](UI-Architecture.md) how the code is laid out.

The look, with its colors, sizes and components, is in `crates/ui`. The building blocks of the pages are in
`crates/gui/src/widgets/` with `crates/gui/src/style.css`, which takes every color from the look's tokens.

## Foundations

| Foundation | Rule |
| --- | --- |
| Corner radius | 6 px for small parts (tiles on a canvas, keycaps), 8 px for inner boxes and icon tiles, 10 px for every frame, card, list and note, a pill (`999px`) for badges and chips. Exceptions: the Identify overlay (18 px) and an inner radius derived from its frame (a 6 px tile with a 2 px border gets 4 px) |
| Tint of a small box | 6 % of the text color (`alpha(currentColor, 0.06)`); canvases, stages and compact cards 4 % |
| Secondary text | `style::DIM` (`.st-dim`, the token `--st-dim`) at full size, never a smaller font or GTK's `.caption` or `.dim-label` (too faint for 4.5:1). Only the monospace sway directive under a row's title is smaller (0.85 em) |
| Signs | never colored text: a [message](#messages) puts its sign in the color of its kind, on the first line of the text, and the text in the normal color. The one exception is “Not installed” at the end of a row of Helper Programs, which is amber (`--st-code-number`) |
| Text that wraps | `text::wrapped`, `text::dim`, `text::styled`, or `text::wrap` and `text::wrap_centered` on a label of its own: aligned to the start (or centered), wrapping also within long words such as paths |
| Heading above a list | `list::heading_label` (or `list::heading` with the space around it): bold, as written, never in capitals |
| Title inside a card or tile | GTK's `.heading` |
| What folds | `sway_things_ui::Folding`: a title that is a button, with a chevron right after it that turns, and what it folds below. `Folding::section` for a section of a page, `Folding::new` for details inside a card, lighter and folded at first. Never GTK's expander with its arrow in front |
| Lines in a card | between two rows only, and they end before the edges of the card. A row whose content is hidden is gone with its line (`list::list_row`) |
| Selection mark | an inset 2 px ring in the accent (`box-shadow: inset 0 0 0 2px var(--st-accent)`) on every chooser: window presets, bar looks, the displays of the Wallpaper page, the picked display tile, the listening shortcut field. Pictures use the ring of `tile::tile`. Where the state needs words, a [badge](#one-component-each) says it too (the bar look _In use_) |

## One component each

| Component | Helper | Options |
| --- | --- | --- |
| Message | `message::new`, `message::framed` and the rest of [the family](#messages) | a kind and a placement: inline, or on a page |
| Banner above the page | `banners::Banners` | the library's `Message` (`Placement::Banner`): a problem (Error), the include status (Info), the safety net (Warning), the reload (Info) |
| Note with _Undo_ | `note::Note` | made with the part of the page it is about and what takes the change back; `show` says what happened over the bottom of the page for ten seconds. `note::not_while_risky` greys out what would show one while a risky change waits |
| Status icon | `sway_things_ui::sign` (`message::icon`, `message::set_icon`) | the sign of a kind alone, centered on its line; decoration unless it gets a tooltip and an accessible label |
| Badge | `sway_things_ui::badge::badge` | a `Look`: outline, attention (warning outline and icon), accent (a hint for the moment, such as what a drop does), or on a picture (opaque, so it can be read on any); an optional icon |
| Note under a row | a setting row's own note in its text column; a page's notes in `message::notes` below the row | plain secondary text or messages; the row of the notes shows only while they say something |
| Empty state | `placeholder::new`, `placeholder::failed` | a large icon, what is missing and what to do about it, in place of a page's content or of a list; `failed` with the error sign for what can't be read; `set` changes what it says, `add_command` puts a command that helps below it, `replace_in` leaves one that says the same in place |
| Framed list | `list::section_list`, `list::section` | regular rows (12 / 16 px), or compact ones (6 / 12 px) with `list::compact` for pickers in dialogs |
| Row of a list | `Row::item`, `rows::plain_row`, `list::row` | see [Item row](#item-row); `Row::new` for one that isn't a thing but something to set, with `Row::set_below` for more over its whole width, such as a command |
| What a missing program needs | `widgets/missing.rs`, `widgets/install.rs` | `missing::above` for the rows of a section, `missing::for_setting` for a part without rows, `install::parts` for the command alone; a `SettingRow` shows its own |
| Leading icon of a row | `sway_things_ui::icon_tile`, `icon_tile::tile_with` for a `Glyph` | a 32 px tile with 8 px corners and a 16 px icon; app icons are drawn at 32 px without a tile |
| ⋮ menu | `menu::Menu` | items with `item`, or own buttons with `add`; `menu::style_item` styles an item of another popover |
| Fields | `fields::framed`, `fields::boxed`, `fields::search`, `fields::password`, `fields::drop_down`, `fields::searched_drop_down` | an entry, a number, a search, a password and a drop-down of GTK in the frame of the library. `fields::labeled` puts the label above one for a form |
| Tabs | `sway_things_ui::tabs`, `tabs::with_actions` | with buttons for the tab shown, `with_actions`: the buttons at the end of the row of tabs, below the tabs at the start when the row is too narrow (a `RowLayout` with `set_below_at_start`) |
| Text to copy | `CopyBlock` | command or line; the welcome screen keeps its labeled _Copy_ |
| How to install something | `message::install`, `message::install_parts` | a message, or its parts for a note: the page's sentence, where to get what isn't packaged, and the command or NixOS line to copy ([Backends](Backends.md#installing-what-is-missing)) |
| Open in Editor | `editor::button` | opens a file at a line in the user's editor; a failure goes to the banner for problems |
| Code view | `sway_things_ui::Code` | a file or what a program printed, with the path on the edge and the copy button in the corner; `copy_block::copy_names` names the button |
| Pickers | `pickers::ColorPick`, `pickers::FontPick`, `pickers::date_picker`, `pickers::time` | those of the library with their names, the ready colors and the color from the screen. Showing the value again that a picker already has does nothing, so a drag isn't disturbed |
| Question | `dialog::confirm`, `dialog::is_confirmed`, `dialog::tell` | over the window of a widget, with the weight of the answer |
| What went wrong with a row | `problem::Problem` | unfolds below the row, stays until the next try or ✕, and can hold a command that does the same |
| Text with verbatim parts | `text::wrapped`, `text::dim`, `verbatim::label`, `verbatim::set`, `list::set_rich_hint` | a `Rich` text from `trf_rich`, `tr_rich` or `Text::rich`: paths, commands and variable names in monospace, set as Pango attributes on plain text, never as markup. Every message, `dialog::text`, `Placeholder` and the notes of setting rows take one |

A setting row's reset, _This machine only_ and ⋮ are small flat buttons (square, 12 px icons) on the title's line, shown
only when they apply; the line is 28 px tall without them, so nothing moves when they fade in (`fades_in`) and the
control ends at the row's edge.

The page footer is a widget of its own. The title of a page (`PageHeader`), the row of a setting (`Row`) and the row of
settings that belong together (`Group`) are the library's.

## Controls that wait

`crates/ui` holds the components of the app's own look. `just gallery` shows them in every state. A new component
[starts there](UI-Gallery.md#from-the-idea-to-the-page) before a page uses it.

- **Switch** (`sway_things_ui::Switch`): works like `gtk::Switch`, with `active` for what the user wants and `state` for
  what the system confirmed. A handler of `state-set` that returns `Propagation::Stop` answers later with `set_state`,
  also after a failure, with the old value. Until then the knob is a ring that turns in the center, and `state` keeps
  the old value, so the switch never looks on before it is. A click meanwhile asks for the opposite: the page cancels
  the work, or takes it back once it ends.
- **Button** (`WaitButton`): `begin` puts the ring in the label's place, `finish` opens it into the label of the result.
  It keeps its width while it waits and can be clicked, to cancel.
- **An answer within 120 ms** shows no ring. Without animations three dots stand in its place, on a switch in the knob.
- **Every wait ends:** the page answers on success, on an error and when the service goes away.
- **Screen readers** hear that the control is busy.
- **The ring alone** (`Busy`) stands beside a text that names what is being done.

### Controls that show their change

A control changes its shape instead of being swapped for another one. All of them jump without animations.

- **Check box** (`Check`): the tick draws itself and runs out the same way. `Check::alone` has no text beside it, such
  as on the corner of a picture.
- **The row of a setting** (`Row`): its name with small buttons beside it, what it does, the line of a config file, a
  note, badges, and its control at the end, below the texts where it is narrow (`RowLayout`). `set_problem` unfolds what
  went wrong below it. `Row::item` is the row of a thing in a list: its name and its state stay on a line each, its
  controls stay beside them, and `add_lead` puts its icon in front.
- **Settings that belong together** (`Group`): one row with their values, as a text or as samples of their colors. The
  text wraps where there is no room. A click unfolds their rows.
- **Ink** (`Ink`): how much is left, in the color of the ink, lying or standing. One that isn't known is empty.
- **Radio button** (`Radio`): one of a group, of which exactly one is on. The arrow keys only go from one to the next,
  Space or Enter picks.
- **Pressed button** (`Toggle`): a picture that stays pressed while it is on, such as _Mute_ beside a volume.
- **One of two or three** (`Segments`) and **tabs** (`tabs`): one highlight, or one line, stretches over to the next
  one. `show` shows what is set, also none of them, and `pick` is a click. The page of a tab (`Pages`) fades out before
  the next one fades in, and the height glides along. If the next page ends below the visible area, the area scrolls
  along until all of it shows, with the tabs and their heading always in view. With `Pages::set_still` the area and the
  tabs stay where they are instead, and a lower page leaves room below it. `Pages::renew` does the same for a page whose
  rows stay but say something else, such as for another device. `Segments::tabs` are tabs that come and go
  (`set_names`), and `set_more` puts those that have no room into a menu at the end; the picked one is always there. In
  `Segments::new` the options and the menu share the room that is left, tabs keep their widths.
- **Number** (`number`): a field with _less_ and _more_ side by side at its end. They go on while they are held and stop
  at the limits. The arrow keys and scrolling work as in GTK's field, so Tab stops only there.
- **A short number** (`Disc`): what is seen of it is in the middle of the disc, whatever the font. The number of a
  display has it on every page.
- **Amount and progress** (`Meter`): the text travels on a tag from one edge at 0 to the other at 100.
- **Password** (`Password`): dots that pop in, glide along with the text and are counted at the end. Toward an edge they
  get smaller, step by step with how many more are behind it. The text stays in GTK's own entry with its protected
  memory. Only its length is read. When the eye opens, the dots fade out and the letters fade in. `set_needed` shows a
  small ring for each character that is still missing, exactly where its dot will be. The page says it in words too, as
  screen readers don't hear the rings. While the letters show, the rings come right after them.
- **What folds** (`Folding`): the chevron turns while the content unfolds. Where a link or a choice of the user leads
  into it, `set_open_at_once` opens it without a movement.
- **What opens below the visible area** (`Unfold`, so sections, groups and messages too): the area scrolls along until
  all of it shows, with what it belongs to always in view. If that is out of view, the area stays where the user is. It
  cuts off what sticks out only while it moves, so the ring of a focused button at its edge shows in full.
- **Everything to type in** (`Field`): once it has the focus, an outline closes around it. Texts, numbers, passwords,
  searches, times and names share it. While what is typed is wrong, the outline goes around the red edge.
- **Enter in a field** takes what was typed: the outline opens again and the cursor goes. The focus stays, so Tab goes
  on from there, and the next key or a click brings both back. What is wrong isn't taken.
- **Sidebar** (`Sidebar`): the pages of the app beside the one that is shown. In a narrow window a column with the icon
  of each group stays. A click on one spreads the column out into the whole list, over the page: the icon keeps its
  place as the heading of its group, unless the pages below it wouldn't fit. The glass does the same and becomes the
  search field. A page, a second click, a click beside the list or Escape goes back to the icons.
- **A list to go through** (`Sidebar`): the arrow keys only move the focus. Enter or a click opens a page.
- **The page beside it** (`Scene`): the new page shows through a picture of the old one until only it is left. It has
  its place from the start, so a click finds it there, and the next page can come at any time. The sidebar keeps its
  list only while the page has the room it needs (`set_page_needs`). `Tab` goes to the marked page and then on to the
  page itself.
- **Everything to press**: when Tab reaches it, an outline comes closer until it is around it. Rows of a list have
  theirs inside and without a movement, as the arrow keys go through them quickly.
- **A drop-down** (`choices`): the text of the button fades into the new one, its width goes along, and the arrow turns
  while the list is open. The list opens with the focus on the choice in effect, so the arrow keys go on from there. The
  list is as wide as its longest text and opens to the side of the window that has more room, as a menu does with
  `open_inward`. `Swap` is that text alone, which the buttons of a color and of a font use too.
- **Choices with pictures** (`choices::previews`): a picture before each text, on the button and in the list, such as
  the arrow of a cursor theme. `choices::side_by_side` makes one of several. In the list all texts start at the same
  place, also that of a choice without a picture.
- **An option that comes and goes** (`Segments::offer`), such as a mode that only the device itself can choose: its room
  opens while the highlight goes there, and closes once it is left. The others keep their size.
- **Again and back** (`TurnButton`): the same button for both, with or without a text. The arrow turns once with each
  click, and with `set_works` as long as the work goes on. `set_there(false)` lets it finish its turn and fade away, for
  a reset that has nothing left to reset. A click doesn't give it the focus: the page would scroll when it goes.
- **Rows in an order** (`Reorder`): a row that is taken at its handle lifts and goes with the pointer, the others make
  room, and it settles where it is dropped. Alt+↑/↓ moves the row with the focus. The app hears of a move once the row
  has arrived, at the latest when the next one is taken or the list goes off screen. A row is highlighted under the
  pointer and keeps that shape while it is carried. From one list to another one, `reorder::drag_picture` lets the
  pointer carry the whole part as a lifted card, and a `Room` lets the others make room for it, so everything stands as
  it will after the drop. Where it came from closes. What is dragged is a `Dragged`, not a text, which every text field
  would take. Rows of a `ListBox` get the same look with the class `st-movable`.
- **Some of several, in an order** (`Checklist`): what is picked stands first and can be moved, the others wait below in
  the order they are offered. A click on a check box lets the row glide to the end of what is picked, or back. With
  `Checklist::divided`, a line with a name splits what is picked into two parts, and the rows move across it.
- **A small desktop** (`SmallDesktop`): a bar with a bell, two tiled windows and the notification panel over them, in
  the colors, corners, width and place it is given, with its widgets in their order. It slides or is there at once, its
  further buttons fold out, and a click beside it or `Esc` closes it. It never touches the real panel.
- **A keyboard** (`KeyPicture`): what is on its keys, as printed on them: Shift above, AltGr in the accent color at the
  right, accents that wait for the next letter in red, and a letter once, as the capital. It takes the keys with their
  places, so it knows no layout. It gets as wide as there is room, up to 780 px, and its texts with it. It is only
  looked at, and not mirrored from right to left. A key stays empty if no installed font has its character, and
  `missing` says which those are. `legend` is the line below it: a character in its color, then what the color means.
- **What is on which display** (`Places`): a screen for each display with small things on it, such as the numbers of
  workspaces. A click sends one to the next display, and it can be dragged to another one, which lights up. It glides
  there, and the others make room. All things are as big as the biggest one, and the screens go below each other where
  there is no room beside each other. The app says what is where with `show`, and hears of a move with `connect_moved`.
- **Slider** (`Slider`): the handle is a tag with the value on it, as on a bar, with the same room beside every value. A
  double click on the tag, Enter or the first digit makes it a field for any value. `set_mark` marks the default. The
  mark holds a handle that is dragged over it for 9 px, gets longer, and a ripple in the shape of the handle leaves it.
  After that the handle catches up with the pointer, so it never jumps and every step next to the mark can be reached.
  Keys and the wheel don't feel the mark and go one step at a time. The wheel needs the focus, like in a number's field
  (`wheel.rs`), so scrolling a page changes nothing on the way. `scroll_always` lifts that for volume and brightness.
  While the handle covers the mark, the mark looks out above and below it. A press on the handle moves nothing, and one
  beside it brings the handle to the pointer. `track.rs` follows the pointer for that, as GTK counts as if the handle
  had no width.
- **Icons** (`Glyph`): an eye that opens, a chevron that turns, a loudspeaker, a microphone, the strength of a Wi-Fi, a
  battery, recording, a reset, a plus that becomes a cross, a magnifying glass that becomes one too, and a pen that
  becomes a tick. `copy_button` draws a tick once something was copied.
- **What is said at once** (`announce`): the text for screen readers, such as “Copied”. Always use it instead of GTK's
  function of the same name, which ends the app when no accessibility service runs. Clippy checks that.
- **A text with links** (`linked`): the links are in the accent and underlined under the pointer, Tab goes from one to
  the next and Enter opens it. The caller gets what a link stands for; no browser opens.
- **A color** (`color_button` with a `ColorPicker`): ready colors, a field with a slider for the hue and one for how
  opaque it is, and the code to type or to copy, as Hex, RGB or HSL. Any of the three can be typed at any time, also
  `36f` or `47 116 208`. It changes the setting at once. The color from before is the small part beside the new one, and
  one click brings it back. All buttons and pickers write a color the same way, and the app remembers the one picked
  last (`color_picker::keep_format`). While the picker is open, the button only gets wider.
- **A color from the screen** (`loupe::pick`): a magnifying glass over pictures of all screens, ten or twenty times as
  large, with the color and its code below it. The wheel, the keys 1 and 2 or the bar at the bottom choose. The arrow
  keys go one pixel, ten with Shift. The caller takes the pictures and makes the windows, and
  `ColorPicker::set_from_screen` shows the button for it.
- **A font** (`font_button` with a `FontPicker`): each font in its own letters, which only the rows in view load, with
  its styles, its size and a sample. The arrow keys only go through the list. Enter or a click picks a font, which then
  has a tick, as in a drop-down. The sample keeps its height in every size and fades out where it goes on.
- **A date and a time** (`DatePicker`, `date::time`): GTK's calendar, which knows the first day of the week in every
  country, below a heading of our own. A click on the month shows all months, one on the year a list of years. Looking
  around doesn't change the date: only a click on a day, Space or Enter does. The picked day stays marked, also in grey
  at the edge of the month before or after it. After 23 comes 00.
- **A search** (`Search`): an outline closes around it once it has the focus, and its glass becomes the cross that
  clears it. It can go through examples of what can be found, once when it comes into view and again when the pointer
  comes to it. The rest is GTK's own search entry. `reveal` leads to a result: it brings the row to the middle of its
  page, or as close to it as the page goes, and lets it stand out for a moment. If the user scrolls, it stops.
- **A shortcut** (`Shortcut`): shows its keys, and waits for new ones after `listen`. Which keys count is up to the
  page.
- **A name to change** (`name::name`): the text ends at the row's edge beside a pen. A click on either makes it a field.
  Enter, or a click elsewhere, takes the name: a tick says so for a moment, and then the pen is back. Escape keeps the
  old name, without a tick.
- **An emoji** (`name::emoji_button`): opens GTK's list. A button below the list takes the emoji away, as does Delete on
  the button itself. Without an emoji it shows a faint face.
- **A picture from several** (`tile::tile` and `tile::picks_one` for a `gtk::FlowBox`): the picked one draws in and a
  ring closes around it. Tab and the arrow keys only go from one to the next, with a thin line around it. A click, Enter
  or Space picks. Two pictures are at least 12 px apart. With `tile::keep_shape` a picture grows with its place and
  keeps its shape. `tile::pick` marks one or none, and `tile::is_picked` tells.
- **A row of pictures** (`Shelf` around the `gtk::FlowBox`): one line that goes on sideways, however many there are. A
  touchpad, Shift and the wheel, and the arrow keys move it. A button at each end is there only while there is more that
  way, and goes on by what is seen. `bring` scrolls to a picture.
- **A row with a wide picture** (`PictureRow`): a thing in a list that is known by how it looks, such as a bar used
  before. The picture takes the whole width, with the name, a text and a button below it. The picture takes no clicks
  and no focus, and its place is there before it is drawn.
- **What stays in view** (`Pinned`): the head of a page, such as a preview, stays at the top while the rest scrolls away
  beneath it. It needs a background of its own. A head that takes more than a quarter of the page scrolls along. What
  gets the focus is never left behind it.
- **What opens over the page** (`appear`): menus and lists of choices fade in with a slight movement. A window of its
  own (`st-question`, `st-dialog`) fades in as a whole, where it is.

### What helps and asks

- **Tooltip** (`tip::tip`): a short name, and the keys that do the same. Those set with GTK's `set_tooltip_text` look
  the same. The style reaches every tooltip of the app, as GTK puts them beside the content of the window.
- **Keys** (`tip::keys`): the names of keys that are pressed together, each as a key.
- **Text of a file or a command** (`Code`): framed, with a button that copies all of it. For sway's config, JSON and
  CSS, comments, names, texts, numbers and variables have colors of their own, and the code of a color lies on that
  color. `set_title` says what it is, such as the path of the file. A command (`Language::Command`) has a faint `$`
  before it that isn't copied, wraps if it is long, and colors only its programs, texts and variables.
- **Nothing here yet** (`Empty`): a large icon, what is missing and what to do about it. `Empty::failed` has the sign of
  an error, and `Empty::loading` the ring while something is still read.
- **Question** (`ask::ask`): in a window of its own, only before something that can't be taken back. The button that
  does it is named after what it does. Its `Weight` says how much it warns: `Plain` (Enter does it), `Careful` (Enter
  cancels) or `Removes` (Enter cancels and the button is red). `ask::choose` has a button for each of several answers,
  and `ask::tell` says what a page has no place for, such as an import that has nothing to import. Pages use `confirm`,
  `is_confirmed` (for a task that goes on with the answer) and `tell` of `widgets/dialog.rs`.
- **Styled as GTK has them:** emoji chooser and header bar.

### Messages that unfold

A [message](#messages) that comes and goes unfolds from what it is about, with a soft surface in the color of its kind.
The text keeps the normal color.

- **At the row it is about** (`Placement::Row`): an error of one connection, device or setting unfolds below its row,
  never at one spot for the whole page. `Placement::Field` is the same for a field of a form.
- **It stays** until the next try, until it is no longer true or until the user closes it. It never goes by itself, as
  it may not have been read yet. Only a note (`Placement::Note`) about something that worked does.
- **A button** (`add_button`) only for a real next step, such as _Enter Password…_. There is no _Try Again_: the control
  that failed is right beside it.
- **Keep or Revert** (`Placement::Banner`, above the page) only if the change could take away what it takes to undo it:
  the screen, the keyboard, the pointer or the bar, also as part of a restore or an import. It asks a question. Nothing
  is saved yet, and without an answer the change goes back.
- **Undo** (`NotePlace`, over the bottom of the page) only if one click changed or removed several things, or something
  that no single control brings back: a palette, a look of the bar, an item of the bar, a page that was reset. It says
  what happened. All of it is saved already, and without a click it stays.
- **Neither** for everything else: the control itself or its ↺ takes the change back.
- **Never both:** a note goes when a risky change or a new bar begins to wait (`Model::asks_to_keep`). Until that is
  decided, what would offer an undo is greyed out and says why.
- **Several that close at once** get smaller one pixel after the other, so the page doesn't jump at the end.
- **Time that runs out** (`count_down`) shows as a line that gets shorter. The text says the seconds as well.
- **Screen readers** hear what `say` says, and the text describes the control given to `set_about`. When a message
  closes, the focus goes back to where it came from, and the page doesn't scroll.

## Messages

`sway_things_ui::Message` is the one family for everything that tells the user about a state: notes, hints, tips,
warnings, errors and what succeeded. A message has a kind and a placement; its sign and colors follow from the kind, its
surface and spacing from the placement. The pages take it from `crates/gui/src/widgets/message.rs`, which adds the texts
of the app: a `Rich` text with its verbatim parts, a label some code already has, a command to copy.

| Kind | Sign | Sign color | Use |
| --- | --- | --- | --- |
| Plain | none | — | a note; inline, the text is secondary |
| Info | `help-about-symbolic` (i) | the accent as ink on the background | what is so, such as which program a page is about |
| Tip | `dialog-information-symbolic` (a lightbulb in Adwaita) | the accent as ink | a hint the user can put away (`message::closable`) |
| Warning | `dialog-warning-symbolic` | the look's warning color | something keeps a setting from working |
| Error | `dialog-error-symbolic` | the look's error color | something failed |
| Success | `object-select-symbolic` | the look's success color | a check passed |

The accent's ink (`--st-ink`) is the accent made readable on the background.

| Placement | Helper | Look |
| --- | --- | --- |
| Inline (`Placement::Inline`) | `message::new`, `message::wrap` (a label of its own), `message::line` (with buttons), `message::inline` (blocks) | the sign and the text, 8 px apart, without a surface. `message::show_as` and `set_kind` switch the kind, for a hint that turns into an error |
| On a page (`Placement::Page`) | `message::framed`, `message::command` (a text and a command to copy) | a surface softly in the color of the kind, between the cards of the page |
| Below a row, below a field, above the page, over the bottom of the page | `problem::Problem`, `banners::Banners`, `note::Note` | see [Messages that unfold](#messages-that-unfold) |

Every placement shares one anatomy: the sign sits on the first line of the text, also when the text wraps; the content
follows (`Message::hold`); buttons end the message, centered on it (`add_button`), and a tip ends with ✕. On a surface
the buttons are smaller and let its color show through. What a message can hold besides a text is in
`sway_things_ui::blocks`:

- **Several parts:** `blocks`, one below the other.
- **Text:** `text::wrapped`, or `text::dim` for secondary text; both take a `Rich` text and show its verbatim parts in
  monospace.
- **Lines** that belong to the text above, such as what a program does: `lines`, indented and close.
- **Steps:** `step` with a marker, `steps` to stack them. The marker is a number (`Marker::Number`, for what the user
  does in order), a sign (`Marker::Sign`, for a check that passed or failed) or a question mark (`Marker::Unknown`,
  while it isn't known yet); a step's button sits at its end.
- **A command or a line to copy:** `CopyBlock`.

The pieces stay in the family: the architecture rule `R8-components` ([Testing](Testing.md#architecture-tests)) fails
when a module outside `text` and `placeholder` makes a label wrap by hand or names a sign's icon. A gallery that only
the GUI tests build shows every kind in every placement and every block, and its contrast is checked in light and dark
([GUI Tests](GUI-Tests.md)).

## Construction kits

Some parts hold different content each time, so they share a kit instead of one widget.

### Dialog

- **A question or a form:** a centered `title-2` (`dialog::heading`), its content in `dialog::content` (margins 24 at
  the top, 20 at the sides, 16 at the bottom), its paragraphs in `dialog::text` (wrapped, at most 60 characters a line)
  and a row of buttons: _Cancel_ and the main action at equal width, the main action `suggested-action`, a destructive
  extra first and apart. Widths from `dialog::Width`: small 360 px (a field or two), medium 460 (a form), large 560 (a
  form with many parts), extra large 760 (a preview beside the form).
- **A window to read or browse** (System Details, the backup history, the generated config): a header bar with the title
  and close. What it offers stands below what is read, with a line between them.
- **A confirmation:** a [question](#what-helps-and-asks) of the UI library.

### Item row

`Row::item`: a row of a framed list for a device, an app, a variable or a shortcut, with the padding of setting rows (12
/ 16 px). The rule `R8-components` fails when a page builds one by hand from the classes of its parts:

- **Leading:** the icon tile, or nothing for text-only items.
- **Text:** the title with an optional badge; one status line below in secondary text, with a status icon in front when
  something is wrong.
- **Trailing**, each optional and in this order: small facts as icons (battery, lock), one text button for the main
  action, one control (switch, volume, keycaps), then ⋮ for more actions or › to open details, never both.

### Card

`list::card`: a filled surface with the look's border and corners, 16 px inside (`Card::Regular`), or 10 px and a 4 %
tint (`Card::Compact`) for small cards in a grid or a lane that hold things to drag or arrange. The title is GTK's
`.heading`. Regular: the current wallpaper, the bar programs, the map of the workspaces. Compact: the bar groups, the
scan preview.

### Display stage

The Displays canvas and the Wallpaper page's displays: a surface darker than the page with the look's border and
corners. A display on the canvas is a tile of the library (`button.st-tile`): as light as a card, with an edge of at
least 3:1 against the canvas and the display's number in a pill; the picked tile shows the selection mark; an output
that is off (`off`) has only the edge. While Identify runs, the tiles get a 3 px ring.

## Which control

- **Buttons:** the default style for text buttons in rows and footers; flat only for icon buttons (↺, ⋮, ×, copy) and
  menu items; `suggested-action` for the one main action of a dialog; `destructive-action` only to confirm removing
  something; no circular buttons; a linked group for 2–3 exclusive options.
- **On and off:** a `Switch` for a setting that applies at once, a `Check` to pick items of a list or options in a
  dialog, a `Toggle` for an icon that is on or off.
- **One of several:** a drop-down for many options or long names; `Segments` for a few short ones seen together; a
  `Radio` per option where each needs a text.
- **Levels:** a `Meter` for an amount and for the progress of a task, with the number on it. `Meter::bare` has none, for
  a level that changes too fast to read. A bar of its own only where the color carries meaning (toner and ink).
- **Loading:** a ring always comes with text that names the step; inside a button it replaces the icon, never the label.

## One-offs

Parts used once keep their own look (the test area, the Identify overlay, the wallpaper grids and chips, the color
swatches, the workspace map, keycaps, the shortcut capture field, the pairing code, the bar preview and lanes, the
volume control, the printer supply levels, the welcome screen, the generated config window, the checkup, About, the
device selector and the scan preview), but use the foundations and components above wherever they contain them.
