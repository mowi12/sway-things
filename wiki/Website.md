# Website

> Part of the [architecture](Architecture.md). sway-things.org: how it is built from the README.

The project site at [sway-things.org](https://sway-things.org) lives in `website/`: a static site built with
[Astro](https://astro.build/) and served by GitHub Pages. It is one page with anchors, the imprint, the privacy notice
and a 404 page, in English (the imprint in German), and it serves the install script. An unlisted page,
[`/stats/`](#repository-stats), shows numbers about the repository.

- **No drift from the repository.** The page reads its content at build time instead of repeating it:
  - from `README.md` (`src/lib/readme.mjs`): the principles (the first sentence of each), the feature groups and their
    pages, the command line example, the requirements and the installation commands per distribution (with the short
    lines that lead into them; longer notes stay in the README). The build fails when one of these sections changes
    shape, so a README change can't leave the site silently wrong;
  - the logo from `data/branding/` (the lockup in the header and footer, the favicon, the social preview as every page's
    `og:image` for link previews) and the app icon from `data/icons/` (on the 404 page), so a new logo reaches the site
    on its own;
  - the released pages from `src/data/released-pages.json`, which the build checks against the README's feature list,
    and the version of the latest release from `Cargo.toml`;
  - the install command at the top, from the README's "One command";
  - `scripts/install-from-obs.sh`, which `scripts/add-installer.sh` copies to `/install` and `/install.sh`. The deploy
    does that in a job of its own, which runs none of the website's npm packages, since people run the script as root.
- **Imprint and privacy.** The operator's name and address are never in the repository. The imprint page fetches the
  operator's own imprint while building, from the page the repository variable `IMPRINT_URL` names
  (`src/lib/imprint.mjs`), and keeps only its text and a few tags (paragraphs, line breaks, emphasis, headings, lists),
  without attributes, links, anything before its first heading or after the end of the `main` or `article` it is in, and
  without the site's navigation, headers, footers and sidebars; a paragraph that is only a link (to the operator's own
  pages) goes, an email link keeps its address. The deploy sets `IMPRINT_REQUIRED`, so it fails rather than publish
  without an imprint, with one whose heading isn't Impressum or Imprint (a maintenance page answered with 200 OK), or
  with an empty one; other builds (pull requests, forks, local) say that their copy has none. The privacy notice
  (`src/pages/privacy.astro`) names no one: the controller is whoever the imprint names. Both are linked from the footer
  of every page.
- **Screenshots**, in light and dark, are PNG files in `src/assets/screenshots/`, made by
  `scripts/update-website-screenshots.sh`: it runs `scripts/gui-screenshots.sh` (the GUI tests on GTK's Broadway
  backend, in the C locale) for the groups that take the pages, and copies Mouse & Touchpad and the released pages
  marked `"gallery"` in `released-pages.json`. No sway runs there, so the tests draw the frame it would: a title bar
  with the title and no buttons, and a border, in the focus color of the test settings, which is also the accent of
  every page. They fill the gallery; Sound, Bar and Displays also make the stack at the top, so these three stay marked.
  The build turns them into AVIF and WebP in two widths, and a `<picture>` shows the one of the visitor's color scheme.
- **Design.** The start page is the logo's three stones stacked: an orange band with the headline, the install command
  and a stack of screenshots; a slate band with the tools around sway, the gallery, the one `include` line and the
  principles; and a graphite band with every page, the command line and the installation, which the footer continues.
  Each band has a stone's rounded top and is wider and darker than the one above. The colors are the logo's
  (`src/styles/tokens.css`, light and dark; the top stone stays orange in both), the type is IBM Plex Sans SemiBold for
  headings, as in the lockup.
- **Motion.** The screenshots at the top drop into a stack once and fan out on scroll, faint stones sway behind them,
  and the lower bands settle into place as they arrive. The script sets the scroll progress of each moving part as a CSS
  variable; without it the page is at rest. The gallery drifts from right to left in an endless loop, moved by
  transform, and can be dragged, swiped and scrolled; it slows down under the mouse, and it and the stones stop off
  screen. With reduced motion, nothing moves.
- **Performance and privacy.** No cookies, no analytics, no request to another server. The IBM Plex faces come from the
  `@fontsource` packages, Latin only, the heading and body faces preloaded (`src/lib/fonts.mjs`); their SIL Open Font
  License is served at `/fonts/LICENSE.txt`. The only script of the start page is a small inline one: copy buttons for
  the install commands, tabs for the installation methods, a switch between running the install script directly and
  reading it first, the scroll motion and the gallery's drift. Without it the commands stay selectable, the methods and
  both ways to run the script are shown one below the other and the gallery scrolls by hand. Astro's telemetry is off
  (`ASTRO_TELEMETRY_DISABLED`).
- **Packages.** `website/package.json` pins exact versions, `package-lock.json` is committed, and Dependabot groups
  their updates. An `overrides` entry lifts a transitive package to its patched version while the ranges of the packages
  that pull it in still exclude it: css-what 8.1.0 and domutils 4.1.2, which svgo 4.1.0 and its css-select don't allow
  yet. Each goes once they allow the fix. `scripts/check-npm-licenses.sh` checks the licenses of the website's and the
  check tools' packages against the allow list of `deny.toml`.
- **Content Security Policy** (`src/lib/csp.mjs`): GitHub Pages sends no headers of ours, so the build writes a policy
  into every page. A page loads only from the site, and an inline script runs only by its hash, which the build works
  out from the page as it is.
- **Checks** (CI job _Check Website_): `scripts/check-website.sh` runs the tests of `src/` (`node --test`) with floors
  for their coverage, builds the site and fails on invalid HTML (html-validate), a broken relative link or anchor
  (lychee), or a served install script that isn't `scripts/install-from-obs.sh`; `scripts/check-website-performance.sh`
  runs Lighthouse on every page, as a phone and as a desktop, served locally, and requires 95 for performance (best of
  three runs) and 100 for accessibility, best practices and SEO.
- **Deploy.** `.github/workflows/website.yml` collects the statistics (`scripts/collect-stats.sh`), builds
  (`scripts/build-website.sh`) and deploys to GitHub Pages on every push to `main` that changes `website/`, `README.md`,
  the icons, the install script or the build and stats scripts, daily (for a changed imprint and current statistics) and
  by hand. Like the README, the site describes the released state: a release pull request updates the screenshots and
  the released pages ([Releasing](Releasing.md)).

To work on it: `npm ci --prefix website`, then `npm --prefix website run dev` serves it with live reload.
`npm --prefix website run dev:host` also serves it on the local network, to try it on a phone (the firewall has to allow
the port, 4321 by default). `npm --prefix website run build`, then `npm --prefix website run preview:host` (or
`just website preview`, which does both) serves the built site the same way.

## Repository stats

`/stats/` shows charts about the repository and its GitHub project: commits, code, the Feature Catalog, pull requests,
CI and how well the tests cover the code. No page links to it and it asks search engines to skip it (`noindex`), but it
isn't secret: all its data is public already.

- **Collecting.** `scripts/collect-stats.sh` runs the collectors in `website/src/stats/collect/` (Node.js, one module
  per data file) and writes JSON files to `website/public/stats/data/`, which git ignores and the build copies to
  `/stats/data/`. They read git: the log with its line counts, one snapshot per day of the first-parent history (lines
  by kind, tests, settings, strings, crates, the Feature Catalog), the tags, and the manifests and `Cargo.lock` at HEAD.
  Lines of code are counted by the comment markers of each language. The strata chart, after
  [strata](https://github.com/czechbol/strata), blames every file at every commit on main's first-parent line; a blame
  is kept per path and blob, so a commit blames only the files it changed, and cached on disk for the next run. Pull
  requests, issues and the last 1500 workflow runs come from `gh`, and so does the measurement of the tests: the
  coverage summary and the mutants' outcomes that each weekly Test Quality run leaves as artifacts. Its artifacts expire
  after 90 days, so what a run left is cached on disk and stays in the trend. The deploy keeps that cache across runs. A
  collector that fails leaves its charts with a note, and with `STATS_REQUIRED`, as in the deploy, it fails the build. A
  build without collecting, like the one `check-website.sh` checks, shows that note on every chart. The page lists the
  data files it was built with and fetches only those, so such a build makes no request that fails.
- **Charts.** One module per chart in `src/stats/charts/`, listed with the sections in `charts/index.mjs`. A chart
  describes its data to a chart kind in `src/stats/kinds/`: bars (one series, side by side or stacked, upright or
  lying), stacked areas, lines and dots, which share the grid, the axes, the tooltip and the table (`kinds/frame.mjs`).
  ECharts rounds every segment of a stacked bar or none, so `kinds/bars.mjs` draws the bars itself: a stack is one shape
  rounded at its outer end, its segments cut from it with a hairline between them. Stacked areas are drawn each from the
  baseline up to its running total, so no two layers share an edge and no seam shows. Hovering highlights no layer,
  since that would bring its whole area to the front. The page (`src/pages/stats.astro`) has a static card per chart;
  `src/stats/app.mjs` loads ECharts (`src/stats/echarts.mjs`, only the parts the charts use) when the first card scrolls
  into view, then each card's data files, and draws it. The card's head holds its views (a segmented control, or a
  drop-down when the choices are many or long), the switch to a table of the data and the PNG download; the legend,
  whose entries switch a series off, and a note about the data sit above the chart. A plot narrower than 480 pixels is
  drawn compact: shorter names, no names on points, and the release lines named by their short version (0.13 for
  v0.13.0), leaving out a name too close to the next one. Text from outside (titles, paths, names) is escaped before it
  goes into a tooltip.
- **Colors.** The site's tokens, light and dark. The chart colors are custom properties in `stats.astro`, read by
  `src/stats/theme.mjs`: eight categorical slots in a fixed order, checked for color vision deficiencies and contrast on
  both card surfaces. When the color scheme changes, every drawn chart is drawn again.
- **Tests.** The collectors run on a small git repository the tests make (`collect/fixture.mjs`): dated commits by two
  authors, a merge, tags, a submodule, a manifest and its lock file, the Feature Catalog, a translation template and a
  binary file, with a stand-in for `gh` on the `PATH` that also serves the artifacts of three weekly runs, one of them
  expired. Every chart is drawn from that data with a stand-in for the page's chart context, in every view it offers,
  and its tooltips are checked, the escaping included. The kinds are checked against a stand-in for ECharts'
  coordinates, so the geometry of the bars is exact. The page script (`app.mjs`) needs a browser and has no test.
- **Checks.** Lighthouse checks `/stats/` with its own budget: 80 for performance and no SEO, because of the charts and
  `noindex`.

To try it: `just website-stats` collects (`--no-github` leaves out GitHub) and serves the site; the page is at
`/stats/`. `just website-stats host` also serves it to other devices on the network, to try it on a phone.
