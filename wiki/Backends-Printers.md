# Backends: Printers

> Part of the [backends](Backends.md). CUPS, with cups-pk-helper for what needs an administrator and Avahi for finding
> printers.

## CUPS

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

## Default options

`printers::options` reads what a queue offers for the paper size (`media`), two-sided printing (`sides`) and color or
grayscale (`print-color-mode`) from the same snapshot, with the defaults. Temporary queues, classes and queues without a
driver file have none. Sizes come with a name people know, else with their measurements; the limits of custom sizes are
left out. CUPS reports a default that was set for the queue (`lpadmin -o sides-default=…`) before the one of the driver
file, so the last one counts: it is the one print dialogs and `lp` use.

`Cups::set_option` changes the default in the queue's driver file (PPD), which CUPS keeps for driverless printers too:

1. The queue is read. A value it doesn't offer, or a printer that is printing, ends it here.
2. `CUPS-Get-PPD` gets the driver file. `printers::ppd` replaces the value of the `*Default…` line and nothing else:
   line ends, spaces and bytes that aren't UTF-8 stay (property-tested). The paper size has up to four such lines
   (`PageSize`, `PageRegion`, `ImageableArea`, `PaperDimension`). A file over 3 MiB, without the option's choice, or
   without exactly one readable default line for each of them is refused, and nothing is sent.
3. The queue is read again, and a printer that began to print ends it. CUPS starts the running job over when it gets a
   driver file, so pages would come out twice.
4. `CUPS-Add-Modify-Printer` sends the file without any attribute, so sharing, the login, the description, the location
   and whether the queue takes jobs stay. A user CUPS refuses goes through cups-pk-helper's `PrinterAddOption`, which
   makes the same change itself; the printer is checked again just before. It breaks lines over 510 bytes apart, so a
   file with one isn't left to it, and the error names the group to join.
5. CUPS clears the reasons of the printer's state with a new driver file, `paused` among them, so a paused printer is
   paused again.
6. The driver file is read back: cups-pk-helper also answers that all went well when it didn't.
7. Only then the default of the queue itself is settled. One that is reported besides the driver's is deleted
   (`sides-default` with the tag `delete-attribute`, or `PrinterDeleteOptionDefault`). For color, CUPS reports only the
   default of the queue, so `print-color-mode-default` is set to the same value (`PrinterAddOptionDefault`). If this
   step fails, the error says that the new default is saved and that some apps still use the earlier one.

**What is left:** a job that starts between step 3 and the moment CUPS has the file, which are milliseconds, is started
over. Through cups-pk-helper, that lasts as long as the password dialog is open. Warnings such as _Toner low_ are gone
until the printer reports them again.

A request of 16 KiB or more, which a driver file usually is, asks CUPS first (`Expect: 100-continue`). CUPS refuses a
user by the header alone and closes the connection, and the refusal could be lost while the body is still being sent. A
smaller one goes out at once. If the connection closes before everything is sent, an answer that is already there
counts.

`OwnOptions` reads what the user set in `~/.cups/lpoptions`, or `/etc/cups/lpoptions` sets for everyone. Many apps use
that instead, so the page shows a note. Neither file is written.
