# Backends: Services

> Part of the [backends](Backends.md). The system services Sway Things talks to: each owns its state and keeps it, so
> none of them needs a backend trait.

## Bluetooth

Bluetooth needs no `Backend`: it is runtime state that BlueZ owns and keeps itself, with nothing to store or generate,
and no competing stack. `crates/core/src/bluetooth/` has a `Bluez` handle on the system bus (zbus): one
`GetManagedObjects` call gives a snapshot of the adapters and devices, the actions are D-Bus calls, and a stream of
`PropertiesChanged`, `InterfacesAdded`/`Removed` and `NameOwnerChanged` signals (without the noise of signal strength)
tells the page to read a new snapshot. Pairing registers our agent (`org.bluez.Agent1`, capability `KeyboardDisplay`)
before each `Pair`, without `RequestDefaultAgent`, so BlueZ asks it only about our pairings; it answers only calls from
the owner of `org.bluez` and hands each question to the page as a prompt. _Cancel_ on a row sends `Disconnect` during a
`Connect` and `CancelPairing` during a `Pair`, and drops the result of the canceled call. Turning the radio off cancels
them the same way before it sets `Powered`, since BlueZ may hold the change while a connection attempt runs. The page
runs `StartDiscovery` while it is on screen and the radio is on, or with `app.bluetooth_search = "manual"` only for 30 s
after _Search_. `bluetooth::rfkill` reads `/dev/rfkill` for the soft and hard block and lifts a soft block by writing
one `RFKILL_OP_CHANGE_ALL` event. A page's "Advanced…" button starts a specialist tool from `delegate`
(blueman-manager), found in `PATH`.

BlueZ's `org.bluez.Battery1` has only a percentage, so `bluetooth::battery` adds whether a device charges. The snapshot
asks UPower on the same bus: `GetNameOwner` first, then `EnumerateDevices` and the `org.freedesktop.UPower.Device`
properties `State`, `Percentage`, `BatteryLevel`, `IsPresent`, `PowerSupply`, `NativePath` and `Serial`, sent to the
owner's unique name so the questions can never start UPower. UPower gets 2 s. The snapshot also reads
`/sys/class/power_supply/*` on the blocking thread pool (`blocking`), read-only and only on the system bus: `scope` and
`type` of each supply, and only of those with scope `Device` and type `Battery` also `status`, `capacity`,
`capacity_level`, `serial_number` and `present`. A battery belongs to a connected BlueZ device (a device paired with two
adapters has its address twice; only the connected one is live) if its native path is the device's object path (UPower's
own copy of a BlueZ battery) or its serial is the device's address, compared without case and only when it is a
well-formed address (a kernel driver such as hid-logitech-hidpp puts the address of a Bluetooth device there). Of
several, the one that knows whether it charges wins, then the kernel's; batteries that power the computer never match.
UPower's 0 % without a state counts as no level, so BlueZ's percentage stays. A driver with another serial (a USB
receiver's, an empty one) can't be tied to a device, which then shows BlueZ's percentage; nothing is guessed from names
or models. Without a match the charging state stays unknown and the page claims nothing about it. The change stream also
follows UPower (`PropertiesChanged` of the shown properties only, `DeviceAdded`/`DeviceRemoved`, its name owner), but
not the display device and the batteries that power the computer, as the last snapshot found them. The kernel's supplies
report nothing, so without UPower the page reads a snapshot every 30 s while a paired device is connected or a device's
battery is among the supplies.

With UPower the snapshot reads the kernel's supplies too, for the devices UPower leaves out: for a Logitech mouse the
kernel says `online` 0 while it charges, and UPower 1.91 takes it off its list just then. While such a device is
connected, or one whose battery nobody knows the charging state of, the page reads a snapshot every 30 s as well, so it
sees when the device starts to charge or is full.

## Network

The network needs none either: NetworkManager owns the connections and their passwords. `crates/core/src/network/` has a
`NetworkManager` handle on the system bus: `GetManagedObjects` on `/org/freedesktop` and `GetSettings` of each saved
connection give a snapshot of the devices (with their IP configuration), access points, saved and active connections;
Wi-Fi networks are the access points of one SSID that are joined the same way (`Joining`: freely, with a key, a password
or a sign-in) merged, so an open network never stands in for one of the same name with a password, sorted by signal
level (the four bars) so small changes don't reorder them. The actions are D-Bus calls: `WirelessEnabled` and `Enable`
(polkit), `RequestScan`, `ActivateConnection` (a saved connection, the best one for a device with "/", a VPN),
`AddAndActivateConnection` for a new or hidden network, `Disconnect`, `DeactivateConnection` and `Delete`, and
`AddConnection` of the settings object for a new WireGuard, OpenConnect or OpenVPN connection. The page asks for a scan
every 15 s while it is on screen and Wi-Fi is on, or with `app.wifi_search = "manual"` for one after _Search_, which
waits until the device's `LastScan` moves on (at most 15 s). A new connection is built as `nmcli device wifi connect`
builds it: no `connection.permissions` (every user), the password with `psk-flags` 0 (kept by NetworkManager),
`key-mgmt` from the access point's flags (`wpa-psk`, `sae`, `owe`). An 802.1X network (`network::enterprise`) gets a
connection only for the user of the session (`connection.permissions` `user:<name>:`, the name from the passwd entry),
as GNOME Settings makes it, with `key-mgmt` `wpa-eap` and the `802-1x` setting: the method (`peap`, `ttls` with
`phase2-auth` `mschapv2` or `pap`, `tls` with `client-cert`, `private-key` and its password), the secrets with flags 0,
files as `file://` paths that NetworkManager reads where they are, and the server check: `system-ca-certs` with a
required `domain-suffix-match` (the system's CAs alone would accept any server with a public certificate), a `ca-cert`
file with an optional domain, or none. A WireGuard connection (`network::wireguard`) is built as
`nmcli connection import type wireguard` builds it: the keys with flags 0, an IP family without an address `disabled`,
the DNS servers with the search domain `~` unless the file has search domains, plus `autoconnect` off and an interface
name of its own (`wg-` and the name, cut to 15 bytes, numbered when taken by a device or another connection). Its
`.conf` file is read by our own parser, as nmcli's importer refuses any file whose name isn't an interface name and
saves without a preview: unknown keys and the `wg-quick` ones (`PreUp`, `PostUp`, `Table`, `SaveConfig`, `FwMark`) are
listed and left out, never run. A new private key comes from the OS's random bytes (`getrandom`), clamped as `wg genkey`
does, its public key from X25519 (`x25519-dalek`). OpenConnect and OpenVPN connections (`network::new_vpn`) are saved
for every user with `autoconnect` off and only the `vpn` data needed to reach the server: OpenConnect's `gateway` and
`protocol`, with the flags 2 for `cookie`, `gateway`, `gwcert` and `resolve` as the plugin's editor writes them;
OpenVPN's `remote`, `connection-type` (`password`, `tls`, `password-tls`), `ca`, and `username` or `cert` and `key`,
with `password-flags` and `cert-pass-flags` 2, so passwords are asked when the VPN connects. `has_vpn_plugin` looks for
the plugin's `.name` file as the agent does. Any other VPN file goes to
`nmcli connection import type <type> file <path>` (an argument array; nmcli found in `/usr/bin`, `/bin`,
`/usr/local/bin`), whose error is shown as plain text; `new_vpn::file_kind` tells the type from the file: an
`[Interface]` section is WireGuard's (read by our parser), `.pcf` or a `[main]` section vpnc's, `.ovpn` or OpenVPN's
directives (`client`, `remote`, `dev`, `proto`) OpenVPN's, a `conn` section Libreswan's. `wait_connected` follows an
active connection until it is up, or reports why it ended: the device's state reason, or for a VPN the reason of its
`StateChanged` signal; `connect_vpn` subscribes to that signal before it activates the VPN, because NetworkManager asks
our agent for the secrets at once and a VPN that fails then can end before `ActivateConnection` returns. The change
stream takes every signal of NetworkManager under `/org/freedesktop` and `NameOwnerChanged`, without traffic counters,
`LastSeen`/`LastScan` and NetworkManager's old duplicate `PropertiesChanged` signals. Our secret agent
(`org.freedesktop.NetworkManager.SecretAgent` at its fixed path, registered as `io.github.mowi12.SwayThings` with the
capability `VPN_HINTS`) is registered while the page is on screen and until a connection it started has finished, and
again when the owner of `org.freedesktop.NetworkManager` changes (NetworkManager forgets agents when it restarts). It
answers only NetworkManager: for WPA and WPA3 Personal passwords when it may ask the user, and for the `vpn` secrets of
a VPN connection through its plugin's auth dialog (`network::vpn`). The plugin's `.name` file is looked up as libnm does
(`NM_VPN_PLUGIN_DIR`, `/usr/lib/NetworkManager/VPN`, `/etc/NetworkManager/VPN`; only files of root or the user that
nobody else may write), matched by `service` or `aliases`; its `[GNOME]` group names the `auth-dialog` (a bare name is
in `/usr/libexec`) and whether it supports `--external-ui-mode` and hints. The dialog is started with an argument array
as GNOME Shell starts it (`-u` UUID, `-n` name, `-s` service, `-i` when it may ask, `-r` when the old secrets failed,
`-t` per hint), reads the VPN's data and secrets from stdin and answers on stdout: key and value lines up to an empty
line, then it gets `QUIT` and ends by itself; in external UI mode a key file whose fields with `ShouldAsk` the page asks
for in a dialog of its own. `CancelGetSecrets` ends a running dialog. OpenConnect VPNs don't use the plugin's dialog,
which fails for some servers: the agent signs in itself (`network::openconnect`), as nmcli does. It runs
`openconnect --authenticate` (found in `/usr/sbin`, `/sbin`, `/usr/local/sbin`, then the `bin` directories) in the
C.UTF-8 locale with the profile's settings as `--option=value` (`protocol`, `useragent`, `reported_os`, certificates,
proxy, token mode), its passwords and the token's secret in a file for `--config` that only the user can read, and the
server after `--`, plus `--external-browser=xdg-open` for web sign-ins. openconnect asks one field at a time on stderr,
a prompt without a line break (ending in a colon, or followed by half a second of silence) and a line read from stdin;
its progress lines are recognized by their beginnings, and the other lines are the server's message for the next prompt.
A field is secret unless its label names a user, account or group; `LABEL [a|b]:` is a choice. Each prompt is a step of
a `SignIn`, which the page shows in one dialog; an answer has its line breaks taken out. The `COOKIE`, `CONNECT_URL`
(else `HOST`), `FINGERPRINT` and `RESOLVE` it prints become the `cookie`, `gateway`, `gwcert` and `resolve` secrets. A
prompt to accept a certificate that failed verification ends the sign-in. Why it failed (no openconnect, the
certificate, the server's last message) is noted for `connect_vpn`. Before it connects an OpenConnect VPN, `connect_vpn`
gives a profile without them the flags 2 (not saved) for `cookie`, `gateway`, `gwcert` and `resolve`, as the plugin's
editor does (`Update`, with the secrets NetworkManager keeps): NetworkManager drops secrets from an agent for keys it
takes to be stored, which a profile made with `nmcli connection add` would lead to. Nothing is stored by Sway Things:
the secrets go back to NetworkManager, which keeps them as their flags say; those left to an agent are asked for again
(no keyring). A sign-in can be remembered field by field (`network::remember`). A field may be remembered if it isn't
secret (a user name, a group) or is the first secret one (the password, also when asked again); a later secret one, such
as a one-time code, changes each time (`VpnPrompt::may_keep`, `SignInStep::Ask`'s `may_keep`). `VpnPrompt::keep` and
`SignIn::keep` turn the user's choice per field into a `Keep`: the answers to remember and the remembered ones to
forget. Once the VPN is up, `remember_sign_in` applies it through `Update`, with the secrets NetworkManager keeps; while
it keeps none, `GetSecrets` says no agent had them (`AgentManager.NoSecrets`), which counts as none, and any other error
stops it, so kept secrets are never lost. Answers are kept in the connection's VPN secrets with flags 0: a plugin's
under their own keys, so the plugin asks only for what is missing, and our OpenConnect answers as
`form:sway-things:<prompt>`, which NetworkManager-openconnect accepts without a word, as it does GNOME's
`form:<form>:<field>`. The next sign-in fills in a remembered answer when openconnect asks that prompt the first time;
asked again, it was refused, and the field starts empty. A VPN whose data has a kept secret (flags 0, not one of the
four of the sign-in) is `remembered`; `forget_sign_in` drops the OpenConnect answers and gives each kept plugin secret
the flags 2 (asked every time). Without an auth dialog (only the plugin's KDE part, or its GNOME package missing) the
agent answers `NoSecrets` and notes it, so `connect_vpn` reports which plugin's GNOME part is missing. For `802-1x` it
asks for the account's password (PEAP, TTLS) or the private key's (TLS) and answers it under `password` or
`private-key-password`. Everything else (WireGuard, whose keys are in the connection, and other EAP methods) gets
`NoSecrets`, so another agent can answer. `delegate` starts nm-connection-editor: the whole editor,
`--create --type=802-11-wireless`, or `--edit` with a connection's UUID, which is checked to be one before it becomes an
argument.

## Sound

Sound needs none either: the sound server (PipeWire with WirePlumber, or PulseAudio) owns the defaults, volumes and
profiles and remembers them. `crates/core/src/sound/` speaks the PulseAudio protocol through libpulse, which
pipewire-pulse serves too. `Sound` runs libpulse's threaded main loop: every call into libpulse holds the loop's lock
(let go even if the binding panics over an operation libpulse refuses at once, which becomes an error), the callbacks
only send what they got into an `async-channel`, and the async methods await it, so the core stays executor-agnostic and
the GUI never blocks. A snapshot holds the server with its defaults, the outputs (sinks) and inputs (sources, without
the monitors of the outputs) with volume per channel, mute and ports, the cards with their profiles, and the streams of
the apps that play (sink inputs) and record (source outputs), our own level meter left out. `changes()` ticks on every
state change of the connection and every event of `subscribe`; reading gives a tick back only when it took one while
waiting for the connection, so reading never asks for the next read. Without a server, or after it went away (a restart
of pipewire-pulse), the context fails and the next snapshot connects again, at most once a second (`generation()` counts
the connections, so the page starts its level meter again on a new one); a call on a connection that isn't ready becomes
`Unavailable` (checked with the main loop's lock held, so the state can't change before the call); any other call
libpulse refuses makes the binding panic over a null operation, which is caught and becomes the context's error. That
relies on panics unwinding, as in every profile of the workspace: built with `panic = "abort"`, such a refusal would end
the app. `changes()` holds at most one tick, which is all a tick says, so a holder that never reads it (the CLI's
doctor) builds up no backlog. `NOFAIL` isn't used, since it only waits for the first connection. The actions set the
default output and input (the streams that follow the default move along by themselves, on PipeWire and on PulseAudio
since 15.0; moving them would pin them; `Sound::learn` then waits until the connection reports the new default, and
after a second without it makes a new connection, since WirePlumber may leave out those that are there), volume (scaled
on the loudest channel, so the balance stays), mute and port of a device, volume and mute of a stream, and the profile
of a card. `Meter` measures an input's level with a recording stream (one float channel at 8 kHz) and keeps only how far
the samples swing, 25 times a second, in decibels from -50 to 0. The server's own peaks (`PA_STREAM_PEAK_DETECT`) would
count the constant offset some digital microphones have, so silence would look loud. It keeps the input awake while it
runs: on PipeWire, a stream with `PA_STREAM_DONT_INHIBIT_AUTO_SUSPEND` is passive and gets nothing from an input no app
records from. The stream has the property `stream.monitor = true`, and WirePlumber's Bluetooth autoswitch
(`bluetooth.autoswitch-to-headset-profile`) ignores such streams, so the meter doesn't switch a headset from A2DP to
HSP/HFP by itself. A headset in A2DP has no microphone: WirePlumber offers a silent input for it
(`bluez5.loopback = true`), which `Snapshot::is_asleep` tells from the profile of its card. `Meter::wake` leaves the
property out and records like an app, so the headset switches until the meter is dropped, and WirePlumber switches it
back a moment later. Privacy indicators that list the streams recording from a microphone, such as waybar's privacy
module, may show the microphone in use while the meter runs, which is true: it reads the microphone, only while the page
is on screen. The stream and its read callback (on libpulse's thread) share an `Rc<RefCell<…>>`, sound only because
every touch happens with the main loop's lock held. A stream that is dropped while the server still makes it can't be
ended yet and would go on recording, so `Sound::give_up` keeps it until it is there. The volume of alert sounds is left
out: `libpulse-binding`'s stream-restore write hands libpulse a Rust array where it expects C structs, and a fix would
need unsafe code. The page shows volumes up to 100 %, or 150 % with `app.sound_above_100`; `delegate` starts
pwvucontrol, else pavucontrol, for the rest.

## Printers

Printers are no `Backend` either: CUPS owns the queues, the default printer and the jobs, and keeps them.
`crates/core/src/printers/` talks IPP to the local CUPS. Neither the `ipp` crate (its client is built on reqwest and
tokio) nor libcups (FFI needs `unsafe`) fits, and the output of `lpstat` depends on the locale, so the module has an IPP
encoder and decoder of its own (`printers::ipp`, RFC 8010: groups, every value tag, collections nested at most 16 deep,
strings that aren't UTF-8 kept lossy, at most 100,000 values a message, never a panic, property-tested on arbitrary and
cut-off bytes) and the bit of HTTP/1.1 it needs (`printers::http`: one `POST` per connection with `Connection: close`,
answers with a length or chunked, read as the bytes come with the header taken apart once, at most 8 interim answers, a
body of at most 4 MiB (the answers of a CUPS with 20 printers are about 20 KiB), two different `Content-Length`s
refused, a timeout per request), on async-io like the rest of the core. `Cups::local` finds CUPS as libcups does:
`CUPS_SERVER`, the `ServerName` of `~/.cups/client.conf` or `/etc/cups/client.conf`, the domain socket
(`/run/cups/cups.sock`), else `localhost:631` (another port on `127.0.0.1` or `[::1]` as given); a server on another
host is an error the page shows, since Sway Things only manages this computer's CUPS and makes no network requests.
Without a server set, or with a loopback address at port 631, the socket or the port is chosen again for every request
(`Endpoint::Default`), as libcups does for each connection: systemd's `cups.socket` only makes the socket and removes it
when stopped, so a CUPS started while the page is open is found, over the socket that `PeerCred` needs. A snapshot is
three reads: `CUPS-Get-Printers` (name, description, location, model, device URI, state, reasons, message, accepting,
shared, temporary, type, `marker-*`), `CUPS-Get-Default` and `Get-Jobs` (not completed, of every user); the user's own
default comes from the `Default` line of `~/.cups/lpoptions`, which is only read, when the page comes on screen rather
than with every snapshot. Every string from CUPS is cleaned of control characters; reasons become words with their
severity (`media-empty-error` → _Out of paper_, `offline-report` → _Offline_). The actions are `Pause-Printer`,
`Resume-Printer` with `CUPS-Accept-Jobs`, `CUPS-Set-Default`, `CUPS-Delete-Printer`, `CUPS-Add-Modify-Printer` (a new
driverless printer with `ppd-name=everywhere`, which makes CUPS ask the printer for its attributes and build the driver,
and `printer-is-shared=false`, since CUPS shares a new queue while `DefaultShared` is on, as it is by default; or the
description, location and sharing), `Cancel-Job` and `Print-Job` of a test page (CUPS's `testprint`, else cups-filters'
`default-testpage.pdf`, else a one-page PDF of our own; a document CUPS has no filter for moves on to the next). `add`
reads the queues first: a name taken since the page chose it gets a free one like it, since `CUPS-Add-Modify-Printer`
would change the queue that has it. CUPS 2.4.10 keeps the queue of a printer it couldn't add; `add` removes it again,
which only ever is the queue it made. Every request names the user (`requesting-user-name`, without control characters
or spaces). **Authorization:** when CUPS answers `401` over its domain socket and offers `PeerCred`, the request goes
again with `Authorization: PeerCred <user>`: CUPS checks the socket's peer credentials, so members of its `SystemGroup`
change printers without a password and owners cancel their jobs. When CUPS still refuses (`401`, `403`, or IPP's
`client-error-forbidden`, `-not-authenticated`, `-not-authorized`), a change goes to cups-pk-helper
(`org.opensuse.CupsPkHelper.Mechanism` on the system bus) with `ALLOW_INTERACTIVE_AUTH`, so the user's polkit agent asks
for an administrator's password: `PrinterSetEnabled`, `PrinterSetAcceptJobs`, `PrinterSetDefault`, `PrinterDelete`,
`PrinterAdd` (then enabled and accepting, as GNOME Settings does), `PrinterSetInfo`, `PrinterSetLocation`,
`PrinterSetShared` and `JobCancelPurge`. Without cups-pk-helper the error names it and the group to join (`lpadmin`,
`wheel` or `sys`, whichever `/etc/group` has); a refusal of polkit says that no agent may be running. Sway Things never
asks for, sends or keeps a password. **Discovery:** `Discovery` has its own connection to the system bus, subscribed to
Avahi's `ServiceBrowser` signals before it creates the browsers for `_ipps._tcp` and `_ipp._tcp`, so none is missed on
any Avahi version; it resolves only the TXT record of a new service (`AVAHI_LOOKUP_NO_ADDRESS`; `ty` is the model,
`note` the location, `rp` and the host name tell whether it is set up already), several side by side, so one that
doesn't answer within 5 s holds up none and shows by its name, merges the announcements of one printer (both types,
every interface and protocol; the secure one wins) and leaves out the queues our own CUPS shares (announced from this
computer with `printer-type`, or from this computer without an answer), which would print to themselves. It keeps track
of at most 200 printers, and leaves out services whose domain isn't a host name (`[A-Za-z0-9.-]`). A printer found
becomes a device URI of its service name (`ipps://Name._ipps._tcp.local/`), which CUPS resolves through Avahi itself
when it adds the printer; Sway Things never contacts a printer. Dropping the `Discovery` closes its connection, and
Avahi frees its browsers. **Live:** `printers::Watch` holds a pull subscription (`Create-Printer-Subscriptions` on
`ipp://localhost/`, `notify-pull-method=ippget`) to the printer and job events, except `job-progress`, with a lease of
120 s that it renews every 60 s, so one left behind by a closed app ends by itself. CUPS doesn't wait for events
(`Get-Notifications` answers at once), so the page still asks every 2 s while it is on screen, not while its window is
suspended on a hidden workspace, but with one `Get-Notifications` instead of the three reads of a snapshot, and reads
the snapshot only after an event, and every 30 s in any case (the ink levels, or a default printer changed by another
tool, may change without one). A subscription CUPS no longer has (it expired, or CUPS restarted) is made again; where
CUPS refuses one (`MaxSubscriptions`), every poll reads a snapshot, and it tries again after 60 s. The page reads at
once when it comes on screen and after every action, and cancels the subscription when it goes off screen. `delegate`
starts system-config-printer for printers that need a driver; without it, the page opens CUPS's web interface at the
port it reaches CUPS on.

## Scanners

Scanners aren't a `Backend` either: SANE owns them. `crates/core/src/scanners/` runs SANE's `scanimage` (sane-utils,
sane-backends), always as an argument array, never through a shell, with the device name as one argument
(`--device-name=NAME`); libsane through FFI would need `unsafe`. **Listing:** `scanimage -f` with a format of our own
(`%d`, `%v`, `%m`, `%t` separated by U+001F, which no name holds) gives a line per device, read by `scanners::list`
(which reads `-L`'s lines too); webcams of the v4l backend are left out, a device name with control characters is left
out (it couldn't be passed back), the rest is cleaned of them. How a scanner is connected comes from its device name:
`airscan:e…`/`airscan:w…` and `escl:` are driverless on the network (eSCL, WSD), or on USB through ipp-usb when their
address is the loopback one; `net:` is another computer's saned; a backend's name with `usb` in it is USB. Listing runs
off the main loop with a timeout of 45 s (sane-airscan waits a few seconds for answers from the network) and only when
the page comes on screen or on _Search Again_, since SANE has no change events. **Avahi:** `Discovery::scanners` browses
`_uscans._tcp` and `_uscan._tcp` like the printers' discovery (above), but keeps the services this computer announces,
which are USB devices that ipp-usb serves; the page listens for 3 s beside the listing. `scanners::sees` tells whether
SANE lists a scanner Avahi finds: sane-airscan names its devices after the service and gives that name as the model,
SANE's escl backend gives the model the scanner announces (`ty`). **What is missing** (`scanners::look`, read from files
only, below a root the tests replace): scanimage in `PATH`; sane-airscan as `libsane-airscan.so*` in `/usr/lib/sane`,
`/usr/lib64/sane` or a multiarch directory; ipp-usb installed (`PATH`, `/usr/sbin`) and running (`/proc/*/comm`); the
USB devices plugged in (`/sys/bus/usb/devices`), those with an interface of class 7, subclass 1, protocol 4 (IPP over
USB), and those libsane's udev hwdb or rules mark (`usb:vXXXXpYYYY*`, `ATTRS{idVendor}`/`ATTRS{idProduct}`), whose
device file in `/dev/bus/usb` the user must be able to read and write (`access(2)`), with its group from `/etc/group`;
and the distribution's package manager from `os-release`, for
[how to install what is missing](Backends.md#installing-what-is-missing). The hints and `sway-things doctor`'s
_Scanners_ section come from that
([Sway Reference](Sway-Reference-Services.md#sane-scanimage-and-the-driverless-scanners)). **Options:**
`scanimage --device-name=NAME --all-options` is read by `scanners::options`: the sources (glass, feeder, both sides),
the modes (color, gray, black and white, by the names the backend gives them: `Lineart`, `Binary`, …), the resolutions
(a list as it is, a range as the common values within it) and the area from `-x` and `-y` in mm, which gives the paper
sizes that fit (A4, Letter, Legal, A5, A6, 1.5 mm forgiven; Letter first in the Americas' locales). Only what the
scanner offers is offered, with its own values. **Scanning:**
`scanimage --device-name=NAME --format=F --progress --batch=DIR/page-%04d.EXT` with `--batch-count=1` for one page, or
without for every sheet of the feeder, then the device's options as separate arguments (`--source`, `--mode`,
`--resolution`, `-l 0 -t 0 -x -y`). The pages go into a directory of ours,
`$XDG_CACHE_HOME/sway-things/scans/scan-PID-TIME-N` (mode 0700, removed with the dialog; ones older than a day that a
crash left are removed); `--batch` works on every SANE version, unlike `--output-file` (1.0.28). The progress comes from
standard error (`Progress: N%`, `Scanning page N`); the rest of it, at most 16 KiB, is the error's details. A cancel
sends `SIGTERM`, which makes scanimage cancel the scan with the scanner, and `SIGKILL` 5 s later if it still runs; the
process isn't waited for until then, so its id can't be reused. scanimage that said `Batch terminated` (the end of every
batch, also after an error) gets 10 s to end, then it is killed: it can hang for good in `sane_exit` with its pages
written, and its errors are then read from its output alone. Exit statuses and messages become words (`Problem`): busy,
cover open, paper jammed, feeder empty (the normal end of a feeder scan once a page is in), no access, gone. **Saving:**
`scanners::save` writes the one file the user picked in the file chooser: the page as scanimage wrote it (PNG, JPEG,
TIFF), or a PDF of all pages from `scanners::pdf`, our own writer: JPEG pages go in as they are (`/DCTDecode`, the size
from the frame header), black and white pages come as PNM bitmaps and go in run-length encoded (`/RunLengthDecode`,
`/Decode [1 0]`), each page as large as the paper at the resolution it was scanned at. So PDF needs neither img2pdf nor
ImageMagick nor a scanimage with `--format=pdf` (1.1.1), only JPEG support, and pages of the glass and the feeder go
into one PDF. The file is written next to its place and renamed into it (`atomic::write_bytes`), so a failure never
leaves half a file. `delegate::scan_app` finds Document Scanner (`simple-scan`), Skanpage or XSane for what scanning
here doesn't do.

## Region and time

The system clock isn't a `Backend` either: systemd-timedated owns the time zone, automatic time and the clock.
`crates/core/src/region/` has a `Timedate` handle on the system bus (zbus). `GetAll` on `org.freedesktop.timedate1`
gives the `Clock` (`Timezone`, `NTP`, `CanNTP`, `NTPSynchronized`), `ListTimezones` the zones for the dialog; the
changes are `SetTimezone`, `SetNTP` and `SetTime` (microseconds since the epoch, not relative), each with `interactive`
true and the message flag that allows interactive authorization, so the user's polkit agent asks for an administrator's
password (timedated's actions are `auth_admin_keep`). A refusal (`AccessDenied`, `InteractiveAuthorizationRequired`, a
polkit error) becomes `Error::Denied`, and `region::Change::command` gives the `timedatectl` command that does the same
in a terminal, where polkit asks through `pkttyagent`; it is only shown, with _Copy_, never run. A name nobody owns (no
systemd) is `Error::Unavailable`. The change stream follows `PropertiesChanged` on timedated's object only: timedated
quits when idle and the bus starts it again on the next call, which changes nothing. `NTPSynchronized` isn't reported as
a change, so the page reads the clock every 5 s too. `region::zones` reads the system's tzdata through jiff
(`/usr/share/zoneinfo`, or `$TZDIR`; no bundled copy) for the abbreviation, offset and local time of a zone, and turns
the date and time picked in the clock's dialog into the moment in the system's zone (a time skipped when the clocks go
forward counts as the time after the gap).

The language of the whole system is what `LANG` in `/etc/locale.conf` says. A change of it (`SystemLocale::wanted`)
starts from the variables localed has, since `SetLocale` replaces them all: variables the page doesn't show, such as
`LC_MESSAGES`, stay.

The language and the formats are the user's own settings (`region.language`, `region.formats`; empty means not set),
which go into Sway Things' environment.d file ([Environment](Backends-Desktop-Integration.md#environment)): the language
writes `LANG`, `LC_MESSAGES` and every category of formats, so formats the system sets in `/etc/locale.conf` can't win
over it, and formats set on their own (every `LC_*` but `LC_MESSAGES`, `LC_CTYPE` and `LC_COLLATE`) come later in the
registry and replace those. Values are checked to be UTF-8 locale names (`de_DE.UTF-8`, `sr_RS.UTF-8@latin`), so nothing
else reaches the file. `region::locales` lists the installed UTF-8 locales from `locale -a -v` (its `codeset` line: a
locale installed as `aa_ER` can be UTF-8 too), each spelling written as `ll_CC.UTF-8[@modifier]`, and names them in the
user's language from iso-codes (`/usr/share/iso-codes/json`, the catalogs `iso_639-3` and `iso_3166-1`). The preview
runs `locale -k LC_TIME LC_NUMERIC LC_MONETARY LC_PAPER LC_MEASUREMENT` with the locale as `LC_ALL` (a warning on stderr
means it isn't installed) and formats a date, a time, a number and money from those keywords itself. `locale` always
runs with an argument array, never a shell. The line that adds a missing locale comes from the distribution's family
(os-release `ID` and `ID_LIKE`).

The system's language and formats belong to systemd-localed: `region::localed` reads its `Locale` property and sets it
with `SetLocale` (interactive, polkit's `auth_admin_keep`), the formats apart from the language as every category of
formats. As with timedated, a refusal gives the `localectl set-locale` command to copy, and a system without localed is
`Error::Unavailable`.

## Power

`crates/core/src/power/` has no `Backend` either: the profile and the charge limit are live state the daemons keep, and
nothing is stored. Both talk to the system bus (`power::Bus`, a `dbus::Endpoint`); every change is a call polkit guards
with `allow_active`, so the session at the computer needs no password, and `AllowInteractiveAuth` is set for other
setups. The facts behind it are in the [Sway Reference](Sway-Reference-Services.md#power-profiles-and-batteries).

- **The profile** (`power::PowerProfiles`): `GetAll` on `org.freedesktop.UPower.PowerProfiles` (power-profiles-daemon
  0.20 and later, tuned-ppd), else on `net.hadess.PowerProfiles`; the name that answered is kept for the next calls.
  `Profiles` has the active profile, the ones offered (`Profiles`, in the order power saver, balanced, performance;
  names the daemon doesn't define are left out), why performance is reduced (`PerformanceDegraded`, in plain words for
  `lap-detected` and `high-operating-temperature`), the apps that hold a profile (`ActiveProfileHolds`) and
  `BatteryAware` (0.30 and later; `None` before). `set_profile` and `set_battery_aware` set the properties through
  `org.freedesktop.DBus.Properties.Set`. `changes` yields on `PropertiesChanged` at both objects and on both names
  coming or going, so a daemon that starts later shows without polling.
- **The batteries** (`power::Upower`): `EnumerateDevices`, then `GetAll` per device; a battery of the computer is type 2
  with `PowerSupply` and `IsPresent` (a mouse's battery is on the Bluetooth page). `Battery` has the charge, the state
  (pending charge reads as _plugged in, not charging_), the time to empty or full, the health (`EnergyFull` against
  `EnergyFullDesign`, since `Capacity` stops at 100), the charge cycles (`ChargeCycles`, none below 0), the technology
  and the charge limit. `changes` yields on `PropertiesChanged` under `/org/freedesktop/UPower/devices`, on UPower's own
  signals and on its name coming or going.
- **The charge limit** (`ChargeLimit`): what is in effect is the kernel's, read from
  `/sys/class/power_supply/<NativePath>/charge_control_*_threshold` (an end below 100 is a limit), not UPower's switch,
  which knows only itself. `limit_sources` finds the files that set the thresholds at boot: tmpfiles.d entries, TLP's
  settings, udev rules and systemd units that write `charge_control_*` (`/etc` only, read in `blocking::unblock`). A
  limit such a file sets, or one in effect that UPower didn't set, is `set_elsewhere`: switching it through UPower would
  write 95–100 and undo it, so the page doesn't. Otherwise `Upower::set_charge_limit` calls `EnableChargeThreshold(b)`
  (UPower 1.90.5 and later, `ChargeThresholdSupported`).
- **Changing the limits** (`power::limit`): the thresholds are root's and UPower ignores its hardware database once it
  has values, so `set_command` builds a command for the user to run: it writes
  `/etc/tmpfiles.d/sway-things-battery.conf` (`LIMIT_FILE`) with the two `w` lines in the order the kernel takes from
  the current values, and applies it with `systemd-tmpfiles --create`, so the limit holds now and at every start.
  `remove_command` removes that file and writes an end of 100, then a start of 95 as UPower does: a lower start left in
  place would still hold a battery above it. The supply name must be letters, digits, `_` and `-`; Sway Things never
  runs either command.
- **The command line** (`sway-things power-profile get|set`) uses the same `PowerProfiles` on the system bus.
- **The lid and the power button** (`power::logind`): `Logind::actions` reads `GetAll` of
  `org.freedesktop.login1.Manager` into `Actions`, what logind does at each `Event` (`HandleLidSwitch`,
  `HandleLidSwitchExternalPower`, `HandleLidSwitchDocked`, `HandlePowerKey`) and when the power button is held down
  (`HandlePowerKeyLongPress`, only shown); a missing value is logind's default, an empty `HandleLidSwitchExternalPower`
  unset, so plugged in does what the lid does on battery (`Actions::follows`). A value this version doesn't know stays
  `Action::Other`, shown as data. The properties are constant, so there is no `changes`: the page reads them again.
  `Logind::offered` is the actions the dialog offers (do nothing, lock, suspend, hibernate, hybrid sleep, suspend then
  hibernate, sleep, power off) without the sleep states whose `Can*` says `na`, and without sleep where logind has no
  `CanSleep` (before systemd 256, elogind). `drop_in_command` builds a command for the user to run: it writes
  `/etc/systemd/logind.conf.d/90-sway-things.conf` (`DROP_IN`, a high number, as the last drop-in wins) with every
  event's value under `[Login]`, and has logind read it with `systemctl reload systemd-logind`, which keeps the
  sessions; an `Other` value is refused. `remove_command` removes the file the same way. Both only where systemd runs
  the computer (`takes_drop_in`, `/run/systemd/system`); elogind is only read. The facts are in the
  [Sway Reference](Sway-Reference-Services.md#loginds-lid-and-power-button).
