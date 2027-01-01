# Integration Tests

> Part of [Testing](Testing.md). The tests against a real sway, SwayFX and the stand-ins for D-Bus services, the sound
> server and CUPS, which run only in the containers of `ci/containers/`.

These tests are `#[ignore]`, so `cargo test` skips them, and `scripts/check-integration.sh` runs them by file, with
`--test NAME` in the test array of its container (`sway_tests`, `cli_tests`, `dbus_tests`, `gui_tests`). A test file
with an ignored test that no array names would run nowhere; the architecture crate's
`every_ignored_test_runs_in_the_integration_script` fails on one ([Architecture tests](Testing.md#architecture-tests)).
A failed array doesn't keep the others from running; the script names every one that failed at its end. CI runs the GUI
tests in a job of their own (`--part gui`) next to the rest (`--part rest`).

## Integration

Headless compositor (`WLR_BACKENDS=headless`, `WLR_LIBINPUT_NO_DEVICES=1`) in CI on **sway 1.10, sway latest and SwayFX
latest** (containers from Debian 13, Arch Linux and Void Linux in `ci/containers/`; SwayFX renders in software on a
virtual DRM node): apply over IPC, read back, validate generated files (incl. `90-effects.conf` on SwayFX):

- The generators' golden files (each passes `sway --validate` on its own and is included by the sample config) and their
  write path with the real validator (`crates/core/tests/generate_sway.rs`)
- The config parser against the modes sway reports (`crates/core/tests/sway_config_sway.rs`)
- A setting changed end to end (`crates/core/tests/apply_sway.rs`): sent, read back, saved, generated into a directory
  the sample config includes, and still in effect after a `reload`
- The `sway-things` binary setting, reading back, showing and resetting settings, with the real `sway --validate` and a
  risky setting set and reset with `--yes`, and `doctor` validating the generated files and replacing a
  `90-effects.conf` with a SwayFX directive (which only SwayFX accepts) with `--fix --overwrite`
  (`crates/cli/tests/cli_sway.rs`, with `XDG_CONFIG_HOME` in another directory the sample config includes)
- swayidle started by `sway-things hook idle` with the idle settings (kept as it is when the hook runs again), our hook
  turning the screens off when swayidle goes idle (SIGUSR1), and the screens back on when switching it off ends swayidle
  (`crates/cli/tests/cli_sway.rs`; the containers have swayidle, not swaylock, so nothing locks; the screens not on
  SwayFX, whose displays are never on in a container)
- The workspaces placed while the user's own kanshi profile sets up the displays (`crates/cli/tests/kanshi_sway.rs`, in
  a headless sway of its own with two displays and a real kanshi): `set workspaces.placement` copies the profile into
  the file of ours without its `exec swaymsg workspace` lines, kanshi applies the user's display setup, the workspaces
  stand round robin, also after a `reload` and after the user changed their profile (through `kanshictl`, or `SIGHUP` on
  Debian, which has none), and the other way round by the numbers of the displays, also after a `reload`; not on SwayFX,
  which can't apply a display setup without a render node
- The workspaces at a login whose sway config starts kanshi again a moment after sway
  (`crates/cli/tests/kanshi_sway.rs`, sway started with two headless displays and a remembered profile that puts them
  the other way round than sway does): kanshi starts only once the hook found both displays on in sway's order,
  workspace 1 stands on the display kanshi put left all the same, and sway wasn't reloaded to correct it; not on SwayFX
- The lid's switch (`crates/cli/tests/kanshi_sway.rs`, in a headless sway of its own with two displays, not on SwayFX):
  `set lid.panel_off true` writes the `bindswitch` lines and binds them in sway at once, `hook lid closed` turns no
  headless display off (none is built in), `hook lid open` turns on the display noted as turned off for the lid and
  removes the note, and a display switched off without a note stays off
- The IPC client's tests (`crates/core/tests/ipc.rs`; all built in the containers, skipped by a plain `cargo test`):
  compositor detection, a command read back, sway's message for a rejected command, version gating, every typed reply,
  tick and workspace events, the device watch on a session without devices, and a `for_window` rule sent again winning
  for new windows (foot windows, whose border the rules set, since the tree doesn't report opacity)
- Bindings of a mode sent live (`crates/core/tests/bindings_sway.rs`): their keys, pressed with `wtype` (run by sway),
  enter the mode and leave it again. A test binary of its own, since it switches the mode the other tests expect to be
  the default one
- Fixtures generated from the command builders: each generated config file passes `sway --validate` on its own, every
  IPC command succeeds, and hostile strings set as bar IDs from a config and as seat names over IPC come back unchanged
- The BlueZ backend against python-dbusmock's `bluez5` template on a private bus
  (`crates/core/tests/bluetooth_bluez.rs`, stand-in in `bluetooth::stand_in`, `test-support`): snapshot, BlueZ stopping
  and starting, power, discovery, pair, connect, rename, forget, the change stream without noise, the battery, against
  UPower's stand-in (the `upower` template, `StandIn::start_upower`) a charging, a fully charged and a discharging
  device, one only in BlueZ and the computer's battery ignored, a disconnected device back to BlueZ's level, a change of
  the charging state reported (a change of `UpdateTime` only or of the computer's battery not) and UPower going away,
  and the agent's flows (confirm, reject, passkey, PIN, display, cancel) with a `Pair` that calls the agent from BlueZ's
  own connection, and a stranger's call rejected
- The NetworkManager backend against python-dbusmock's `networkmanager` template (`crates/core/tests/network_nm.rs`,
  stand-in in `network::stand_in`, extended by an agent manager, a device's `Disconnect`, `ActivateConnection` with "/",
  a `DeactivateConnection` that only touches its own devices and an `AddAndActivateConnection` that keeps the settings
  it was sent): snapshot, NetworkManager stopping and starting (a new owner), Wi-Fi and networking on and off, scans and
  `LastScan` moving on after one, a new network with its password, a saved one connected, disconnected and forgotten, a
  hidden one, an 802.1X one only for the user, a failed connection's reason, a VPN without its password (also one that
  ends before its activation returns), wired and VPN connections, addresses, the change stream without noise, and the
  secret agent asking again, being canceled, asking for an 802.1X password, leaving other questions (WireGuard) to
  others and rejecting a stranger; with a fake VPN plugin (`stand_in::fake_vpn_plugin`, a shell script as auth dialog)
  it runs the plugin's own window and sends `QUIT`, asks for the fields of external UI mode, cancels a canceled dialog
  and ends one NetworkManager stopped waiting for, and reports a plugin without a dialog; with a fake openconnect
  (`stand_in::fake_openconnect`) it signs in through username, password and a TOTP and through a choice, reports a
  refused login with the server's message, refuses an unverified certificate, cancels when the sign-in is dropped, and
  starts none without openconnect; the chosen answers are kept (also while NetworkManager answers `NoSecrets`, as it
  does when it keeps none), the next sign-in fills in the user name and password and offers no choice for the TOTP, an
  unchosen one is forgotten, a plugin's remembered fields get the flags 0, and forgetting asks for everything again;
  OpenConnect and OpenVPN connections are added with their data, a wrong one isn't sent, an installed plugin is found,
  and importing runs a fake nmcli (`stand_in::fake_nmcli`) with the type and the file and shows its error. A test that
  connects a VPN asks the agent for its secrets only once `ActivateConnection` was called, as NetworkManager does
- The notification daemons against stand-ins for mako, swaync and dunst on a private bus
  (`crates/core/tests/notifications_bus.rs`, stand-in in `notifications::stand_in`, `test-support`): the daemon found by
  its name without starting one, Do Not Disturb read and switched for each (mako's mode not added twice) with the change
  reported, reload, a daemon without Do Not Disturb that still takes a test notification, a daemon appearing and going
  away, mako's click (default action), closing swaync's panel
- systemd-timedated against a stand-in on a private bus (`crates/core/tests/region_timedate.rs`, stand-in in
  `region::stand_in`, `test-support`): the clock and the zones read, the time zone, automatic time and the clock set
  with each change reported (also one made elsewhere), a zone it doesn't know, setting the clock while automatic time is
  on, polkit's refusal, no NTP service, and timedated missing
- The automatic time zone against stand-ins for geoclue and timedated (`crates/core/tests/region_geoclue.rs`): the
  location asked at city level under Sway Things' app id, the zone of the nearest city set only when it differs,
  geoclue's refusal (or its wait for an agent) with the drop-in to create, polkit's with the command, and geoclue
  missing
- systemd-localed against a stand-in on the same private bus (`crates/core/tests/region_localed.rs`): the system's
  language and formats read and set, polkit's refusal with the `localectl` command, a variable localed doesn't take, and
  localed missing
- power-profiles-daemon, UPower and logind against python-dbusmock's `upower_power_profiles_daemon`,
  `power_profiles_daemon`, `upower` and `logind` templates on a private bus (`crates/core/tests/power_dbus.rs`, stand-in
  in `power::stand_in`, `test-support`): the profiles read and switched with the change reported, `BatteryAware` once
  the daemon has it, a reduced performance, the old bus name, a daemon that starts later and one missing, polkit's
  refusal; a battery of the computer with its health, cycles and charge limit, the limit switched on, a change of its
  state, polkit's refusal, UPower stopping, and a mouse's battery left out; logind's actions for the lid and the power
  button (`Handle*` added to the template), plugged in following the lid while unset, its defaults for what is missing,
  no hibernation where `CanHibernate` says `na` and no sleep without `CanSleep`
- The idle hook's suspend against a stand-in for logind's manager and UPower on a private bus
  (`crates/core/tests/idle_dbus.rs`, stand-in in `power::idle::stand_in`, `test-support`): on battery only the battery
  timeout suspends, plugged in only the AC one, without UPower the kernel's power supplies tell, and logind is asked
  without interaction
- Backlights through logind's session against a stand-in on a private bus (`crates/core/tests/brightness_logind.rs`,
  stand-in in `brightness::stand_in`, `test-support`): `SetBrightness` asked with the subsystem, the device and the raw
  value, a screen's raised to its lowest value, a keyboard's light down to 0
- The question about a new display against a stand-in notification server on a private bus
  (`crates/core/tests/notifications_dbus.rs`): the answer is the action chosen; dismissed, timed out or without actions
  there is no answer
- The Settings portal's `color-scheme` and `contrast` against a stand-in on a private bus
  (`crates/core/tests/portal_appearance.rs`, stand-in in `environment::portals::stand_in`, `test-support`): read from a
  new portal and from an old one, a backend without the setting, and a change followed
- The sound backend against a private PipeWire with WirePlumber (its monitors of ALSA, Bluetooth and cameras off, so it
  never opens the machine's sound cards) and pipewire-pulse, with null sinks and sources and `pacat` as apps
  (`crates/core/tests/sound_pulse.rs`, stand-in in `sound::stand_in`, `test-support`): the devices and defaults,
  switching them, volume with its balance and mute, the apps and their volume, the level meter (also on an input nothing
  records from), and the server going away and coming back
- The printers backend against the distribution's `cupsd` run as the user with a configuration in a temporary directory
  (its own socket, no port, the default policies of CUPS, `SystemGroup` the user's group or `root`'s, printers seeded
  through `printers.conf`), a fake IPP Everywhere printer on the loopback address (`FakePrinter`, answering
  `Get-Printer-Attributes` and taking jobs) and stand-ins for Avahi and cups-pk-helper made with python-dbusmock on a
  private bus (`crates/core/tests/printers_cups.rs`, stand-ins in `printers::stand_in`, `test-support`): an empty CUPS
  and its version, a printer's state, reasons and supplies, adding a driverless printer with `everywhere`, making it the
  default, renaming, moving and sharing it, a test page waiting in a paused queue and canceled, one reaching the printer
  after resuming, removing it, a printer that isn't there failing without leaving a queue, a user canceling their own
  job but not resuming a printer, cups-pk-helper making the changes CUPS refuses (and polkit's refusal, and its
  absence), each default option set on a driverless queue and reported once, a change that leaves the description, the
  location, sharing, the login, the pause and the supplies as they were and deletes the queue's earlier default, a
  printing printer left alone, cups-pk-helper asked for the change and its answer checked, CUPS not running, the event
  subscription (`Watch`: a new job and a resumed printer reach it, nothing is read again without an event, and a CUPS at
  `MaxSubscriptions 1` refusing it, so every poll reads), and Avahi's printers found, made secure and gone
- The scanners backend against the distribution's scanimage with SANE's `test` backend (a `dll.conf` of its own through
  `SANE_CONFIG_DIR`) and a stand-in for Avahi on a private bus (`crates/core/tests/scanners_sane.rs`, `test-support`):
  the two test devices and their options, scanimage missing, a page as PNG, the ten sheets of the feeder and a page of
  the glass in one PDF, a canceled scan, a fake scanimage that hangs after `Batch terminated` (after a page, and after a
  jam) and is ended, and Avahi's driverless scanners. Each scan of the feeder test has a limit of its own (30 s), so a
  hang says which scan it was; scanimage can stall between two pages of the test backend's feeder
  ([Sway Reference](Sway-Reference-Services.md#sane-scanimage-and-the-driverless-scanners)), so a scan that stalls is
  killed and tried once more, and a second stall fails
