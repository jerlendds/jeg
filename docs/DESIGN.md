---
name: Jeg Docs
description: A weathered dot-matrix signboard. Cream paper (ink at night), a pixel field, dot-matrix display type, oxide emphasis. No green.
colors:
  # paper theme (docs default; the home page is always paper)
  paper: "#f3f2e9"
  card: "#f8f7f0"
  raised: "#fdfcf7"
  line: "#dcd9cb"
  line-strong: "#c9c5b3"
  ink: "#1c1f1c"
  ink-hover: "#000000"
  ink-body: "#3b3d38"
  muted: "#64665d"
  faint: "#8a8b80"
  oxide: "#9a3b2a"
  wheat: "#e7da98"
  # ink theme (docs pages at night)
  night-ground: "#171a17"
  night-panel: "#1f231f"
  night-raised: "#262a25"
  night-line: "#343831"
  night-line-strong: "#44493f"
  night-ink: "#f1eee0"
  night-ink-body: "#cfccbd"
  night-muted: "#a3a093"
  night-faint: "#75766b"
  # code panels: ink in both themes
  code-ground: "#1c1f1c"
  code-ground-night: "#101210"
  code-raised: "#262a25"
  code-raised-night: "#1b1e1b"
  code-text: "#e9e6d8"
  code-muted: "#a7a497"
  code-faint: "#7d7e73"
  code-keyword: "#e8846f"
  code-string: "#e7da98"
  code-number: "#c2c07a"
  code-function: "#9fb6cf"
  code-class: "#a9b8b5"
  code-property: "#d6b3a3"
  # categorical series: callout kinds (paper / night); home illustrations borrow sky and amber
  series-violet: "#6e5a8a"
  series-blue: "#4f6f8f"
  series-sky: "#5f7884"
  series-amber: "#8f6a12"
  series-olive: "#6d6c2f"
  series-pink: "#9a4f6a"
  series-red: "#9a3b2a"
  night-series-violet: "#b4a2d0"
  night-series-blue: "#9fb6cf"
  night-series-sky: "#a9b8b5"
  night-series-amber: "#e7da98"
  night-series-olive: "#c2c07a"
  night-series-pink: "#d79bb2"
  night-series-red: "#e0846f"
  # home-only surfaces on ink
  home-on-ink: "#f3f1e6"
  home-on-ink-body: "#e6e3d4"
  home-nav-glass: "rgba(28, 31, 28, 0.62)"
  # pixel field palette (build-time PNG only; wheat is shared with the wheat token)
  field-slate: "#7b919b"
  field-pale-slate: "#a9b8b5"
  field-oxide: "#8c3628"
  field-deep-oxide: "#5e2a22"
  field-dark-slate: "#4f6066"
  field-ink: "#1e2421"
typography:
  wordmark:
    fontFamily: "Doto, Geist Mono, monospace"
    fontSize: "1.75rem"
    fontWeight: 900
    lineHeight: 1
  display:
    fontFamily: "Doto, Geist Mono, monospace"
    fontSize: "clamp(2.5rem, 5vw, 3.5rem)"
    fontWeight: 800
    lineHeight: 1
    letterSpacing: "-0.01em"
  headline:
    fontFamily: "Doto, Geist Mono, monospace"
    fontSize: "2rem"
    fontWeight: 800
    lineHeight: 1.05
    letterSpacing: "-0.01em"
  title:
    fontFamily: "Geist, system-ui, sans-serif"
    fontSize: "1.125rem"
    fontWeight: 600
    letterSpacing: "-0.02em"
  body:
    fontFamily: "Geist, system-ui, sans-serif"
    fontSize: "16px"
    fontWeight: 400
    lineHeight: 1.7
    fontFeature: '"ss01" on'
  label:
    fontFamily: "Geist, system-ui, sans-serif"
    fontSize: "0.8125rem"
    fontWeight: 500
    letterSpacing: "0"
  nav:
    fontFamily: "Geist, system-ui, sans-serif"
    fontSize: "0.875rem"
    fontWeight: 400
  measure:
    fontFamily: "Geist Mono, ui-monospace, monospace"
    fontSize: "0.75rem"
    fontWeight: 400
    fontFeature: '"tnum" on'
  code:
    fontFamily: "Geist Mono, ui-monospace, monospace"
    fontSize: "0.8125rem"
    fontWeight: 400
    lineHeight: 1.6
    fontFeature: '"tnum" on'
  home-display:
    fontFamily: "Doto, Geist Mono, monospace"
    fontSize: "clamp(2.75rem, 7.2vw, 5.25rem)"
    fontWeight: 800
    lineHeight: 1
    letterSpacing: "-0.01em"
  home-headline:
    fontFamily: "Doto, Geist Mono, monospace"
    fontSize: "clamp(2.25rem, 5vw, 3.75rem)"
    fontWeight: 800
    lineHeight: 1
    letterSpacing: "-0.01em"
  home-close-display:
    fontFamily: "Doto, Geist Mono, monospace"
    fontSize: "clamp(2.25rem, 6vw, 4rem)"
    fontWeight: 800
    lineHeight: 1
  home-price:
    fontFamily: "Doto, Geist Mono, monospace"
    fontSize: "3.5rem"
    fontWeight: 800
    lineHeight: 1
  home-lede:
    fontFamily: "Geist, system-ui, sans-serif"
    fontSize: "1.125rem"
    fontWeight: 400
    lineHeight: 1.6
  home-section-lede:
    fontFamily: "Geist, system-ui, sans-serif"
    fontSize: "1.0625rem"
    fontWeight: 400
    lineHeight: 1.6
  home-title:
    fontFamily: "Geist, system-ui, sans-serif"
    fontSize: "1.375rem"
    fontWeight: 500
    letterSpacing: "-0.02em"
  home-compare-title:
    fontFamily: "Geist, system-ui, sans-serif"
    fontSize: "1.25rem"
    fontWeight: 500
  home-body:
    fontFamily: "Geist, system-ui, sans-serif"
    fontSize: "0.9375rem"
    fontWeight: 400
    lineHeight: 1.6
  home-button:
    fontFamily: "Geist, system-ui, sans-serif"
    fontSize: "0.9375rem"
    fontWeight: 500
  home-vis-label:
    fontFamily: "Geist Mono, ui-monospace, monospace"
    fontSize: "0.6875rem"
    fontWeight: 400
    lineHeight: 1.5
rounded:
  square: "0px"
  float: "14px"
  feature: "16px"
  vis: "12px"
  code: "10px"
  item: "8px"
  key: "7px"
  chip: "6px"
  pill: "999px"
spacing:
  hair: "1px"
  item-y: "5px"
  panel-x: "14px"
  panel-header-y: "12px"
  sidebar-x: "20px"
  column-x: "48px"
  dot-grid: "16px"
  dot-grid-fine: "12px"
  vis-dot: "14px"
  measure-panel: "39rem"
  measure-prose: "34rem"
  masthead: "12rem"
  masthead-mobile: "9rem"
  closing-band: "4rem"
  home-container: "1120px"
  home-hero-card: "920px"
  home-close-card: "720px"
  home-section-top: "clamp(5rem, 10vw, 8rem)"
components:
  panel:
    backgroundColor: "{colors.card}"
    textColor: "{colors.ink}"
    rounded: "{rounded.square}"
  panel-header:
    textColor: "{colors.ink}"
    typography: "{typography.label}"
    padding: "12px 14px"
  masthead-card:
    backgroundColor: "{colors.paper}"
    rounded: "{rounded.square}"
    padding: "1.75rem 2rem 0.25rem"
  code-panel:
    backgroundColor: "{colors.code-ground}"
    textColor: "{colors.code-text}"
    typography: "{typography.code}"
    rounded: "{rounded.code}"
  table-header-cell:
    backgroundColor: "{colors.raised}"
    textColor: "{colors.muted}"
    padding: "10px 14px"
  search-field:
    backgroundColor: "{colors.card}"
    textColor: "{colors.muted}"
    rounded: "{rounded.square}"
    height: "2.25rem"
  segmented-toolbar:
    backgroundColor: "{colors.card}"
    rounded: "{rounded.square}"
    height: "2.25rem"
  segmented-toolbar-key:
    textColor: "{colors.muted}"
    rounded: "{rounded.key}"
    width: "1.875rem"
    height: "1.75rem"
  nav-item:
    textColor: "{colors.ink-body}"
    typography: "{typography.nav}"
    rounded: "{rounded.item}"
    padding: "5px 8px"
  nav-item-active:
    backgroundColor: "{colors.raised}"
    textColor: "{colors.ink}"
  inline-code:
    backgroundColor: "{colors.raised}"
    textColor: "{colors.ink}"
    rounded: "{rounded.chip}"
    padding: "1px 5px"
  link:
    textColor: "{colors.oxide}"
  link-hover:
    textColor: "{colors.ink}"
  link-night:
    textColor: "{colors.wheat}"
  popover:
    backgroundColor: "{colors.card}"
    rounded: "{rounded.float}"
  home-button-primary:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.home-on-ink}"
    typography: "{typography.home-button}"
    rounded: "{rounded.pill}"
    padding: "0 1.25rem"
    height: "2.75rem"
  home-button-primary-hover:
    backgroundColor: "{colors.ink-hover}"
  home-button-secondary:
    backgroundColor: "{colors.raised}"
    textColor: "{colors.ink}"
    typography: "{typography.home-button}"
    rounded: "{rounded.pill}"
    padding: "0 1.25rem"
    height: "2.75rem"
  home-announce:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.home-on-ink}"
    padding: "0.625rem 1.5rem"
  home-nav-pill:
    backgroundColor: "{colors.home-nav-glass}"
    textColor: "{colors.home-on-ink}"
    rounded: "{rounded.float}"
    padding: "0.5rem 0.5rem 0.5rem 1.125rem"
  home-field-card:
    backgroundColor: "{colors.card}"
    textColor: "{colors.ink-body}"
    rounded: "{rounded.square}"
    padding: "clamp(2rem, 5vw, 3.5rem)"
  home-compare-card:
    backgroundColor: "{colors.card}"
    textColor: "{colors.ink-body}"
    rounded: "{rounded.square}"
    padding: "1.5rem"
  home-feature-card:
    backgroundColor: "{colors.raised}"
    textColor: "{colors.muted}"
    rounded: "{rounded.feature}"
    padding: "0.75rem 0.75rem 1.75rem"
  home-vis-panel:
    backgroundColor: "{colors.paper}"
    textColor: "{colors.ink-body}"
    rounded: "{rounded.vis}"
    padding: "1.25rem"
    height: "15.5rem"
  badge:
    backgroundColor: "{colors.wheat}"
    textColor: "{colors.ink}"
    rounded: "{rounded.pill}"
    padding: "0.1875rem 0.5rem"
  home-command:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.home-on-ink}"
    rounded: "{rounded.item}"
    padding: "0.875rem 1rem"
---

# Design System: Jeg Docs

## Overview

**Creative North Star: "The Weathered Signboard"**

The whole site is one material: a dot-matrix signboard bolted to a weathered wall. A seeded, build-time pixel field (slate, wheat, oxide and ink, dithered and upscaled with `image-rendering: pixelated`) is the only image. It runs full-bleed behind the landing page, across the top of every docs page as a masthead, and again as a thin band above the docs footer. Readable things sit on flat cream cards set into that field; display type is Doto, a dot-matrix face, so headings read as lit cells on the signboard.

Docs pages carry the material into the frame (masthead, rails, section openers, ink code panels) and keep the column calm: Geist body text on plain paper, a 34rem measure, h3 and below in Geist. The paper theme is the default; an ink theme turns the same anatomy dark (ground `night-ground`, wheat for the accent). The landing page (`view: home`) is the loudest expression of the same world and is always paper.

It refuses the old green instrument-panel look entirely, the default Quartz garden look (tinted link pills, serif headers, airy unframed sidebars), and the category's split hero with a product screenshot. There is no green anywhere, in either theme or on any page.

**Key Characteristics:**
- One pixel field, generated at build time, exposed to every page as `--field` (plus a Bayer dither mask as `--fade`) on `#quartz-root`.
- Square-cornered cream cards and panels; soft corners only on code (10px), floating surfaces (14px) and the landing's on-paper cards (16px).
- Doto 800/900 for the wordmark, page titles, h2 openers and landing display; Geist for everything read; Geist Mono for values.
- Oxide is the one accent on paper; wheat is the accent at night and the highlighter everywhere. Ink is the action colour.
- Code is always an ink panel, in both themes.
- Square pixel marks everywhere a dot would be: the wordmark's 2x2 mark, contents dots, list markers, glyph bullets, the full stop in Doto headings.
- Dotted measurement grid inside the graph canvas only; never on the rails or under the reading column.

### Scope

Docs pages render through Quartz's normal frames and are styled in `quartz/styles/custom.scss` (token block at the top, the "Paper world" section at the end overriding earlier rules). A page whose frontmatter sets `view: home` renders through the home frame (`quartz/components/frames/HomeFrame.tsx`, `quartz/styles/home.scss`, every rule scoped to `.page[data-frame="home"]`). Both share every token; the "Home world" subsections below record what only the landing does.

## Colors

Warm paper and ink pigments: cream grounds, a green-free graphite ink, oxide for emphasis, wheat as a highlighter, and the field's slate and oxide only inside the raster.

Docs values are CSS custom properties in `quartz/styles/custom.scss` (`--panel`, `--panel-raised`, `--hairline`, `--hairline-strong`, `--dot`, `--muted`, `--faint`, `--accent`, `--accent-soft`, `--focus`, `--shadow`, `--display`, `--code-*`, `--c-*`; ink theme on `:root[saved-theme="dark"]`) and Quartz theme colours in `quartz.config.yaml` (`light` is the ground, `dark` the ink, `darkgray` body text, `secondary` the accent, `tertiary` the link-hover ink). The home frame redefines the same values as `--h-*` inside its scope and re-points Quartz's variables to them.

### Primary
- **Oxide** (`oxide`): the paper theme's accent (`--accent`, Quartz `secondary`). Links in the column, the wordmark's pixel mark, the current contents dot, list markers, graph highlight, text caret. On the landing it is the only emphasis colour on cream (proof square, the Jeg column's glyphs, deletion bars, illustration keywords).
- **Ink** (`ink`, hover `ink-hover`): headings, link hover, focus outlines in the paper theme, and the landing's actions (primary pill, announcement bar, command line, hub node).

### Secondary
- **Wheat** (`wheat`): the ink theme's accent (links, current dot, focus, pixel mark) and the highlighter everywhere: text selection (at 70% on paper, 30% at night), highlighted code lines (10%), status badges, the landing nav mark, the `$` prompt, code strings. On paper, wheat only sits on ink or behind ink text.

### Tertiary
- **Categorical series** (`series-*` / `night-series-*`): earth tones, used for callout kinds only (note blue; abstract, info, todo sky; tip, success olive; question, warning amber; failure, danger, bug red; example violet; quote muted). The CSS still names the olive step `--c-mint`. The landing's illustrations borrow sky (as slate: additions, strings) and amber (numbers).
- **Code syntax** (`code-*`): keyword oxide-light, string wheat, number olive, function blue, class pale slate, property clay; parameters and imports in code text; comments faint, punctuation and operators muted. Identical in both themes because the code panel is ink in both.

### Neutral
- **Paper / Night ground** (`paper`, `night-ground`): the page and the reading column; the masthead's title card is this colour.
- **Card / Night panel** (`card`, `night-panel`): panels (explorer, contents, graph, backlinks), tables, callouts, quotes, search field, toolbar, popovers; the landing's field cards.
- **Raised** (`raised`, `night-raised`): hover and active rows, table header cells, inline code, the landing's on-paper cards and secondary buttons.
- **Line / Line strong** (`line`, `line-strong`, night equivalents): every border; the strong step for dashed rules, idle contents dots, scrollbars, hovered fields.
- **Ink body** (`ink-body`, `night-ink-body`): running text.
- **Muted** (`muted`, `night-muted`): secondary text (meta line, breadcrumb links, idle contents entries, table headers, key hint, footer, icons).
- **Faint** (`faint`, `night-faint`): ornament only (breadcrumb separator, heading anchors, meta bullet).
- **Field palette** (`field-*` plus `wheat`): the seven indexed colours of the pixel field PNG (`quartz/components/frames/home/field.ts`). They exist only inside that raster.

### Named Rules
**The No Green Rule.** No green, in either theme, on any page: not for links, focus, selection, state, syntax or callouts.

**The One Accent Per Theme Rule.** Oxide is the accent on paper, wheat is the accent at night. It marks where you can go and where you are. No second accent hue.

**The Wheat Sits On Ink Rule.** On paper, wheat is a highlighter for dark or selected ground (badges, selection, marks and links on ink). Never wheat text on cream.

**The Field Is The Only Image Rule.** The field palette lives only inside the build-time raster. Don't paint UI in field colours and don't add other decorative imagery.

**The Faint Is Not Text Rule.** Faint is about 3.2:1 on paper. Use it for marks and ornaments only; readable secondary text is Muted.

### Home world (`view: home`)
**The Light Only Rule.** The landing is paper regardless of the saved theme: `html:has(.page[data-frame="home"])` forces `color-scheme: light` and the paper background, the frame renders no theme toggle, and every colour is redefined inside the scope (accent and focus re-pointed to ink, tertiary to oxide, text highlight to wheat). Text on ink there is `home-on-ink`, running text on ink `home-on-ink-body`, labels on ink `code-muted`. Links in the landing's overview are ink with a `line-strong` underline that turns ink on hover.

## Typography

**Display Font:** Doto (fallback Geist Mono, monospace), self-hosted from `quartz/static/fonts/doto-latin.woff2` and `doto-latin-ext.woff2` (`@font-face` in `home.scss`, imported by `custom.scss`; variable 100 to 900, `font-display: swap`), exposed as `--display`.
**Body Font:** Geist (fallback system-ui, sans-serif), with `ss01` on.
**Label/Mono Font:** Geist Mono (fallback ui-monospace, monospace).

Geist and Geist Mono are self-hosted at build time (`fontOrigin: googleFonts`, `cdnCaching: false`).

**Character:** Doto is the signboard, set heavy (800, 900 for the wordmark) so its dots read as lit cells; Geist carries every sentence a reader actually reads; Geist Mono is the measuring tape.

### Hierarchy
- **Wordmark** (Doto 900, 1.75rem): "Jeg" in the docs rail and the landing nav.
- **Display** (Doto 800, clamp 2.5 to 3.5rem, 1, -0.01em): the docs page title, inside the masthead card.
- **Headline** (Doto 800, 2rem, 1.05, 3.5rem above): h2 section openers in the column.
- **Title** (Geist 600, 1.125rem for h3; 1rem for h4; -0.02em): subsections. A rare in-article h1 is Geist 600 1.875rem.
- **Body** (Geist 400, 16px, 1.7): paragraphs and list items, 1.125rem between blocks, 34rem measure.
- **Label** (Geist 500, 0.8125rem): panel header rows; callout titles 0.875rem.
- **Nav** (Geist 400, 0.875rem; 500 active): explorer rows, backlinks, search placeholder. Contents entries 0.8125rem.
- **Measure** (Geist Mono 400, 0.75rem, tabular): breadcrumb, date and reading-time meta line. Key hint and code language tags 0.6875rem.
- **Code** (Geist Mono 400, 0.8125rem, 1.6, tabular): code blocks; inline code at 0.8125em. Ordered-list numerals mono 0.8125rem.

### Named Rules
**The Doto Is Display Rule.** Doto is for the wordmark, page titles, h2 openers, landing headlines, prices and big illustration figures. Never body, labels, buttons, h3 or below, and never under 1rem.

**The Square Stop Rule.** Doto draws "." as a cross. Any Doto heading that ends a sentence renders its full stop as a square (0.14em, `currentColor`, 0.06em gap) with the real "." kept for screen readers, and the stop never wraps away from its word. The home frame's `DisplayText` does this; any new Doto heading, docs h2 and titles included, must do the same or end without a period.

**The Values Are Mono Rule.** Geist Mono is for code, dates, breadcrumbs, the key hint and measurements, always tabular. Everything else is Geist.

**The No Uppercase Label Rule.** Labels are sentence case at weight 500. No tracked uppercase labels, no eyebrows above titles.

### Home world (`view: home`)
- **Home Display** (Doto 800, clamp 2.75 to 5.25rem, max 12ch): the hero headline. **Home Headline** (Doto 800, clamp 2.25 to 3.75rem, max 18ch): section heads; the close card uses **Home Close Display**; plan prices **Home Price**. Illustration figures reuse Doto 800 at 1 to 1.75rem.
- **Home Lede** (Geist 1.125rem, max 36rem); **Home Section Lede** (1.0625rem, muted, max 38rem); **Home Title** (Geist 500 1.375rem) for feature cards; **Home Compare Title** (Geist 500 1.25rem); plan names 1.125rem; **Home Body** (0.9375rem) for card bodies and rows; **Home Button** (Geist 500 0.9375rem).
- The hero foot uses Measure; illustration labels use **Home Vis Label** (Geist Mono 0.6875rem).

## Layout

**Docs pages.** Quartz's three-column grid (mobile at or below 800px, tablet to 1200px, desktop above), 320px side panels, page `max-width` removed.

- **Left rail** (tablet and desktop): plain ground, hairline right border, 1.25rem side padding. Wordmark, search field plus segmented toolbar, explorer panel.
- **Masthead**: the pixel field across the top of the centre column, 12rem tall (9rem on mobile), bleeding 3rem past the column padding (1rem on mobile), revealed with a stepped scan. The page header starts 8.5rem down (6rem on mobile), so a ground-coloured title card (breadcrumb, title, meta) overlaps the bottom of the field, pulled 2rem left of the column edge.
- **Centre**: 3rem inline padding; article and header capped at **39rem** (code, tables); paragraphs, lists, quotes and headings at **34rem**.
- **Right rail** (desktop): plain ground, hairline left border; Contents, Graph, Backlinks.
- **Closing band**: a 4rem strip of field across the top of the footer (6rem top padding), on default-frame pages.
- **Mobile**: the explorer drops its frame and becomes the drawer.

Rhythm: panels 14px by 12px; blocks 1.125rem; h2 opens with 3.5rem, h3 2.25rem, h4 1.75rem.

### Named Rules
**The Card In The Field Rule.** Content never sits directly on the pixel field. The field shows full-bleed or as a band; anything readable over it sits on a ground- or cream-coloured card.

**The Clean Column Rule.** The dot grid belongs to the graph canvas; the pixel field to the masthead, closing band and landing. The reading column itself is plain ground.

**The Two Measures Rule.** Panels in the column take 39rem; prose and headings stop at 34rem. Wider content scrolls inside its panel.

### Home world (`view: home`)
No sidebars: the frame replaces `#quartz-body` with one vertical landing in a fixed order.

1. **Announcement**: full-width ink bar.
2. **Hero**: full-bleed field, `min-height: max(640px, min(92vh, 900px))`; frosted ink nav pill top centre (max 760px); cream card at the bottom centre (max 920px) with headline, lede, action pills and a mono foot over a dashed rule.
3. **Compare**: section head, two equal cream cards (1120px container) with the field dissolving in behind their lower part through the `--fade` Bayer mask (top 22% of a field layer that starts 38% down).
4. **Features**: two-column grid of on-paper feature cards (1rem gap).
5. **Plans**: two plan cards.
6. **Overview**: the Markdown body as a 39rem column under a dashed rule.
7. **Close**: field again, centred cream card (max 720px).
8. **Footer** in the 1120px container.

Section heads open with `home-section-top`. Below 800px grids go to one column, the nav keeps its first and last links, the hero foot stacks, and the patch illustration drops its bars.

## Elevation & Depth

Flat. Depth comes from tone (ground, card, raised) and 1px lines. The field is the only texture.

### Shadow Vocabulary
- **Float** (`--shadow`; paper `0 1px 2px rgba(28,31,28,0.05), 0 10px 28px -16px rgba(28,31,28,0.35)`; night `0 1px 2px rgba(0,0,0,0.4), 0 12px 32px -16px rgba(0,0,0,0.7)`): popovers and the search dialog only.
- **Status halo** (`0 0 0 3px` of `--accent-soft`): around the current contents dot.
- **Pixel mark** (`box-shadow: 6px 0 0, 0 6px 0, 6px 6px 0` in the accent): draws the wordmark's 2x2 square mark from one 4px square. A drawing device, not elevation.
- **Illustration window** (`0 12px 28px -16px rgba(28,31,28,0.6)`): the ink app window in the landing's mods illustration only.

### Motion
The field reveals top to bottom with a stepped clip, like a display refreshing line by line: the docs masthead over 0.9s in 16 steps, the landing hero over 1.1s in 22 steps. The landing's hero card rises 2.5rem (0.9s after 0.35s, `cubic-bezier(0.22, 1, 0.36, 1)`). Colour and background fades run 0.15 to 0.25s. Under `prefers-reduced-motion` the reveals and rise are removed and all transitions are off.

### Named Rules
**The Flat Panel Rule.** Panels, cards and code never cast shadows. Float is for popovers and the search dialog.

### Home world (`view: home`)
The nav pill is the one translucent surface: `home-nav-glass` with `backdrop-filter: blur(14px) saturate(1.2)`.

## Shapes

Square by default, like panels screwed onto a wall; soft corners only where something is held in the hand or floats.

- **Square** (0px): explorer, contents, graph and backlinks panels, tables, callouts, blockquotes, transclusions, the properties block, the search field, the segmented toolbar, the masthead card, the landing's field cards and comparison rows.
- **Code** (10px): code blocks, with a 10px top cap when titled.
- **Float** (14px): popovers, the search dialog, the landing nav pill. Search result rows 10px.
- **Item** (8px): explorer rows. **Key** (7px): toolbar keys, copy button. **Chip** (6px): inline code, focus outline; the key hint 5px.
- **Pixel squares**: the wordmark's 2x2 mark (four 4px squares, 2px apart), contents dots (6px), list markers (`list-style-type: square`), glyph bullets, the Doto full stop. Pixel marks are never rounded. The meta-line bullet is the one remaining 3px circle.

Borders are always 1px. Solid lines frame; dashed lines mark measurement (contents rail, code language rule, `hr`, the landing's hero foot and overview rule).

### Home world (`view: home`)
On paper, below the field, the landing softens: feature and plan cards 16px, illustration panels 12px, illustration windows 10px, rows, nodes and the command line 8px, buttons, badges and switches full pills.

## Components

### Panel (explorer, contents, graph, backlinks)
- Square, card background, 1px line, no shadow, `overflow: hidden`.
- **Header row:** sentence-case Label, 12px by 14px, controls (14px muted chevron) on the right, 1px line beneath.
- **Body:** explorer 6px; backlinks 8px by 14px; graph edge to edge on a 12px dot grid.

### Navigation (explorer rows)
Nav type in ink body, 5px by 8px, 8px radius; hover and active take the raised tone and ink, active weight 500. Mobile: frameless drawer.

### Search field and segmented toolbar
- **Search field:** 2.25rem, square, card background, 1px line, 14px muted icon, muted placeholder, mono "Ctrl K" hint chip (hidden on mobile). Hover strengthens the line.
- **Segmented toolbar:** theme and reader toggles fused into one square 2.25rem capsule; keys 1.875rem by 1.75rem, 7px radius, 16px muted icons, raised tone on hover.

### Wordmark
"Jeg" in Doto 900 1.75rem, ink, preceded by the 2x2 pixel mark in the accent (oxide on paper, wheat at night).

### Masthead (signature)
The pixel field across the top of the column (12rem, 9rem mobile), stepped scan-in, with the page header in a ground-coloured card overlapping its lower edge: mono breadcrumb (muted links, faint `/`), Doto title, mono meta line (3px faint bullet between items).

### Contents timeline
A 1px dashed rail (line strong) down the left; each entry a 6px square dot. Exactly one dot is the accent with a 3px accent-soft halo: the last heading Quartz marks in view. Passed headings get a solid line-strong dot; unread ones are hollow. Entries 0.8125rem, muted idle, ink in view or hovered; 0.75rem indent per depth. Dots ease over 0.25s.

### Lists
Square markers in the accent. Ordered-list numerals mono 0.8125rem, muted.

### Links
Accent colour, weight 500, 1px underline at 35% of the accent with a 3px offset; hover turns the text ink (paper) or night ink and the underline full strength. External links carry a currentColor icon. Heading anchors are faint.

### Code panel
- **Frame:** ink in both themes (`code-ground`, `code-ground-night` at night), 10px radius, border the same colour as the ground, tabular numerals.
- **Header:** language tag (mono 0.6875rem, code muted) over a dashed rule at 12% code text. A file title becomes a `code-raised` 10px top cap.
- **Body:** Code type, faint line numbers, highlighted lines a 10% wheat wash.
- **Copy button:** code raised, 14% line, 7px radius, muted icon turning code text on hover.
- **Syntax:** the `code-*` tokens per Colors.

### Inline code
Raised chip, 1px line, 6px radius, 1px by 5px, 0.8125em, ink.

### Table
Square card frame around a full-width 0.875rem table, tabular numerals. Header cells raised tone, sans 0.75rem 500 muted, sentence case, 10px by 14px. Rows divided by lines.

### Callout
Square card, 1px line, 1rem side padding. The kind's series colour tints only the title icon; title text stays ink at 0.875rem 500. No side bar, no tinted fill.

### Blockquote and transclusion
Square card, 1px line, 4px by 16px.

### Popover and search dialog
14px card with the Float shadow; the search input sits on a line divider; result rows 10px, raised on hover or focus.

### Closing band
A 4rem strip of field across the top of the footer; the footer below it is Geist 0.8125rem, muted.

### Named Rules
**The Header Row Rule.** A framed surface that needs a name gets a header row: sentence-case label, controls on the right, a 1px line beneath. Never a floating title above the frame.

### Home world (`view: home`)

#### Authoring a landing
A page becomes a landing with `view: home` in its frontmatter; `renderPage.tsx` resolves any `view: <frame>` against the frame registry (`quartz/components/frames/index.ts`). Copy lives in a `home:` frontmatter object, each block optional:

- `announcement: { text, link: { label, href } }`
- `nav: [{ label, href }]`
- `hero: { title, lede, primary, secondary, proof, definition }` (`primary`/`secondary` are `{ label, href }`)
- `compare: { title, lede, with: { title, items[] }, without: { title, items[] } }` (up to five items; item n gets an n-square glyph)
- `features: { title, lede, items: [{ title, body, visual }] }`, `visual` one of `mods`, `privacy`, `patches`, `remote` (an unknown name renders an empty dotted panel)
- `plans: { title, items: [{ name, price, unit, body, status, cta }] }`
- `close: { title, command, primary, secondary }`

Relative `href`s resolve from the page; `http(s):`, `mailto:` and `#` pass through. Titles pass through `DisplayText` (square stops). The Markdown body renders as the Overview column. A new illustration is a component in `quartz/components/frames/home/visuals.tsx`, registered by name.

#### Buttons (pills)
2.75rem pills, 1.25rem side padding, Geist 500 0.9375rem. **Primary:** ink with `home-on-ink`, hover pure black, one per group and first. **Secondary:** raised with ink text and a `line-strong` border that turns ink on hover; plan CTAs are always secondary. Active presses 1px; focus is a 2px ink outline at 3px offset.

#### Nav pill
Frosted ink pill (14px) over the field: four-square wheat glyph and "jeg" in Doto 900 on the left, Geist 0.875rem links on the right with 10%-white hover cells.

#### Cream card in the field (hero, close)
Square card, no border, no shadow, clamp padding. Hero: headline, lede, actions, mono foot over a dashed rule (oxide proof square + proof line, definition). Close: headline, ink command line (`$` in wheat, scrolls rather than wraps), actions.

#### Comparison cards
Two square cream cards with a 1px line, min 24rem; title on top, rows at the bottom. Rows are square raised strips, each led by a pixel glyph: oxide in the Jeg column, muted in the stock column (text muted too).

#### Pixel glyph
Bullets are counted: the nth row carries an n-square glyph (1 centred, 2 side by side, 3 a triangle, 4 a square, 5 a pentagon) on an 11-unit grid of 3-unit squares, 12px in lists, 14px in the nav.

#### Feature card and illustration panel
Raised card, 16px, 1px line, 0.75rem around a 12px paper illustration panel with a 14px dot grid (`radial-gradient(rgba(28,31,28,0.13) 1px, transparent 1.2px)`), min 15.5rem; then title and muted body inset 1rem. Illustrations are the product's own material drawn as working HTML: an ink mod window with stat tiles and code, a settings sheet with switches, the patch stack with real add/delete bars, the jegd hub with LAN, Tailscale and dashed Secure Sync nodes. Sample data says "sample values"; planned features carry a wheat badge. Illustrations are `aria-hidden`.

#### Plan card
Raised card, 16px, 1.75rem padding: name with optional wheat status pill, price in Home Price with a muted unit, body, secondary pill.

## Do's and Don'ts

### Do:
- **Do** style docs components in `quartz/styles/custom.scss` with the existing custom properties (`--panel`, `--panel-raised`, `--hairline`, `--hairline-strong`, `--muted`, `--faint`, `--accent`, `--accent-soft`, `--display`, `--code-*`, `--c-*`) and Quartz's theme variables; give every new value both a `:root` and a `:root[saved-theme="dark"]` entry.
- **Do** frame a new sidebar component as a square Panel with a header row.
- **Do** frame new in-column blocks as square cards; give code the ink panel at 10px.
- **Do** set anything readable over the pixel field on a ground- or cream-coloured card.
- **Do** render the full stop of any Doto heading as a square, keeping the real "." for screen readers.
- **Do** use square pixel marks (list markers, dots, glyphs) in the accent.
- **Do** keep the reading column on plain ground: 39rem for panels, 34rem for prose.
- **Do** build a new landing with `view: home` and `home:` frontmatter, styling it only through `--h-*` inside `.page[data-frame="home"]`.
- **Do** draw landing illustrations as working interface with the product's real names and numbers; mark sample data and planned features.
- **Do** honour `prefers-reduced-motion`: field reveals, the card rise and all transitions are removed.

### Don't:
- **Don't** use green anywhere, in either theme, on any page.
- **Don't** use a second accent hue; oxide on paper, wheat at night.
- **Don't** set wheat text on cream or paper.
- **Don't** put text directly on the pixel field, use the field palette outside the raster, or add screenshots and decorative imagery.
- **Don't** set body, labels, buttons or h3 and below in Doto, or leave Doto's cross-shaped "." in a heading.
- **Don't** round panels, cards in the field, or pixel marks.
- **Don't** put the dot grid on the rails, or either field under the reading column.
- **Don't** add shadows to panels, cards or code; Float is for popovers and the search dialog only.
- **Don't** set readable text in Faint.
- **Don't** put tracked uppercase labels or eyebrows above titles or panels.
- **Don't** give the landing dark-theme values or a theme toggle; it is paper only.
