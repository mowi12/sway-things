# UX Concept: Connections

> Part of the [UX Concept](UX-Concept.md), which has what every page shares (window layout, rows, navigation, the apply
> model, indicators). How the pages of the sidebar's Connections group behave beyond the rows of their settings.

## Bluetooth

The Bluetooth page shows BlueZ's live state; nothing of it is stored by Sway Things, so it has no reset, no indicators
and no generated file.

- **Bluetooth section:** a switch for the radio, its subtitle the name other devices see and the address, or _Off_. With
  two or more adapters an _Adapter_ drop-down comes first (not remembered; the first adapter after a restart). A hard
  block (a switch or key) locks the switch. Until BlueZ has answered a change, the switch keeps its new position and is
  insensitive; then it shows BlueZ's state. Turning it off first cancels a connection or pairing that runs. Without
  access to `/dev/rfkill`, the page shows `rfkill unblock bluetooth` with _Copy_. A ⋮ menu next to the switch has
  _Rename…_, the device dialog for the adapter's name (empty: the adapter's own name). Below, _Visible to other devices_
  lets other devices find the computer; its subtitle says how long it stays visible (BlueZ's `DiscoverableTimeout`) and
  the switch follows BlueZ when the time is up. Both act on the selected adapter and are insensitive while the radio is
  off.
- **Off:** while the radio is off, a placeholder _Bluetooth is off_ (icon, title, text) replaces the device sections
  (_My Devices_, _Other Devices_) and points to the switch. The Bluetooth section stays, with _Visible to other devices_
  and the ⋮ menu insensitive. A soft block (airplane mode, `rfkill`) says so and that the switch lifts it; a hard block
  says how to turn the radio back on. The devices come back as soon as the radio is on.
- **My devices:** the paired devices, connected first: icon, name, _Connected_ or _Not connected_ with the battery,
  _Connect_ or _Disconnect_, and a ⋮ menu with _Rename…_ and _Forget…_ (which asks first). The battery reads _Charging,
  60 %_, _Fully charged_ or _Battery 40 %_ (a coarse level for devices without a percentage: _Battery high_), with a
  battery icon in the row (its charging variant while charging). Whether it charges comes from UPower or the kernel;
  where neither knows (BlueZ only), the row shows just the level and no icon, since a battery without the bolt would
  read as not charging. The level's tooltip says that the device estimates it itself, so it can jump while charging and
  right after.
- **Other devices:** the devices around, as BlueZ knows them. _Connect_ pairs, trusts and connects in one step.
- **Connecting and pairing:** while a device connects or pairs, its status reads _Connecting…_ or _Pairing…_ and its
  button _Cancel_ (the ⋮ menu is insensitive). _Cancel_ ends the attempt, as BlueZ does when it fails on its own with a
  device that is off or out of range, and stops a pairing from going on to connect. No message follows a cancel; the row
  goes back to _Not connected_ or _Not paired_.
- **Search:** see [Searching for devices and networks](#searching-for-devices-and-networks).
- **Pairing dialogs:** compare a code (_Pair_ / _Cancel_), type a shown code on a keyboard (the digits typed so far are
  underlined), enter a PIN or a code, or allow a device without a code. A dialog closes when the device cancels.
- **Advanced…:** in the header, while blueman is installed: starts blueman-manager for what the page doesn't do.
- **Not available:** without BlueZ or without an adapter, the page shows a placeholder and updates by itself once either
  appears. While the service doesn't run, it has the command that starts it now and after every restart to copy
  (`sudo systemctl enable --now bluetooth`).

## Searching for devices and networks

Bluetooth and Network search the same way. The app preferences _Search for Bluetooth devices_ and _Search for Wi-Fi
networks_ choose per page between two modes:

- **Automatic** (the default): Bluetooth discovers the whole time the page is on screen and the radio is on; Wi-Fi asks
  for a scan every 15 s. A spinner with _Searching_ next to _Other Devices_ and _Other Networks_ says so. There is no
  _Search_ button.
- **Manual:** opening the page shows what BlueZ and NetworkManager already know, and nothing searches by itself. A flat
  _Search_ button with a refresh icon at the right of the heading starts one search: a Bluetooth discovery of 30 s, or
  one Wi-Fi scan that ends when NetworkManager reports the new list. While it runs, the arrow of the icon turns and the
  button reads _Stop_. The button is insensitive while the radio is off.
- Either way a search stops when the page goes off screen, the radio is turned off or another adapter is chosen.
  Switching the preference shows or hides the button at once.

## Network

The Network page shows NetworkManager's live state; like Bluetooth it has no reset, no indicators and no generated file.

- **Captive portal:** while NetworkManager reports one, a note at the top says the network wants a sign-in, with _Open
  Login Page_ (NetworkManager's connectivity check address in the browser) when NetworkManager has that address.
- **Wi-Fi section:** a switch, its subtitle the network it is connected to or _Off_. With two or more adapters an
  _Adapter_ drop-down comes first (not remembered). A hardware block locks the switch. Without a Wi-Fi adapter the
  section is a hint, and the wired and VPN sections stay usable.
- **Wi-Fi off:** a placeholder _Wi-Fi is off_ (icon, title, text) replaces the known and other networks and points to
  the switch; the wired and VPN sections stay. A hardware block says how to turn Wi-Fi back on. The networks come back
  as soon as Wi-Fi is on.
- **Known networks:** every saved network, the connected one first: a signal icon (four bars), the name, the state and
  security as text (_Connected · WPA2_), _Connect_ or _Disconnect_, and a ⋮ menu with _Details…_ (while connected),
  _Edit…_ (nm-connection-editor) and _Forget…_ (which asks first). Saved networks that aren't around say _Not in range_.
- **Other networks:** the networks around, by signal level and name; for the search see
  [Searching for devices and networks](#searching-for-devices-and-networks). _Connect_ on a secured network asks for the
  password: a field with the eye, checked as NetworkManager checks it, and the note _Saved for all users of this
  computer._ WEP networks offer _Set Up…_, which opens nm-connection-editor. The last row is _Connect to Hidden
  Network…_: name, security (none, WPA & WPA2 Personal, WPA3 Personal) and password. While it connects, the row says so
  with a ring, and a click cancels it. If it fails, the reason is below the row.
- **802.1X networks:** _Connect_ opens a dialog: the sign-in method (PEAP, TTLS, TLS), user name and an optional
  anonymous identity; for PEAP and TTLS the inner authentication (MSCHAPv2, PAP) and the password; for TLS the user's
  certificate, private key and its optional password, each chosen with _Choose File…_. _Check the server_ offers the
  system's certificates (the default, with a required domain like `example.org`), a CA certificate file (the domain
  optional) or _Don't check_, which shows a warning. A note says the connection reads the files where they are, and one
  below says it is saved only for this user. Hidden 802.1X networks stay with nm-connection-editor.
- **Wrong password:** while the page is on screen, and until a connection it started has finished, NetworkManager asks
  the page when a password is missing or wrong: _Wrong password for “Home”_ with a password field; on an 802.1X network
  the account's password or the private key's. Canceling gives up the connection.
- **Details:** a dialog with selectable values: signal, band, security, link speed, addresses, gateway, DNS, hardware
  address.
- **Wired:** a row per device with its state, speed and address and a switch. While the cable is unplugged the row only
  says _Cable unplugged_, without a switch.
- **VPN:** always shown while NetworkManager runs: each VPN and WireGuard connection with its type and state, a switch
  and a ⋮ menu with _Details…_ (while connected), _Edit…_ and _Remove…_ (which asks first, then deletes the connection
  for all users), then _Add VPN…_. That asks for the kind: _WireGuard_, typed in, _OpenConnect_ and _OpenVPN_ while
  their NetworkManager plugin is installed, or _Import from File…_, a file chooser for VPN files (`.conf`, `.ovpn`,
  `.pcf`). The form _Add WireGuard VPN_ (_Import WireGuard VPN_ for a file) has the name, the private key with
  _Generate_ and the public key to copy to the server, the addresses and the optional DNS servers, then under _Server_
  its public key, endpoint, allowed IPs (`0.0.0.0/0, ::/0` by default) with a line that says what goes through the VPN
  (_All traffic goes through this VPN_, _Only 10.44.0.0/24 goes through this VPN_), an optional preshared key and the
  keepalive. Each field shows its error below it, and _Add_ stays off until every field is right. An imported file fills
  the form and its name suggests the connection's: a note says the file holds the private key and can be deleted once
  the VPN works, another lists the lines left out and never run (`PostUp`, `Table`, unknown keys), and further peers
  show read-only under _Other Peers_, to change with _Edit…_. A broken WireGuard file gives an error with the line. _Add
  OpenConnect VPN_ has the name, the server and the protocol (Cisco AnyConnect, GlobalProtect, Pulse Connect Secure,
  Fortinet, F5, Juniper Network Connect, Array Networks), with a note that the server asks for the user name and
  password when the VPN connects. _Add OpenVPN Connection_ has the name, the server, the CA certificate and the
  authentication: _Password_ shows the user name, _Certificates_ the certificate and its private key, _Password and
  certificates_ both; a file is typed in or picked with _Choose…_. Passwords are never in a form: they are asked when
  the VPN connects, where the sign-in offers to remember them. Any other file of _Import from File…_ goes to its plugin,
  which adds the VPN as it is: an OpenVPN, vpnc or Libreswan file. A file of a plugin that isn't installed, or one that
  is none of these, gives an error at the top. The new VPN is saved for all users and starts switched off. A VPN that
  asks for a password or code when it connects gets it through its plugin's auth dialog: the plugin's own window, or,
  when the plugin supports it, a dialog of the page, _Sign in to VPN “Office”_ (_… again_ after a failed attempt), with
  the plugin's text and its fields (a password field for a secret, a text field with the current value otherwise) and
  _Cancel_ / _Connect_. Canceling gives up the connection. Without the plugin's dialog the switch fails with an error
  that names the plugin and says its GNOME package provides the dialog. An OpenConnect VPN signs in through one dialog
  of the page that walks through the server's steps: _Sign in to VPN “Uni”_ with the server's message and the field it
  asks for (username, password, a code; a drop-down for a choice) and _Cancel_ / _Continue_, then _Signing in…_ with a
  spinner until the next field, or _Continue the sign-in in your browser…_ for a web sign-in; it closes once signed in.
  A failed sign-in shows the server's message in the switch's error; a server certificate that fails verification is
  refused.
- **Remembering a VPN's sign-in:** in both sign-in dialogs, the user name, a group and the password each have a
  _Remember_ box under them, off until chosen. A later secret field, such as a one-time code, has none. The chosen
  answers are kept by NetworkManager once the VPN is up, so a refused answer isn't kept. The next sign-in shows them
  filled in with their box ticked; an answer the server refuses is asked again, empty. Unticking a box forgets that
  answer once the VPN is up. _Forget Sign-In_ in the VPN's ⋮ menu, shown while something is remembered, forgets them all
  at once.
- **Advanced…:** in the header, while nm-connection-editor is installed.
- **Not available:** a placeholder while NetworkManager isn't running (with
  `sudo systemctl enable --now NetworkManager`, which also starts it after every restart, to copy) or there is no
  adapter and no VPN at all, and _Networking is turned off_ with _Turn On_; the page updates by itself.

## Printers & Scanners

The Printers & Scanners page shows CUPS's and SANE's live state; like Network it has no reset, no indicators and no
generated file. Its id is `printers-scanners`; `printers` (its id before) and `scanners` open it too. Search finds it by
printer, print, toner, ink, paper, print queue, CUPS, scanner, scan, scanning, document and SANE. It asks CUPS every 2 s
whether anything changed while it is on screen (not while the window is on a hidden workspace) and reads its state again
when something did, at once when it comes on screen and after every action.

- **Printers:** one line per print queue, sorted by title, in the manner of GNOME Settings: a printer icon on a tile,
  the description (else the queue's name) with a _Default_ badge on the default printer, below it the state in words
  (_Ready_, _Printing_, _Paused_, or what stops it: _Out of paper_, _Paper jam_, _Door open_, _Offline_, _Stopped: …_
  with CUPS's message), followed by the warnings (_Toner low_), then the jobs waiting as a small flat button (_2 jobs_)
  that opens the details scrolled to the print queue, with the focus on _Cancel All_ or the first job, and at the end a
  small upright bar per ink or toner in its colors (a cartridge with several inks is striped; the names and levels are
  its tooltip and what screen readers say) and a chevron. A printer that can't print has a warning sign in the warning
  color before its state, which is in the text color, as every message is. A paused printer, or one that rejects jobs,
  shows _Resume_ on its line. The model, the location, the address and sharing are in the details, not on the line.
  Queues CUPS or the print dialog set up by themselves for one job (`printer-is-temporary`) show only while they hold a
  job.
- **Details:** a click on a line opens them, kept up to date while open: the printer's icon, title, state and badge;
  _Set as Default_ (not on the default), _Pause_ or _Resume_ and _Print Test Page_; the ink and toner, a bar with name
  and level each (_Black Toner: 7 %, low_); the print queue of this printer, oldest first, a line per job with its title
  (_Untitled document_ when CUPS keeps it private), owner, state (_Waiting_, _Held_, _Printing_, _Stopped_) and the time
  it was sent (the date too when not today), with _Cancel_, and _Cancel All_ for two or more ("Nothing is waiting to
  print." without); the defaults (below); the description and the location, saved when Enter is pressed in them or the
  dialog closes, and _Shared_, saved at once (other computers see a shared printer while sharing is on for CUPS as a
  whole); the model, the address and the queue's name, selectable; and _Remove Printer…_, which asks first (the queue
  goes for every user, with its jobs) and closes the details once the printer is gone. While something runs, a ring
  turns next to the state. What goes wrong shows below the printer's line and in the details, or below the job it is
  about. _Close_, Escape and the compositor's close end it the same way.
- **Defaults:** in the details, a drop-down each for the paper size, _Two-sided_ (_Off_, _Long edge_, _Short edge_) and
  _Color_ (_Color_, _Grayscale_), with what the printer offers and its default. A choice is saved at once for every
  user, which the section says. The common paper sizes come first, and a list of more than ten has a search field. An
  option with one value is plain text (_Not supported_, _Grayscale only_), one the printer doesn't report has no row,
  and a printer without a driver has no section. The rows are locked while the printer prints ("Can be changed when the
  printer is done") and while anything is being changed. A choice that fails goes back, with the reason below its row.
  When `lpoptions` has something else for the printer, a note below the row says so: "Some apps use “Long edge” from
  ~/.cups/lpoptions instead".
- **Default printer:** _Set as Default_ sets CUPS's default for every user. When `~/.cups/lpoptions` names another
  printer as the user's own default (`lpoptions -d`), apps use that one: the page marks it as the default and a note at
  the top says where it comes from. The page never writes that file.
- **Add Printer…:** at the right of the _Printers_ heading. The dialog is a picker: while it is open it lists the
  driverless printers Avahi finds on the network and on USB, a line each with an icon, the model, the location and
  _Network_ or _USB_; a click on a line adds that printer, and a printer set up at its address already says _Added_ and
  can't be picked. Above the list a spinner says it is looking, then "Click a printer to add it"; after 5 s without a
  printer it says to check that the printer is on, or to type its address. Below, _Or add one by its address_ takes a
  host name, an IP address, or an `ipp://` or `ipps://` address (_Add_ stays insensitive until it is one). Adding names
  the queue after the model (`[A-Za-z0-9_-]`, unique), not shared (the details turn sharing on), and says _Adding “…”…
  CUPS asks the printer what it can do, which can take a minute._; CUPS's error shows in the dialog if the printer is
  offline or not driverless. Without Avahi, the dialog says so and points to the address. Printers that need a driver go
  to _Advanced…_. _Close_, Escape and the compositor's close end it the same way; opening it again shows a new dialog.
- **Authorization:** a change goes to CUPS as the user first; members of CUPS's administrator group (`lpadmin` on Debian
  and Ubuntu, `wheel` or `sys` elsewhere) need no password. For anyone else it goes to cups-pk-helper, whose polkit
  agent asks for an administrator's password. Without cups-pk-helper the error says to install it or which group to
  join; when polkit refuses, it says that no polkit agent may be running. Users cancel their own jobs without either.
- **Advanced…:** in the header: system-config-printer when it is installed, else CUPS's web interface in the browser
  (`http://localhost:631/`, or the port the page reaches CUPS on).
- **Not available:** a placeholder in place of the printers while CUPS isn't running or isn't installed, each with its
  command to copy: `sudo systemctl enable --now cups.socket`, which also makes it ready after every restart, or the one
  that installs it on this distribution. The page updates by itself. A CUPS whose socket the user may not open gets a
  placeholder with that reason instead, since starting it wouldn't help. A CUPS set up to use a print server on another
  computer gets a placeholder saying so: the page only manages the printers of this computer. The scanners stay either
  way.
- **Scanners:** below the printers, a line per scanner SANE lists, as the printers: a scanner icon on a tile, its vendor
  and model (sane-airscan's protocol and address left out), how it is connected (_Network, driverless (eSCL)_, _USB,
  driverless_, _USB_, _Network_) and a chevron; a click opens the scan dialog. A driverless scanner Avahi finds that
  SANE doesn't list gets a line too, with _SANE doesn't see it yet_ and a warning sign, and can't be clicked. SANE has
  no change events and its backends take a few seconds to look on USB and the network, so the list is read when the page
  comes on screen and with _Search Again_ at the right of the heading (a spinner while it runs; "Looking for scanners on
  USB and on the network… This takes a few seconds." the first time), never in the background. Without a scanner: "No
  scanner found. Make sure it is on and connected, then search again."
- **What is missing:** below the list, a line each with a warning sign, selectable: scanimage isn't installed (with the
  distribution's package: `sane-utils`, `sane-backends` or `sane`); sane-airscan isn't installed, naming the scanners on
  the network it would make usable, or, without any scanner, that most scanners are driverless and need it; sane-airscan
  is installed but SANE doesn't list a scanner Avahi finds (search again, check `/etc/sane.d/dll.d`); a device that
  speaks IPP over USB is plugged in but ipp-usb doesn't run (with `sudo systemctl enable --now ipp-usb` to copy) or
  isn't installed; a USB scanner the user can't use, with the group its device file belongs to
  (`sudo usermod -aG <group> $USER` to copy, then log in again), or without a group, that only the user at the
  computer's screen may. `sway-things doctor` reports the same in its _Scanners_ section, with the command as its hint,
  without asking SANE or Avahi.
- **Open Document Scanner:** below, while Document Scanner, Skanpage or XSane is installed (the first of them): it
  starts that app, for several pages from the glass with editing, OCR, and the rest.
- **Scan dialog:** the scanner's name and connection at the top; on the left the preview frame ("Put the document on the
  glass, then preview it here."), on the right what the scanner offers, read with `scanimage -A` while "Reading what the
  scanner can do…" shows: _Source_ (_Glass (flatbed)_, _Document feeder_, _Document feeder, both sides_, or the
  scanner's own name), _Colors_ (_Color_, _Gray_, _Black and white_, by whatever names the backend gives them; color
  first), _Resolution_ (the scanner's values, or the common ones within its range; 300 dpi first), _Paper size_ (A4,
  Letter, Legal, A5, A6 as far as the glass holds them, and _Whole area_; Letter first in the Americas), and _Save as_:
  PDF, PNG, JPEG and TIFF as far as this scanimage writes them (a note names the others: built without them; PDF needs
  JPEG). An option the scanner doesn't have isn't shown. _Preview_ scans the page at a low resolution into the frame
  (not from the feeder, which would take a sheet: the button says so). _Scan_ scans a page, or for a PDF from the feeder
  every sheet in it; a progress bar with "Scanning page 2… 45 %" and _Cancel_ take the place of the buttons, and Escape
  cancels too. With pages that aren't saved yet, Escape asks before it discards them. The page scanned shows in the
  frame; then "2 pages scanned. Save them, or scan another.", _Save…_ (the suggested button), _Scan Another Page_ and
  _Discard_; for an image, which holds one page, "The page is scanned. Save it, or scan it again." and _Scan Again_,
  which replaces it. While pages wait, _Save as_ stays as it was. _Save…_ opens the file chooser in the Documents folder
  with `Scan 2026-11-22 09.31.pdf`; it asks before it replaces a file, and only that file is written, whole or not at
  all, off the main loop while the dialog says _Saving…_ and takes no other action. Then "Saved as “…”." with _Open_
  (the desktop's app) and _Show in Folder_. Errors say what to do in words (busy, cover open, paper jammed, no paper in
  the feeder, no access, the scanner can't be reached, a setting it doesn't take) with scanimage's output under
  _Details_. Closing the dialog cancels a scan that runs and removes the pages that weren't saved.
