---
version: alpha
name: c-usage-widget
description: Design rules for the c-usage-widget tray panel. Values are read from ui/src/themes/*.css; if they differ, the CSS wins and this file is out of date.
themes:
  terracotta: {main: "#c8643f", sub: "#c8643f", action: "#8fb3d9", fg: "#f1ebe2", muted: "#a89f93", bg: "#262320", bg-solid: "#2e2a26", border: "#3a352f", rule: "#4a433b", ok: "#a8c69f", warn: "#f2a488", track: "#3d3731", radius: 12px}
  graphite: {main: "#dfe3e8", sub: "#e9ecef", action: "#8ab4f8", fg: "#e9ecef", muted: "#9aa3ad", bg: "#202226", bg-solid: "#202226", ok: "#8fd19e", warn: "#ff8a80", radius: 14px}
  neon: {main: "#ff3cac", sub: "#3ae6ff", action: "#3ae6ff", fg: "#fdf2ff", muted: "#b9a3cf", bg: "#0f0b16", bg-solid: "#17111f", ok: "#3ae6ff", warn: "#ff3cac", level-warn: "#fff275", level-critical: "#ff3c6e", radius: 12px}
  amethyst: {main: "#b967ff", sub: "#ff71ce", action: "#9fa8ff", fg: "#f5eaff", muted: "#b9a6d9", bg: "#241046", bg-solid: "#2e1559", ok: "#05ffa1", warn: "#ffb199", level-warn: "#ffc98a", level-critical: "#ff6f61", radius: 12px}
  system-light: {fg: "#1b1b1f", muted: "#5f6168", bg: "#f7f7f9", bg-solid: "#ffffff", border: "#cfd0d6", rule: "#dcdce2", ok: "#1d7a3e", warn: "#b3261e", track: "#e8e8ee", level-warn: "#a84f00", level-critical: "#c42b1c", accent: "OS accent, fallback #0a5fb4", radius: 10px}
  system-dark: {fg: "#f3f3f5", muted: "#a9abb3", bg: "#202124", bg-solid: "#2b2c30", border: "#3a3b40", rule: "#34353a", ok: "#6ccb8a", warn: "#ff8a80", track: "#3a3b40", level-warn: "#ffa94d", level-critical: "#ff6b6b"}
defaults:
  level-warn: "#f08c2e"
  level-critical: "#ef5350"
typography:
  body: {fontFamily: "'Segoe UI Variable', 'Segoe UI', 'Yu Gothic UI', sans-serif", fontSize: 13px}
  title: {fontSize: 15px, fontWeight: 600}
  section: {fontSize: 12px}
  small: {fontSize: 11px}
  chart-label: {fontSize: 9px}
  mono: {fontFamily: "ui-monospace, Consolas, monospace", fontSize: 10.5px}
spacing: {panel-y: 12px, panel-x: 16px, section-gap: 8px, grid-gap: 3px, cell: 12px}
---

# DESIGN.md: c-usage-widget

Rules for how the tray panel looks. Read this before changing anything in `ui/`. Source of truth for values: `ui/src/themes/base.css` and one file per theme. Checked against the code on 2026-12-06.

This is not a strict accessibility baseline such as the Digital Agency design system. A tray widget is dense by design, so it uses 9 to 13 px text on purpose (see Known gaps).

## Principles

1. Glanceable first. The two rate-limit meters sit at the top and the rest is below, in the order of how often people look at it.
2. Compact vertically. The panel is a window that grows with its content, so every extra row pushes the whole window taller. Prefer putting related items on one row over adding a row.
3. Colour carries meaning, theme carries mood. Level colours (ok, warn, critical) mean the same thing in every theme. A theme may change the hue, never the meaning.
4. One look for one thing. Reuse an existing class (`icon-btn`, `tab`, `chip`, `select`) before adding a new one.

## Colour roles

A theme sets only `--main`, `--sub`, `--bg` and the status colours. Everything else is derived in `base.css`.

| Token | Role |
| --- | --- |
| `--main` | Graph bars and heat cells |
| `--sub` | Emphasis: meter fill below 75%, today, pin, glow |
| `--action` | Operations such as refresh. Blue family, kept apart from green because green means "has room" |
| `--fg`, `--muted` | Text, secondary text |
| `--bg`, `--bg-solid` | Panel background (mixed with the opacity setting), and menus and tooltips (always opaque) |
| `--border`, `--rule`, `--track` | Outline, divider lines, empty bar background |
| `--ok`, `--warn` | Pace text and the status dot |
| `--level-warn`, `--level-critical` | Meter level: 75% or more, 90% or more. Defaults in `:root`, overridable per theme |
| `--danger` | Alias of `--level-critical`, used only for the × button on hover and focus |

Why `--danger` is an alias and not its own colour: Neon's `--warn` is pink, which is its identity colour, so it cannot signal danger. `--level-critical` is already a red in every theme and is already contrast-tested.

## Themes

| Theme | Character |
| --- | --- |
| terracotta | Baked-clay dark, orange. Serif title, dashed dividers, segmented meter |
| graphite | Grey with white. No decoration |
| neon | Near-black with pink and cyan. Glow on panel, title, eyebrow and bars |
| amethyst | Indigo-violet ground with lavender as the main hue. Soft glow (about 4 px text, 10 px box at 30 percent), lighter than neon. Differs from neon by its ground (lighter, bluer than neon's near-black) and by not using pink or cyan as main hues: pink (`--sub`) is a restrained accent for the pin and glow, the refresh icon is periwinkle, warn is peach and critical is coral red. Level meaning is the same as in every theme (warn warm, critical red) |
| system | Follows the Windows light or dark mode and accent colour. No dividers, tinted pace chips |

The default for a new install is `system`. A saved choice is never changed.

Glow (`text-shadow`, `box-shadow`) belongs to neon and amethyst only. Do not add it to others.

## Type and numbers

- Numbers use `lining-nums tabular-nums` on the whole panel so columns align and Georgia's old-style figures never appear.
- Sizes in use: 15 (title, window value), 13 (body, totals), 12 (tables, menu items), 11 (secondary, tabs, form rows), 10 (menu labels, axis), 9 (chart ticks and day names), 8 (hour labels in the heat map).
- Truncate with an ellipsis and put the full text in `title`. Do not wrap tables.

## Layout and density

- Panel padding 12 px by 16 px. Sections are separated by a 1 px `--rule` line and 8 px of space. The system theme drops the line and uses 12 px.
- Calendar cells are 12 px with a 2 px gap. Heat map cells are at least 8 px.
- Interactive controls in settings are at least 24 px tall.
- Settings use a two-column grid (`form-grid`) that becomes one column at 360 px wide or less.
- At 360 px or less: narrow the column minimums, hide model names in the session list, show only the end ticks on the money axis.
- Level colours apply to the meter fill and to the percent figure only.

## Components

### Header icons

- Header order: refresh (with last-read time), pin, close (×). Pin means keep open (do not hide on focus loss); the tooltip says what a click does (Keep open / Hide when I click elsewhere). The header is always a drag region and the side edges are always resize grips; position and width are remembered. New installs start pinned. Footer, right side: export, help, settings. All are `icon-btn`: 16 px line icons, `stroke: currentColor`, 4 px padding, 6 px radius.
- Rest state: `--muted`. Hover: `--fg` on `--track`.
- Close (×): same as the others at rest. On hover and on keyboard focus it turns `--danger` on a 16% mix of itself. Focus adds a 2 px outline in `--danger`. It is not red at rest because a permanent red on every theme would clash with the identity colours.
- Test: `themes/contrast.test.ts` checks the red against each theme's background and against the hover background, both at 3:1 or more.

### Rate-limit meters

- A 4 px bar. Fill is `--meter` below 75%, `--level-warn` from 75%, `--level-critical` from 90%. The track is the same colour at 22%.
- Terracotta draws the bar as segments (`meter-seg`, 2 px gaps), with the same level colours.
- Stale data (the login source failed) dims the block to 45% and greys it. The meaning is "old value", never "hidden".

### Footer

- One row: the export result line on the left (only while there is one), the icons (export, help, settings) on the right.
- The footer carries no note. The "tokens and costs exclude Advisor" fact lives in the help view as its own item, in plain words, so a bare asterisk never sits at the bottom edge.

### Settings menu footer

- A footer row under every settings tab holds two quiet text buttons, styled like the other menu buttons (not red, not prominent): Reset position and size (`位置と幅を初期に戻す`) on the left and Quit (`終了`) on the right. The header × only hides the panel; Quit exits the app and removes the tray icon. No confirmation.

### Notices

- First-run token notice and the "quota off" notice are bordered boxes (`--muted` border, 6 px radius) with buttons at least 24 px tall.
- Warnings use `--warn` text. Do not use a filled banner.

### Loading

- On first launch the panel shows a skeleton at once (`#boot` in `ui/index.html`), then the loading block. A transparent empty window must never appear.
- The 4 px loading bar shows motion, not progress. Under `prefers-reduced-motion` it stops and shows half-filled.

## Accessibility

- Keyboard focus is visible on every control (2 px outline in `--main` or `--danger`).
- Tooltips open on focus as well as hover.
- Motion respects `prefers-reduced-motion`.
- Colour is never the only signal for a level: the percent figure is always printed beside the bar.

## Known gaps

- Text smaller than 14 px (down to 8 px) is intentional for a dense tray widget, but it falls short of such a baseline (14 px or more). 8 to 10 px text (chart ticks, hour labels) is the weakest spot; do not go smaller, and do not add new text under 11 px outside charts.
- Contrast is measured only for the × button. Amethyst colours on its ground (#241046) were measured (WCAG): --fg 14.6:1, --muted 7.7:1, --main 5.2:1, --sub 6.9:1, --action 7.7:1, --ok 12.8:1, --warn 9.7:1, --level-warn 11.3:1, --level-critical 6.2:1. The other themes are not measured. Do this before the first release.
- There is no light variant except `system`. Terracotta, graphite, neon and amethyst are all dark.
- No design review on a real Windows window has been recorded yet.

## Do

- Add a colour by adding a role token in `base.css` and giving each theme a value.
- Show the full value in `title` when you truncate.
- Add a test beside the CSS when a colour rule must hold in every theme.

## Don't

- Don't hard-code a hex in a component. Use a token.
- Don't use red for anything other than critical level and the close hover.
- Don't add a row without checking whether an existing row can hold it.
- Don't put glow on themes other than neon and amethyst.
