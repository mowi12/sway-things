# UX Concept: Appearance

> Part of the [UX Concept](UX-Concept.md), which has what every page shares (window layout, rows, navigation, the apply
> model, indicators). How the pages of the sidebar's Appearance group behave beyond the rows of their settings.

## Windows

The Windows page sets the borders, colors, gaps and title bars of tiled windows, every change live.

- **Color presets:** the first section, _Color Presets_, shows a button per palette: Catppuccin (Latte, Frappé,
  Macchiato, Mocha), Nord, Gruvbox dark and light, Dracula, Solarized dark and light. Each shows a small focused and
  unfocused window in its colors and its name; its tooltip names the palette's home. A click sets every color of the
  window states and of the focused tab title at once (the app's accent follows the focused border), and a
  [note](UX-Concept.md#notes-with-undo) offers _Undo_, which puts the colors from before it back. The button of the
  palette whose colors are in effect is checked; once a single color changes, none is, and the colors are the user's
  own. A reset of a row or of the page works as for any color.
- **From the wallpaper:** below the palettes, up to five colors taken from the picture a display shows as its wallpaper,
  each as a small focused window in that color. A click sets the focused window's border, title bar, split indicator and
  child border to it (so the app's accent follows), with black or white title text, whichever reads better, and offers
  the same _Undo_; the other window states keep their colors. The button of the color in effect is checked. Where the
  displays show different pictures, a drop-down picks the display. Without a picture, a line says to set one. The colors
  are taken again each time the page shows, so a collection's new picture brings its colors; the window colors
  themselves change only on a click.
- **Gaps per workspace:** below _Outer gaps_, _Gaps per workspace_ lists the workspaces with gaps of their own: per
  workspace a heading (_Workspace 3_) with ✕, then its _Inner gaps_ and _Outer gaps_ rows, with the indicators of any
  row. A field takes the name of a workspace to add (_3_, _3: mail_); _Add Workspace_ gives it the gaps in effect for
  every workspace, so it starts from what it looks like now. A name sway would read as a keyword (`output`, `gaps`) is
  refused under the field, and so is one that is in the list. The workspace stays listed until ✕: the reset button of a
  row sets that gap to the one of every workspace and shows only while it differs. ✕ removes both values, and the
  workspace gets the gaps of every workspace again, also when those change later. An open workspace changes at once if
  it has windows; otherwise it gets its gaps when it is next created.
- **Opacity:** _Opacity of all windows_, a slider from 0.1 to 1, makes every window see-through, open ones at once. An
  app's own opacity set here wins over it. A per-app `for_window … opacity` of the user's own config doesn't: it comes
  before the include, and sway applies the last rule that matches a new window. While blur is on and no opacity here is
  below 1, a note under the blur switch says that blur only shows behind see-through windows, with _Set Opacity…_, which
  leads to the slider. The window colors take an alpha too, for see-through title bars.
- **Opacity per app:** its own section lists the apps with an opacity of their own: per app a row with the app's name
  (from its desktop entry, else the identifier), the identifier under it, an _Opacity_ slider from 0.1 to 1 and ✕. _Add
  app…_ opens the app picker: the apps with open windows, each with icon, name, identifier and window count, read from
  sway each time it opens, and a field for an `app_id` or `class` typed by hand (an app with no window open). An app
  that is in the list is greyed out as _Added already_ and refused when typed. A picked app starts at the opacity of all
  windows and stays listed until ✕: its reset button sets that one again and shows only while they differ. Its open
  windows follow every change at once; ✕ removes it, and they follow all windows again. The picker is reusable for later
  per-app rules.

## Apps Look & Feel

The page sets how apps draw themselves: the style, the GTK theme, the look of Qt apps, the icons, the fonts and their
rendering. Every row but the look of Qt apps is a GSettings key, live for the apps that read it; a row without a value
of Sway Things' own shows what GSettings has now ([GSettings](Backends-Desktop-Integration.md#gsettings)).

```text
STYLE
Style                                                       [Automatic ▾]
Dark until sunrise at 08:17
Schedule                                            [Sunset to sunrise ▾]
Light GTK theme                                               [Adwaita ▾]
Dark GTK theme                                           [Adwaita-dark ▾]
Qt apps                                                     [Qt's own ▾]
Sets QT_QPA_PLATFORMTHEME. “Follow the style” turns Qt 6 apps dark with the style.
Icons                                                         [Adwaita ▾]
FONTS            Interface · Documents · Monospace · Text size
FONT RENDERING   Smoothing · Hinting · Subpixel order
```

- **Notes at the top:** GSettings has no `org.gnome.desktop.interface` or dconf isn't installed (nothing on the page
  reaches apps then); no Settings portal reports the style (install xdg-desktop-portal-gtk); the session didn't read
  Sway Things' environment.d file, with the line to run before sway starts, as on Region & Time.
- **Style:** _No preference_, _Light_, _Dark_ or _Automatic_, light by day and dark at night. Only the rows of the style
  chosen show: with _Automatic_ the schedule (_Sunset to sunrise_, or _Fixed times_ with _From_ and _To_) and a GTK
  theme for each half, else the one GTK theme. Below _Automatic_: until when it stays light or dark, or what keeps it
  from turning (two equal times, a time zone without a place, no systemd). While darkman runs, that it turns the style
  instead ([Automatic style](Backends-Desktop-Integration.md#automatic-style)).
- **GTK theme and icons:** drop-downs of the installed themes, the icon themes with a few of their icons.
- **Qt apps:** _Qt's own_ (the default, writes nothing), _Follow the style_ (Qt 6 apps follow _Style_ live), _Like GTK
  apps_ (Qt 6 apps take the colors of the GTK theme), _qt5ct and qt6ct_, _Kvantum_. A look no Qt can load is insensitive
  in the list, with the packages it needs. Below the row: the look in use isn't installed, with the command to copy, or
  _Qt 6 apps only_ / _Qt 5 apps only_; for qt5ct and qt6ct and for Kvantum a button opens qt6ct (else qt5ct) or Kvantum
  Manager, where their colors and theme are picked. Whether Kvantum is dark is the theme picked there. The look applies
  after re-login (the row's badge), and a later environment.d file that sets the variable again shows below the row.

## Bar

Waybar, the bar most sway users run, set up without editing JSON and CSS by hand; swaybar as the alternative. A beginner
can go from the top to the looks and meet no technical word; JSON, CSS and the real option names come only under
_Advanced_, also in the dialog of an item.

```text
┌ preview ───────────────────────────────────────────────────────────────┐
│ [1 2 3] resize          Sway Things             64% · Home · 76% · 14:32 ● ● ● │
└────────────────────────────────────────────────────────────────────────┘
Preview, close to the real bar: same colors, sizes and fonts, sample values. Select an item to change it.
Start: Workspaces, Binding mode. Center: Window title (Sway Things). End: …, Clock (14:32), Tray.

┌ ▣ Bar program: Waybar                       [Earlier Bars…] [Change…] ┐
│   Sway Things writes Waybar's config and starts it; yours stays as it is.│
│   (how the bar runs: what starts it, whether ours runs, the import)      │
└──────────────────────────────────────────────────────────────────────────┘
ITEMS    ┌ Start ────────┐ ┌ Center ───────┐ ┌ End ──────────┐
         │ ▦ Workspaces  ⋯ │ │ ▢ Window…    ⋯ │ │ ◷ Clock      ⋯ │
         │ + Add Item…   │ │ + Add Item…   │ │ + Add Item…   │
LOOK     cards: Simple · GNOME-like · Floating islands · Minimal · Large & high contrast · Like your windows ·
         Classic Waybar · Glass (SwayFX); Colors, with the colors of your own below · Style · Opacity ·
         Rounded corners · Room · Font
SIZE & POSITION   Position · Displays · Show the bar (Always / While a key is held) · Key · Size [S|M|L|Huge] ·
         Height · Space between items · Reserve space · Layer · Blur · Margins
ADVANCED your own stylesheet, swaybar's status command, the files Sway Things writes
```

- **Rows that change nothing now aren't shown**: the colors while the bar has another look than _Your own colors_,
  style, opacity, corners and room with Waybar's own look, the key while the bar always shows, what only Waybar or only
  swaybar has. A search or a link that leads to one goes to the row that decides it. Without a bar, the rows of both
  programs are there, greyed, to show what can be set. _Blur behind the bar_ is always there, since it says that it
  needs SwayFX.
- **Preview** at the top, which stays in view while the page scrolls below it, so every change is seen where it is made
  (a vertical bar, whose preview is high, scrolls along): the bar as Waybar draws it, at its real size, with sample
  values (the clock shows the date and time now, with English names of days and months unless its format asks for those
  of the language, as in Waybar; the battery 76 %) and the icons Waybar picks for them (two apps stand for the tray,
  with signs no other item has), over a slice of the top (or bottom) of the wallpaper the Wallpaper page sets (a dark
  stand-in where none is known; never a screenshot). A bar at the left or right stands at its edge there, as high as its
  items need. It is drawn with the same stylesheet Waybar gets: the look's rules and the user's own stylesheet, on
  widgets with Waybar's names and classes (`window#waybar`, `.modules-left`, `#workspaces button.focused`,
  `#clock.date`, `#custom-media`, a group as `#net`), so the user's pills, colors and fonts show as on the screen. The
  user's stylesheet only ever reaches the preview: `@import`, animations and remote pictures are left out, and what GTK
  4 can't read is skipped. A group shows its members in one pill, a drawer its first one with the others in a closed
  revealer, which opens while the pointer is over it, as in Waybar. A script of the user's never runs here: its item
  shows its format with its name for the output (`♪ media`), or its name. Items that only show while something happens
  (the binding mode, the privacy dots) aren't drawn, nor is an item that can't work here (no battery; its lane row says
  why). Where an icon font's glyph has no installed font, the caption says the icons need Font Awesome or a Nerd Font.
  Below the preview, while Waybar is the bar, a warning names each icon font the bar needs that no installed font
  covers: the items whose definitions show its icons (or the bar's font that names it), and
  [how to install it](UX-Concept.md#installing-programs) (_The bar shows icons of Symbols Nerd Font, which isn't
  installed, so battery, network show boxes._ and `sudo pacman -S ttf-nerd-fonts-symbols`). A click on an item, or Enter
  on it, opens its settings, in a group those of the member it hits, and between the members those of the group. One
  caption below: _Sample values. Select an item to change it. Your scripts don't run here, so their items show a sample
  or their name. 8 items: 2 at the start, 1 in the center, 5 at the end_, _Your stylesheet … can't be read, so the
  preview leaves it out_ when it can't, and _Scroll sideways to see all of it_ when the bar is wider than the preview. A
  wide bar pans sideways with a drag (mouse or touch; a press that moves less than a few pixels stays a click on the
  item), with the mouse wheel (up and down move it across) and the touchpad, and the item that gets the keyboard focus
  with Tab scrolls into view; a thin scrollbar of its own sits at the bottom edge of the preview, below the bar, never
  over the items. The bar in words (_Left: Workspaces, Binding mode (resize). Center: …_) is the preview's accessible
  description, not shown. With swaybar it shows what swaybar shows: the workspaces and the status command's text, in its
  look's colors.
- **Bar program:** one card: _Bar program: Waybar_ (or swaybar, or _No bar is set up here_), its state in one line
  (_Runs with these settings_, _Not running. It starts with sway._, _Not installed_ with the command that installs it,
  in bold when it needs the user), _Change…_ (_Set Up a Bar…_ while none is), and _Details_ with how the bar runs, which
  open by themselves once when a line of the user's needs a change. This button is the only way to set up a bar, to
  change its program and to go back (see _Setting up a bar_). The details say how the bar runs, in plain sentences: who
  starts Waybar. Without a line of the user's, Sway Things starts it with its own files when sway starts, and right away
  the first time. If the user's sway config starts Waybar (an `exec` line, or `swaybar_command waybar` in a `bar` block
  that can't be taken over), the card says the user makes the change themselves, in numbered steps: a command for a
  terminal, with _Copy_ and one sentence on what it does, that keeps a copy of the file (`.bak-sway-things`) and puts
  `#` in front of that line or of the whole `bar { … }` block
  (`cp FILE FILE.bak-sway-things && sed -i '12s/^/# /' FILE`, with the file's real path, links such as `~/.config/sway`
  → `~/dotfiles/…` resolved), the command that takes it back (`sed -i '12s/^# //' FILE`), or the file opened at the line
  (_Open in Editor_); then reload sway (_Reload Sway_, over IPC, or log in again for an `exec` line). Sway Things never
  runs these commands. Once the change is read, the steps give way to what starts Waybar now and, until ours runs,
  _Reload Sway_. For a Waybar that runs as a systemd service (or that a line starts with `systemctl`), the drop-in to
  add, or the commands that turn the service off and on again. While waybar's service is enabled, a warning says that
  systemd starts the bar at login, with the commands that turn the service off, so sway starts the bar of the Bar page
  instead (`disable` where the user enabled it, `mask` where it is enabled for every user) and back on. A line that runs
  a script naming waybar may start it: the card says it can't tell, starts no second bar, and offers the line to use
  instead. Whether ours runs (with a check mark), with _Reload waybar_, which only works on a Waybar of ours:
  insensitive otherwise, with the reason in a line below it (the user's own Waybar is never signaled), and confirmed in
  a line once it ran. And what went wrong when it was last started. A `bar` block of the user's that starts swaybar next
  to ours is a warning with its line. If Waybar isn't installed, the state line says so, with the command that installs
  it.
- **Setting up a bar:** one dialog, _Set Up a Bar_. It offers _Waybar_ (with _Installed: Waybar 0.16.0_ or _Not
  installed_ and the command that installs it) and _swaybar_, each with what it can do, and _Your own bar_ while one is
  set up here. _Waybar_ is suggested while none is. Below it, for Waybar, _Start with_: _The bar set up here_ (first
  where there is one), _A new bar_ and _Your Waybar config_ (where the user has one, with its path). A new bar has the
  look _Simple_: the workspaces and the binding mode, the date and time in the center, then volume, network, battery and
  tray in one group and the notifications and the power menu in another. What can't work on this computer is left out.
  _Your Waybar config_ copies where that bar stands, the items with all their options and the stylesheet, with no look
  of ours under it. What couldn't be taken over is listed in the card. A line at the bottom says what the choice does:
  what swaybar won't show (_Not shown by swaybar: Network, Volume and 12 more items, islands, …_), that a new bar
  replaces the one set up here, or that the user's own bar gives way. Every other setting stays saved, and Ctrl+Z takes
  a change back. The default stays the user's own bar, which is never replaced unasked. While none is set up here, the
  preview, the items and the looks show the new bar the user would start with.
- **Keep this bar?** Another bar as a whole (the other program, a new bar, the user's Waybar config) waits to be kept.
  The dialog says so before. The banner at the top of the window, the one risky settings use, says _Starting the new
  bar…_ until the bar is saved and shows, then asks _Keep this bar? Reverting in 15 s_ with _Keep_ and _Revert_, for as
  long as the safety net waits. It stays while the user looks at another page, and closing the window reverts first. If
  the app ends without that, its next start brings the bar before back, and the card says so. Until it is answered, the
  Bar page is greyed out, and the card says _Shows now. Keep it at the top of the window._ Without _Keep_ everything of
  the bar is as it was before. If the new bar ends, can't be saved, or doesn't show 6 s after it was set up, it goes
  back at once, and the card says why (_The bar from before is back. Sway Things' Waybar didn't start. Is waybar
  installed?_), with what Waybar wrote under _What Waybar said_. Nothing asks where the user couldn't judge the bar:
  going back to their own, without a session, without Waybar, or while their sway config starts Waybar itself. Nor does
  a look, a size or an item, which have an _Undo_.
- **Earlier bars:** _Earlier Bars…_ in the card opens the last 10 different bars that were in use for 10 minutes or
  replaced as a whole, the newest first, without the one set up now. Each row has a picture of the bar over its whole
  width, drawn as the preview draws it, small and at the top, with sample values. Below it _Until 2026-12-24 09:12_, the
  program with the number of items (_Waybar, 12 items_) and _Restore_. The rows show first and the pictures follow.
  _Restore_ closes the dialog and sets up that bar as it was: its program, its settings and its items, with the scripts
  the items run back in their place. It asks nothing of its own, because the bar waits to be kept like any other, and
  Ctrl+Z takes it back after _Keep_. Settings of other pages stay as they are. A bar of Waybar's is greyed out while
  Waybar isn't installed, and a stylesheet of the user's that is gone is named. Without an earlier bar the dialog says
  what makes one. The list comes from the history of the settings, so About & Maintenance restores the same snapshots
  with all pages.
- **In place of the user's own bar:** where the user's sway config starts their bar in a `bar { … }` block before our
  include, confirming the dialog stores the IDs of their bars and reloads sway, which shows Sway Things' Waybar as their
  first bar and nothing for the others. Where waybar's systemd service runs the bar, Sway Things' Waybar gives way to
  it: the card says so, with the commands that turn the service off and on again. _Your own bar_ in the dialog removes
  our lines later and reloads, so their bar comes back exactly as before. No editing of the config is needed; the
  numbered steps above remain only for what can't be taken over (an `exec` line, a script, a unit, a block after our
  include).
- **The user's files stay theirs** (hard rule 1): the takeover, the handover, the import and the preview of the user's
  stylesheet only read the user's sway config, Waybar config, stylesheet and scripts (and anything under a dotfiles
  folder they link to); they never write, move, rename or touch them. Sway Things writes only its own files:
  `75-bar.conf`, its Waybar files, the launcher's log and its settings. Where a change in the user's own file is the
  only way, the page gives the command and the user runs it.
- **Size & Position:** position (swaybar only top or bottom); a check button per display (none checked: all); _Show the
  bar_: _Always_ or _While a key is held_ (it lies over the windows then and leaves them the whole screen), with the key
  (_Super_, _Alt_, _Ctrl_, _Shift_), a row shown only then; _Size_, four linked buttons (_Small_, _Medium_, _Large_,
  _Huge_) that set the height and the text size together, with the closest one selected (_Medium_ for a new bar); the
  height (0 fits the items), the space between items, _Reserve space_, the layer with _Blur behind the bar_ below it (on
  SwayFX, with the bar above floating windows), and the four margins as one row that unfolds. With Waybar a key-held bar
  needs a bar config of sway's that only a reload reads, so the change counts in the reload banner until sway reloads.
- **Items:** three lanes, _Start_, _Center_ and _End_, side by side as on the bar: Start on the left, on the right in a
  right-to-left language, where Waybar mirrors the bar too (GTK does it for both), and at the top of a vertical bar. A
  row has the item's icon and name, what it shows (or why it can't work here, with a warning icon) and a ⋯ menu:
  _Settings…_, _Move Up_, _Move Down_, _Move to Start/Center/End_, _Remove_. Every move has three ways: drag a row
  within or between lanes (the others make room where it lands); Alt+↑/↓ within its lane and Alt+←/→ to the lane beside
  it on that side of the screen; or the menu. The focus follows the moved row, and a screen reader hears _Clock moved to
  End, position 2 of 4_. The preview of Waybar mirrors with the page; swaybar's doesn't, as swaybar draws the workspaces
  on the left and the status on the right in any language. Delete or _Remove_ take an item out with a note (_Removed
  Clock from the bar_) and _Undo_; Ctrl+Z anywhere on the page takes back the last move, removal, size or look, one at a
  time. Enter or a double click opens an item's settings. With swaybar the lanes stay, greyed, with a sentence that
  swaybar shows other things and the items stay saved for Waybar.
- **Groups:** several items as one pill. Until there is one, a tip above the lanes says _Tip: drag an item onto another
  to combine them into one pill._ (dismissible). Dragging an item over the middle of another frames it and shows _Drop
  to group_; dropping makes a group of both at that place, named from them (_Network & Audio_ for two of that category,
  else the first one's name), with its name in edit at once. _Group With…_ in an item's menu does the same by keyboard
  or touch: it lists the lane's other items (_Group With Clock_) and groups (_Add to Audio_). A group is a card in its
  lane, a rounded frame like its pill: a header with a symbol (one pill, or a drawer), its name, which a click edits in
  place, the number of its items and a ⋯ menu, and its items as rows inside. The group's menu: _Rename_, _Show the
  Others Only on Hover_ (a drawer), _Open Toward the Left_ / _Right_ and _Open on Click Instead_ for a drawer,
  _Settings…_, the moves, _Ungroup_ and _Remove the Group and Its 3 Items_. In a drawer the first item says _Always
  shown_ and the others _Shown on hover_; an item's menu there has _Make Always Shown_ and _Move Out of the Group_.
  Items move in and out by drag (between a group's rows, or onto its frame for its end), by Alt+↑/↓ (a step into a group
  passes into it, its first or last place; a step beyond its ends leaves it) and by the menus; a group itself moves like
  an item and never into another group. In a lane too narrow for the header, the number of items and the ⋯ menu are
  below the name, and a name that is still too long is shortened, whole in its tooltip and for a screen reader. A screen
  reader hears _Battery moved into group Audio, 3 of 3_, and a member row is _Battery, in group Audio, 3 of 3_. Pointing
  at a group card, or the focus in it, marks its pill in the preview with an outline in the color of the bar's text and
  opens its drawer there; the preview opens a drawer under the pointer too, and a click on a group's pill opens its
  settings: its items, _Show the others only on hover_, where they slide out, the slide time and _Open on a click
  instead of on hover_. Ungrouping puts the items back where the group was; removing a group's last item removes the
  group.
- **Left and right:** at the left or right edge the bar is as high as the display and narrow, and its items change to
  fit: an icon above its value, day, date, hour and minute below each other, the members of a group below each other,
  and a long text (a window title, the output of a command) turned by 90 degrees, read upward at the left and downward
  at the right. _Height_ is its width there. What is stored doesn't change, so the bar looks as before when it goes back
  to the top. An item the user made for a vertical bar (a line break in its format, or `rotate` or `justify` among its
  options) stays as it is, and so does every item of a vertical bar that is imported.
- **Folding:** a long bar folds so its lanes fit on a screen. A lane's heading (_Start_, its number of items, a chevron)
  folds the lane; a chevron at the start of a group's header folds the group to that header line, which still says its
  name, how many items it holds and whether it is a drawer. On a group's card ← folds and → unfolds (mirrored from right
  to left), − and + too, and a screen reader hears it expanded or collapsed. What is folded is remembered per user with
  the collapsed sections, never in the bar's settings. A drag that rests on a folded group or lane opens it after a
  moment, and it folds again once the drag leaves the lane; a drop onto a folded group puts the item at its end. A drop
  leaves the group and the lane folded and puts the focus on the group's card or the lane's heading. A move with Alt and
  the arrows or from a menu unfolds them, so the moved item shows and keeps the focus. _Find an Item_ above the lanes
  opens the lanes and groups of the items it finds, by the title shown, and dims the others while it is filled; Escape
  empties it. The ⋯ menu beside it has _Fold All Groups_, which leaves the lanes open, and _Unfold All_.
- **Add Item…** opens the picker for its lane: a search and the items by category (_Basics_, _Sway_, _System_, _Network
  & Audio_, _Media_, _Privacy_, _Custom_), each with its icon, name, what it does, a sample (_Shows: 76%_) and badges:
  _Not available here: No battery here_ (the row can't be picked), _Needs playerctl_, _Uses the network_, _In the bar:
  adds another_. Enter in the search adds the first match. _Custom_ starts with _Your own command…_; the templates
  (pomodoro, camera, updates, …) are in their categories. _Notifications_ is one item that is set up for the daemon in
  use: a bell, crossed out during Do Not Disturb, with the number of notifications while there are any. With swaync a
  click opens its panel and a right click switches Do Not Disturb, with mako, which has no panel, a click does. _Power
  menu_ opens Waybar's own menu at the item, with Lock, Suspend, Log Out, Restart and Shut Down. A template that uses
  the network is added only after a dialog, _This item connects to the internet_, says what it sends where and how
  often, and that Waybar runs it, not Sway Things; _Cancel_ is the default, _Add Anyway_ adds it. The unofficial usage
  modules of command line agents are in _Custom_, each titled _(unofficial)_ and described as using the tool's own login
  and an undocumented endpoint that may change or break: Claude and Codex alone, and _Agents' usage pill_, which asks
  _Which agent do you use most?_ (Claude, Codex) and adds a drawer group: the main agent always shows with its more
  critical window (a clock for the 5 hours, a calendar for the week) and from 90 % its reset countdown; the other agent
  joins it only at 80 % or at its limit (then with the countdown); hovering slides out each agent in detail (the other
  window, the weekly limits of models); a click asks again now, a right click opens the vendor's usage page. An agent's
  name marks its numbers, or its picture where `~/.config/sway-things/waybar/icons/<agent>.svg` exists (no vendor's logo
  ships). Nothing reaches the network while the page is open.
- **An item's settings:** a dialog with _Basic_ rows in plain words for the common items: the clock's format as examples
  with the time now (_14:32_, _2:32 PM_, _14:32:05_, _Sat 21 Nov 14:32_, …; seconds update every second), what the
  battery, volume, microphone, network and keyboard layout show, the battery's _Warn below_ and _Critical below_, the
  workspaces of every display and switching with the scroll wheel, the window title's length and icon, the tray's sizes,
  the one media player to show and the players to ignore, what the privacy item watches (the screen, the microphone,
  apps that play sound; the last one stays on, because waybar goes back to its default without any); for other items the
  format with what it shows and how often it updates. _Advanced: every option_ (collapsed where there are basic rows)
  has a field per option the catalog knows, with the option's real name, format strings with _Shows as_, numbers checked
  against their range, choices with waybar's default first, and the rest of its options as JSON, kept as they are. The
  basic rows fill in the advanced fields; _Save_ stores it, _Reset to Default_ goes back to waybar's default definition.
- **Your own command:** a name, the program (typed, or _Choose…_ a file) and its arguments, one per line; how it runs
  (_Every few seconds_ with what it costs, _Runs 60 times a minute_; _Once, printing a line per update_; _When it gets a
  signal_, with the `pkill -RTMIN+n waybar` that triggers it) and whether it prints plain text or JSON. Sway Things
  quotes each argument into Waybar's `exec`, so nothing in them is read by the shell. _Test_ runs it once, without a
  shell, with no input and a time limit, and shows the exit code, the time, what it printed, its errors and the JSON
  fields, with a warning where it takes longer than it runs every, isn't found or isn't executable. Nothing else runs it
  but Waybar. A command that uses the shell (a pipe, a variable) stays text under _Advanced_, and _Test_ is off.
- **Look:** the looks as cards with a small bar in each look, built and drawn as the preview is (the first of the user's
  own items as Waybar's widgets, the stylesheet the look gives Waybar with the user's own stylesheet after it, drawn at
  real size and scaled down, over the wallpaper), so a card shows what applying it gives: _Simple_, _GNOME-like_,
  _Floating islands_, _Minimal_, _Large & high contrast_, _Like your windows_, _Classic Waybar_ and, on SwayFX, _Glass_.
  Every look of Sway Things' own (not _Classic Waybar_) draws a group as one pill, its items 3 px inside it, a drawer's
  items a little quieter; the item under the pointer (and a workspace button) as a smaller shape of the same kind inset
  3 px in its pill or bar, in the look's hover color, with every frame, gradient and shadow of the GTK theme (or a
  `gtk.css` of the user's) taken away; an empty module takes no room; the states modules report (`warning`/`warn`,
  `critical`/`crit`/`limited`, `ok`, the quiet `down` and `paused`) in the look's colors, also in a drawer; the
  pomodoro's phases (work warm, a break green, paused dim, the next phase waiting in the accent, breathing, the last
  minute pulsing; no animation where the desktop turns animations off); and digits of one width. While the user has a
  stylesheet of their own, _Your style_ comes first, with the file's name: their stylesheet alone, on. A card sets the
  style (and the space around the bar it needs) at once, never the items, with a note and _Undo_ (Ctrl+Z too). Since the
  user's own stylesheet is read last and overrides every look, any other look turns it off (its path stays) so the look
  really shows, in the preview and the bar, and says so: _Applied the look “Simple”. Your own stylesheet is off now, so
  this look shows._; _Your style_ turns it on again. The look in use has the selection ring and an _In use_ badge; the
  others answer the pointer, and screen readers hear which one is selected. While the user's own stylesheet is on, _Your
  style_ is the look in use. Below: _Colors_ (_Waybar's own look_, the default; _Same as your windows_, following the
  Windows page and the user's config; _Your own colors_; _None: only your own stylesheet_), _Style_ (_Connected bar_ or
  _Islands_), opacity, rounded corners, room inside items, and font (also with Waybar's own look).
- **Your own colors:** right below _Colors_, while it says so: background, text, under the pointer, focused workspace,
  warning, critical, urgent workspace; below the text color its contrast on the background (_12.6:1, easy to read_, or a
  warning below 4.5:1).

- **Advanced:** _Your own stylesheet_ (read after ours, so its rules win; it stays the user's and isn't checked) with
  _Use on top of the look_ (`bar.style.extra_css_on`) for those who want both: on, it overrides the look; a look card
  turns it off and _Your style_ on again, swaybar's status command, and _Files Sway Things writes_ with _Show Files…_:
  Waybar's `config.jsonc`, `style.css` and `theme.css` read-only, a tab each with the path and _Copy Path_ (with
  swaybar, `75-bar.conf` in _Generated Config_).
- **Applied:** at once, as everywhere: Waybar reads its files again (only the Waybar that runs ours), swaybar changes
  live. Handing the bar back hides swaybar until sway reloads, and ends the Waybar Sway Things started.
