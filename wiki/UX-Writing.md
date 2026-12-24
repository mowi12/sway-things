# UX Writing

> Part of the [UX Concept](UX-Concept.md). How the texts of the app read: every string marked with `msg!` (labels,
> subtitles, buttons, notes, errors, dialogs, notifications, the doctor's messages). The command line, the README and
> the wiki don't follow these rules yet.

The rules build on the GNOME HIG ([writing style](https://developer.gnome.org/hig/guidelines/writing-style.html)), the
KDE HIG ([text and labels](https://develop.kde.org/hig/text_and_labels/)), the Microsoft and Google style guides
([semicolons](https://learn.microsoft.com/en-us/style-guide/punctuation/semicolons),
[voice](https://developers.google.com/style/voice)) and Wikipedia's list of
[signs of AI writing](https://en.wikipedia.org/wiki/Wikipedia:Signs_of_AI_writing). Where they disagree, this page
decides. How strings are marked and extracted is in [CONTRIBUTING](../CONTRIBUTING.md#translatable-strings).

## Voice

- **Labels, buttons and headings are neutral.** Buttons and switches name an action in the imperative: _Lock Now to
  Try_, _Show Details_, _Lock the screen_. A row's title names what it sets: _Lock after_, _Pointer speed_.
- **Explanations, notes and errors may say "you" and "your",** above all for the user's own config: _Your sway config
  starts waybar_.
- **Say what happens and what the user can do,** not what the app doesn't do. "Sway Things" is the subject only where
  the contrast with the user's own config matters.

  | Before | After |
  | --- | --- |
  | These are the system's settings, kept by logind. Sway Things only shows them; Change… gives you the command that changes them. | These are system settings, kept by logind. “Change…” shows the command that changes them. |

- **Active voice and verbs.** _Couldn't write the file_, not _The writing of the file failed_.
- **Plain words.** A technical term only where it carries meaning the user needs (a directive, a file, a command), a
  simple word otherwise.

## Sentences

- **One idea per sentence.** A sentence that needs a semicolon, a second colon or a parenthesis to hold together is two
  sentences.
- **Semicolons:** avoid them. Split the sentence, or use a list. A command or a value keeps the semicolon it needs
  (`QT_QPA_PLATFORM=wayland;xcb`).

  | Before | After |
  | --- | --- |
  | Plug in a network adapter; this page updates by itself. | Plug in a network adapter. This page updates automatically. |

- **Colons** only introduce a list, a command, a value or an error's detail: _Start it with: swaync -c {config}_,
  _Couldn't write the generated files: {error}_. Never as the link between two clauses: split them, or say why with
  "because" or "so".

  | Before | After |
  | --- | --- |
  | GTK apps keep their own setting: nothing keeps GSettings values (no dconf) | GTK apps keep their own setting, because dconf isn't installed to keep GSettings values |

- **Parentheses** only for a short aside: an example, a unit, an abbreviation (_a folder in your home (~/…)_). A reason
  or a technical detail becomes a sentence of its own, or goes.
- **No dashes** between clauses, no "not only … but also", no "X isn't A, it's B", no reflexive groups of three, no
  stacked hedges ("may possibly"), no throat-clearing ("It's important to note that"), no closing summary.
- **Front-load:** the fact or the action first, the condition after it.

## Length

- **A subtitle is one sentence** of about 80 characters or less.
- **A note or an error** has at most about three short sentences. Anything longer becomes numbered steps, as the
  handover notes do, or a dialog.
- Leave room for translations, which often run 50 % longer: no text that only fits in English.

## Punctuation and capitalization

- **Periods:** none after a label, a heading, a button, a subtitle or any other text of one sentence. A text of two or
  more sentences gets a period after every sentence. The command line's output and the findings of the checkup are
  report lines that print one after another, so each of their sentences ends with a period.
- **Capitalization** as in GNOME: Title Case for headings, page and dialog titles, buttons and menu items (_Lid and
  Power Button_, _Copy Line_). Sentence case for row titles, check boxes, subtitles, notes and everything that reads as
  a sentence (_Lock the screen_). A name keeps its spelling (_swaync_, _Wi-Fi_).
- **Ellipsis:** "…" (one character) after a button or menu item that asks for more input or confirmation before it acts:
  _Change…_, _Restore…_. Not after one that acts at once: _Reset Page_.
- **Names of buttons, rows and choices** in running text stand in typographic quotes: _Set “With another display on” to
  “Do nothing”_. Pages are named without quotes: _on the Displays page_.
- **Verbatim text:** paths, commands, lines of a config and names of programs, packages and variables show in monospace.
  A placeholder named after what it holds (`{file}`, `{path}`, `{command}`, `{line}`, `{place}`, `{program}`,
  `{package}`, a name ending in `_command`) is verbatim by its name. A command or value written into the message itself
  stands in backticks: _Start it with \`systemctl start cups.socket\`_. The app leaves the backticks out; the command
  line keeps them.
- **Commands to run** stand in the copy block (`CopyBlock::command`, `Placeholder::add_command`), after a sentence that
  says what they do, never inside the sentence. A command that starts a service starts it for good: a system service
  with `sudo systemctl enable --now <unit>`, a user service with `systemctl --user enable --now <unit>`, its socket
  where it has one (`cups.socket`, `pipewire-pulse.socket`). The sentence says so: _This command starts it now and after
  every restart_. Every other command for the system starts with `sudo`, as the install commands do.
- **Typography:** typographic quotes (“ ” ‘ ’) and the apostrophe ’ are fine, as is "→" for a change of value.
- **"For example"** instead of "e.g.", "that is" instead of "i.e.".

## Terminology

One word per concept, everywhere in the app:

| Use | Not | Except |
| --- | --- | --- |
| display | screen, monitor, output | "output" as sway's directive; "screen" in _lock screen_, _screenshot_, _full screen_ |
| app | application, program | "program" for a command the user runs or sets (_Bar Program_) |
| folder | directory | a path shown as it is (`/sys/class/backlight`) |
| turn on, turn off | enable, disable, switch on | sway's own words in a directive |
| log in, log out | sign in, login (as a verb) | "sign in" for a VPN or a web page that says so; "login" as a noun |

## Checking a string

Before adding or changing a string, read it aloud once. If it needs a second breath, split it. Then check it against the
rules above, and run `scripts/update-pot.sh`.
