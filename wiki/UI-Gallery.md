# Component Gallery

> Part of [UI Architecture](UI-Architecture.md). The window that shows every component of `crates/ui` in every state,
> and how a new component gets into it and from there onto a page. What each component does is in
> [UI Components](UI-Components.md#controls-that-wait).

`just gallery` starts it. A component is judged here before a page uses it
([rule 13](../CONTRIBUTING.md#engineering-rules-non-negotiable)), as a drawing differs from real GTK widgets in text,
focus and motion, and on a page many states are hard to bring about.

It is an example of the crate (`crates/ui/examples/gallery/`), so it is never installed. It is safe on any computer:
what it shows is made up, and it reads and changes no setting. Only a click on the button that picks a color from the
screen looks at the system: `grim` takes a picture of each screen, which stays in memory.

Two other things have the name too: `crates/gui/tests/gui/gallery.rs` builds the messages of today's pages for the
[contrast check](GUI-Tests.md#gui), and the [website](Website.md) has a gallery of screenshots.

## What it shows

| Page | File | What belongs there |
| --- | --- | --- |
| Sample page | `page.rs` | Components together, as on a page of the app: a sidebar with a search, waiting controls, a risky change, _Reset Page_ |
| Sidebar | `sidebar.rs` | The sidebar in a wide window and in one of half a screen, and the page beside it, which fades in |
| Controls | `controls.rs` | What is picked, typed or dragged, bars, menus and dialogs, details that unfold, what fades in beside a title, icons that change, tabs |
| Pickers | `pickers.rs` | Colors, fonts, dates and times, names, shortcuts, pictures, the text of a file, what stands where there is nothing yet |
| Messages | `messages.rs` | Every kind of message in every placement, and badges |
| Every state | `states.rs` | A table: each control at rest, under the pointer, pressed, with the focus and disabled, some also on, waiting or wrong |

`item.rs` has the rows, cards and headings all of them use, and `gallery.css` their layout. The table can't hold the
pointer over a control, so `states::forced` lets each rule for `:hover`, `:active` and the focus count for a class as
well.

## The tools at the side

They keep a look of their own, so they stay usable whatever happens to the look that is shown.

| Tool | What to look for |
| --- | --- |
| The system answers | At once, slowly or with an error, for the controls that wait on the sample page. Click a second time while one waits |
| Scheme, Contrast | Every surface, edge and text in light and dark, each also with high contrast |
| Accent | Sway's default color, our own, and colors that are hard to read on, such as gray |
| Animations | Slow motion makes everything five times as long, to see each step. With _Off_, everything jumps to its end and nothing is missing |
| Text size | At 200 % nothing is cut off or overlaps |
| Direction | From right to left, everything that points or travels is mirrored |

The stylesheets, `crates/ui/src/css/` and `gallery.css`, load again when one is saved. Colors and sizes (`tokens.rs`),
durations (`motion.rs`) and all other code need a restart.

## From the idea to the page

1. **Look for a component that does it.** [UI Components](UI-Components.md) lists them. A setting whose row uses only
   those needs nothing new.
2. **Build it in `crates/ui`:** a module, its line in the docs of `lib.rs`, and its style in `src/css/`. A new
   stylesheet goes into `FILES` and `RULES` in `style.rs`.
3. **Show it in the gallery:** on the page it belongs to, with made-up content, and in the table of states if it can be
   hovered, pressed, focused or disabled. If there is more than one good way to do it, show them side by side.
4. **The maintainer tries it and decides.** What was ruled out is removed before the pull request is merged, from the
   library too.
5. **Test it** in `crates/gui/tests/gui/components.rs`, which needs a display ([GUI Tests](GUI-Tests.md#gui)). What can
   be calculated gets a unit test beside the code.
6. **Describe it** in [UI Components](UI-Components.md).
7. **Use it on the page,** in a commit of its own. The page connects it to settings and services.

A change to a component goes the same way: first in the gallery, then on the pages.

A test fails if a public component of `crates/ui` isn't in the gallery ([Testing](Testing.md#architecture-tests)).
Whether it is there in every state is up to the review.

## What a component has to do

- **Take plain values and report what the user did.** It knows no setting, service or sway. The architecture tests check
  that ([R10](Testing.md#architecture-tests)).
- **Get its texts from the page,** also the names for screen readers and tooltips, because only the app's texts are
  translated. The texts of the gallery aren't.
- **Take its colors and sizes from `tokens.rs` and its durations from `motion.rs`,** in CSS as `var(--st-…)`. A new
  color gets a unit test for its contrast with every accent.
- **Work with the keyboard alone,** with an outline that shows the focus.
- **Say its role, name and state to screen readers.**
- **Work without animations,** and ask for no more frames once it rests.
- **Stay usable while it moves:** a click or a key counts at any time, and a new goal starts from where it is.
- **Keep its size** while it is hovered, pressed or waits, so nothing around it moves.
- **Fit** in light, dark and high contrast, with text at 200 %, from right to left and in a narrow window.
