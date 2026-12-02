# Branding

The logo of Sway Things, the files it comes in and the rules for using it. The files are in `data/branding/`, apart from
the app icon and its symbolic variant, which the app installs from `data/icons/`.

## The mark

Three flat stones stacked on top of each other, each a little offset and tilted, the top one orange: motion that has
settled into balance. It refers to sway by idea only and uses nothing of sway's own logo.

The mark comes in two forms:

| Form | Shape | Used for |
| --- | --- | --- |
| **Contained** | The stones cut out of a rounded square | The app icon, the favicon, avatars, the README, the social preview |
| **Open** | The stones alone, the bottom one larger | Next to the name in the lockup, a website header, anywhere a square would feel heavy |

The open form is only used at 32 px and above; below that, use the contained form or the symbolic icon.

## Files

| File | What it is | Where it goes |
| --- | --- | --- |
| `data/icons/hicolor/scalable/apps/io.github.mowi12.SwayThings.svg` | App icon: graphite square, paper stones | Installed; launchers, docks, software centers, About; the website reads it |
| `data/icons/hicolor/symbolic/apps/io.github.mowi12.SwayThings-symbolic.svg` | Symbolic icon, 16 px grid, one color | Installed; panels, header bars; GTK recolors it |
| `icon-dark.svg` | App icon inverted: paper square, graphite stones | The README in dark mode, dark web pages |
| `favicon.svg` | App icon that switches to the inverted one with `prefers-color-scheme: dark` | Browser tabs |
| `avatar.svg`, `avatar.png` (512 px) | Full-bleed graphite square, the stones scaled into the inscribed circle | GitHub and chat avatars, which are cropped to a circle |
| `mark.svg`, `mark-dark.svg` | The open form, for light and for dark backgrounds | Next to text set by hand |
| `lockup.svg`, `lockup-dark.svg` | The open form with the name, the name as outlines | Headers, documents, slides |
| `social-preview.svg`, `social-preview.png` (1280 × 640) | Icon, name and tagline on paper | The repository's social preview and the website's link previews |

The app icon has no dark variant: the freedesktop icon theme specification has none for app icons, and the graphite
square reads on light and dark panels alike. The inverted icon is only for places that switch on their own (the README,
the favicon, a website).

The social preview is uploaded by hand on GitHub under Settings → General → Social preview; the website reads it from
`data/branding/` as the `og:image` of every page.

## Colors

| Name | Hex | Role |
| --- | --- | --- |
| Graphite | `#3a3f44` | The square; the name on light backgrounds; the bottom stone of the open form on light |
| Slate | `#7a8188` | The middle stone of the open form on light, the bottom one on dark; the dark AppStream banner |
| Paper | `#f0f0ee` | The stones in the square; the name on dark backgrounds; the light AppStream banner; the social preview |
| Orange | `#ff8a3d` | The top stone, always |

The top stone is orange in every color version. In one color (single-color print, embossing), all parts take the same
color and the stones stay cut out of the square. The symbolic icon is its own drawing, not the app icon made smaller: at
16 px the stones of the square turn into lines.

The AppStream metainfo names Paper as the primary color for light color schemes and Slate for dark ones, which software
centers use behind the icon.

## Typeface

The name is set in **IBM Plex Sans SemiBold (600)**, the typeface of the website, with its kerning, the cap height
centered on the open mark. In the lockups and the social preview it is converted to outlines, so no font ships with the
app or is needed to show them. IBM Plex is licensed under the SIL Open Font License 1.1. The tagline of the social
preview is IBM Plex Sans Regular.

## Rules

- **Clear space:** keep free space around the mark of at least the height of the top stone.
- **Minimum size:** the app icon works down to 16 px; the open form needs 32 px.
- **Don't** recolor the stones other than as described above, add outlines, shadows or gradients, rotate the mark, or
  set the name in another typeface.
- **No text inside the icon.**

## Editing the files

The SVGs are written by hand on a 64-unit grid (16 units for the symbolic icon): the stones are `<ellipse>` elements,
the square is a `<rect>` with a corner radius of 16. Keep shapes on whole or half units, so they stay sharp at 16 and 32
px. After changing an SVG that has a PNG next to it, render the PNG again at the size given above, for example with
`rsvg-convert -w 1280 -h 640 social-preview.svg -o social-preview.png`.
