# Conflict Detection

> Part of the [architecture](Architecture.md). Which lines of the user's config set the same things as Sway Things, and
> which of the two sway follows. How the config is read is in [Reading Sway](Reading-Sway.md).

Sway evaluates config top to bottom, and for most settings the last definition wins. The
[include detection](Reading-Sway.md#include-detection) knows where each generated file sits in the user's config.

| User line is… | Effect | Indicator |
| --- | --- | --- |
| before our include | our value wins, the user's line is dead | "Overridden: your config line N is no longer in effect" |
| after our include | the user's value wins, ours is dead | "Your config line N overrides this setting" |
| our include missing, partial or unknown | nothing we generate is reliably active | app-wide **read-only** mode with the include instructions |

`crates/core/src/conflict/` finds these lines. `Report::check(status, setting, device, known)` lists every user line
that sets a setting, in the order sway runs them, each with file, line, text, the value read from it, and whether it
runs before or after the generated file of the setting. The search is linear in the length of the config, so it runs
again for one setting after it changed, and for all of them (`check_all`, also for every known device and output) after
the config or the settings files changed on disk.

- **Top-level directives** match by name and, where the registry names them, leading arguments (`gaps inner`). Names
  compare without regard to case, as in sway.
- **`workspace <name>` directives** (`workspace 3: mail gaps inner 4`) count for the workspace whose name is every word
  before the keyword, joined with spaces, as sway reads them; names compare exactly (`strcmp`). A line with `output`
  sets the workspace's displays instead. In a report for no workspace, each line is listed with its own.
- **`for_window <criteria> <command>` directives** count for an app when the criteria name only it: one `app_id` or
  `class` token whose value is a plain name, optionally anchored (`[app_id="foot"]`, `[class="^Steam$"]`); the name
  compares exactly, as the anchored regex would. Rules with more criteria or other regex syntax aren't read. In a report
  for no app, each line is listed with its own.
- **`input` options** merge per device. For one device the last line wins among those for `*`, for its type and for its
  identifier, in config order: sway's `store_input_config` merges each kind onto the others as it reads them.
  Identifiers and types compare exactly (`strcmp`). In a report for a whole input type, a line for one device is listed
  with that device and doesn't decide the type's value; with the device list, lines for devices of another type are left
  out.
- **At login, a line for one device wins over its type** wherever it stands: sway reads the config before the devices
  are there, and puts a device's own lines on top of its type's when it appears (`apply_input_type_config`). A stored
  value for the type then only holds until the next login for that device. `Report::back_at_login` lists such lines, the
  row shows _Your config wins at login_ and the doctor warns. A value stored for the device itself holds.
- **Other lines that decide a setting** are named with it in the registry (`also_set_by`): i3's older names
  (`new_window`, `new_float`, `force_focus_wrapping`), `hide_edge_borders smart` for smart borders, `gaps horizontal`
  and the other sides for the outer gaps, and rules for `[app_id=".*"]` or `[title=".*"]` for the opacity of all
  windows. `input … xkb_file` decides the layout, variants, model and options wherever it stands (`always_set_by`), so
  it wins also from before the include. `default_border pixel` without a width leaves the width as it was
  (`set_only_if`).
- **`seat` options** count for `seat *` and the default seat, `seat0`: Sway Things sets every seat with `seat *`, and
  sway takes the cursor of the default seat for `XCURSOR_THEME`. Lines for other seats are left out.
- **`output` settings** merge per output the same way: for one output, the last line wins among those for `*`, for its
  name and for its identifier (`Known::outputs`, any `SessionOutputs` such as `sway_outputs::Outputs`, matches a line by
  name with the output stored by its identifier; without the outputs only lines for `*` and the identifier count).
  sway's own merging depends on whether the output is connected while it reads the line (`store_output_config` in
  `sway/config/output.c`): at a reload it is, and the last line wins as reported; at a login it usually isn't yet, and a
  line by the identifier (as Sway Things writes it) wins over one by the name wherever it stands. The report follows the
  reload, which is when a change made in the app meets the user's lines.
- **One line, several settings:** a `client.*` line sets all five colors, so every setting of the group reports it, and
  storing one color makes the user's line dead for all of them.
- **What counts:** a line sway rejects sets nothing and never wins; a line with a value the setting can't hold still
  wins. The **user's value** is that of the last line that decides the setting: pages show it while Sway Things stores
  nothing ("from ~/.config/sway/config:120").
- **`exec`** accumulates: every line runs, so there is nothing to win or lose. The Apps & Autostart page lists the
  user's `exec` lines next to Sway Things' own, see
  [Apps and autostart](Backends-Desktop-Integration.md#apps-and-autostart). Bindings have their own conflict detection,
  see [Key bindings](Reading-Sway.md#key-bindings).

Actions on a conflict: **Open in editor at line** (see [Editor](Reading-Sway.md#editor)), **Copy line**, **Let My Config
Win**. `Applier::let_config_win` removes the stored values of the setting's directive (every setting of a group, since
the user's line sets all of them) and sends the user's value from the report, so nothing reloads; without a line of the
user's, sway's default. If a value of the group can't be read from the line, nothing is sent and the caller reloads
sway, which reads the line itself.

Bindings defined in the user's config can still be changed from the app: our include comes later, so it can `unbindsym`
and re-bind without touching their file.
