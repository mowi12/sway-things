# Roadmap

Only **v0.1** was planned in detail. After it, versions get no fixed feature list: the scope and the status of every
item live in the [Feature Catalog](Feature-Catalog.md). Milestones on GitHub correspond to releases.

## How work continues

1. **v0.x: build the catalog.** Pick the next item from the [Feature Catalog](Feature-Catalog.md), open an issue and
   implement it. Its checkbox gets ticked in the same PR; an item that turns out not to work is struck through with the
   reason.
2. **Releases.** Once a few items have landed, they ship as the next v0.x release. Releases follow the finished work,
   not a calendar.
3. **Refine.** When the main features are in, the next releases refine and improve what exists instead of adding pages.
4. **v1.0.** Released after that refinement.

## v1.0 criteria

- Every page in the sidebar is built and covers its main features. Not every catalog item has to be done; minor and
  "Maybe" items can follow after 1.0.
- The refinement phase is finished: what exists works reliably on real setups.

## v0.1: prove the pipeline

v0.1 was the one release planned in detail: the whole architecture end to end on real machines (vanilla sway and SwayFX)
with four low-risk pages (Mouse & Touchpad, Keyboard, Windows, Window Behavior), installable from OBS. It was released
as 0.1.0 on 2026-11-14; the [changelog](../CHANGELOG.md) lists what it contains.
