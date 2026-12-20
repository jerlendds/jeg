---
name: Jeg Docs
description: A near-black editor window with the chrome removed. Two-tone Geist headlines, hairline sections, visible Markdown hashes, amber for prompts and position.
colors:
  # dark is the default theme
  ground: "#0e0f11"
  panel: "#151618"
  raised: "#1e2023"
  hairline: "#232528"
  hairline-strong: "#3a3d42"
  ink: "#f6f6f4"
  body: "#a6a9b0"
  muted: "#8b8e96"
  faint: "#54575e"
  amber: "#f0a030"
  badge: "#3a2a12"
  ghost: "#17181b"
  light-ground: "#fbfbfa"
  light-panel: "#ffffff"
  light-raised: "#f1f1ef"
  light-hairline: "#e4e4e1"
  light-hairline-strong: "#c9c9c5"
  light-ink: "#111214"
  light-body: "#484b51"
  light-muted: "#666970"
  light-faint: "#a0a3a9"
  light-amber: "#98570a"
  light-badge: "#fbe9cc"
  light-ghost: "#f0f0ee"
  # syntax, dark / light
  syntax-keyword: "#ef8f78"
  syntax-string: "#e7cf8c"
  syntax-number: "#f0a030"
  syntax-function: "#9fbbdc"
  syntax-type: "#a9bcc2"
  syntax-property: "#dcb0a0"
  light-syntax-keyword: "#a03f2c"
  light-syntax-string: "#7d5c0c"
  light-syntax-number: "#98570a"
  light-syntax-function: "#3b628a"
  light-syntax-type: "#4c6672"
  light-syntax-property: "#8d4460"
typography:
  hero:
    fontFamily: "Geist, system-ui, sans-serif"
    fontSize: "clamp(3rem, 6.6vw, 5rem)"
    fontWeight: 400
    lineHeight: 1.06
    letterSpacing: "-0.035em"
  display:
    fontFamily: "Geist, system-ui, sans-serif"
    fontSize: "clamp(2.5rem, 5vw, 3.75rem)"
    fontWeight: 400
    lineHeight: 1.06
    letterSpacing: "-0.035em"
  section:
    fontFamily: "Geist, system-ui, sans-serif"
    fontSize: "clamp(2.25rem, 4.6vw, 3.5rem)"
    fontWeight: 400
    lineHeight: 1.06
    letterSpacing: "-0.035em"
  headline:
    fontFamily: "Geist, system-ui, sans-serif"
    fontSize: "1.75rem"
    fontWeight: 400
    lineHeight: 1.2
    letterSpacing: "-0.02em"
  title:
    fontFamily: "Geist, system-ui, sans-serif"
    fontSize: "1.25rem"
    fontWeight: 400
    letterSpacing: "-0.02em"
  lede:
    fontFamily: "Geist, system-ui, sans-serif"
    fontSize: "1.125rem"
    fontWeight: 400
    lineHeight: 1.6
  body:
    fontFamily: "Geist, system-ui, sans-serif"
    fontSize: "16px"
    fontWeight: 400
    lineHeight: 1.7
  nav:
    fontFamily: "Geist, system-ui, sans-serif"
    fontSize: "0.875rem"
    fontWeight: 400
  label:
    fontFamily: "Geist, system-ui, sans-serif"
    fontSize: "0.8125rem"
    fontWeight: 400
  code:
    fontFamily: "Geist Mono, ui-monospace, monospace"
    fontSize: "0.8125rem"
    fontWeight: 400
    lineHeight: 1.65
  measure:
    fontFamily: "Geist Mono, ui-monospace, monospace"
    fontSize: "0.75rem"
    fontWeight: 400
rounded:
  chip: "5px"
  badge: "6px"
  item: "8px"
  window: "10px"
  block: "12px"
  card: "14px"
  pill: "999px"
spacing:
  rail: "15rem"
  column-x: "4rem"
  measure-panel: "44rem"
  measure-prose: "38rem"
  docs-container: "1440px"
  home-container: "1180px"
  home-section: "clamp(4.5rem, 9vw, 7.5rem)"
components:
  button-primary:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.ground}"
    rounded: "{rounded.pill}"
    height: "2.5rem"
    padding: "0 1.125rem"
  code-panel:
    backgroundColor: "{colors.panel}"
    textColor: "{colors.ink}"
    typography: "{typography.code}"
    rounded: "{rounded.block}"
  badge:
    backgroundColor: "{colors.badge}"
    textColor: "{colors.amber}"
    rounded: "{rounded.badge}"
    padding: "0.125rem 0.5rem"
  search-field:
    backgroundColor: "{colors.panel}"
    textColor: "{colors.muted}"
    rounded: "{rounded.item}"
    height: "2.25rem"
  nav-item-active:
    backgroundColor: "{colors.raised}"
    textColor: "{colors.ink}"
    rounded: "{rounded.item}"
  plan-card:
    backgroundColor: "{colors.panel}"
    rounded: "{rounded.card}"
    padding: "1.5rem"
---

# Design System: Jeg Docs

Values live in the frontmatter above and in `quartz/styles/custom.scss`. The text below gives intent, rules and exceptions, and repeats a value only where a rule depends on it.

## Overview

**Creative North Star: "The Open Buffer"**

Jeg is an editor, and its site reads like a file open in one: a near-black ground, plain type, Markdown hashes left visible, an amber prompt. Nothing is framed unless it holds something. Structure comes from hairlines and space; emphasis comes from tone, with the first line of a headline in ink and the second in muted grey.

The landing page adds one loud thing: a tilted wall of editor windows, each in a different palette, because the product's claim is that you can change it. Everything else on the site stays quiet so that the wall, the code and the answers are what you see.

The visual direction was set by five reference screenshots of herdr.dev (2026-12-19). We took its structural elements, not its identity. The mark, copy, illustrations and palette values are Jeg's own.

**Key characteristics**

- Two-tone headlines in Geist 400. No display face.
- Hairline rules open every section; `##` precedes every section heading.
- One accent, amber, used for prompts, position and status.
- Frames only around code, callouts, cards and floating surfaces.
- One header and one footer, shared by the landing page and the docs.
- Dark by default. The light theme has the same anatomy, and the landing page follows the reader's choice.

### Where things live

- Tokens, shared pieces, docs pages: `quartz/styles/custom.scss`
- Landing layout and illustrations: `quartz/styles/home.scss`
- Header, footer, mark, two-tone headings: `quartz/components/frames/site.tsx`
- Docs frame: `quartz/components/frames/DefaultFrame.tsx`
- Landing frame: `quartz/components/frames/HomeFrame.tsx`; illustrations in `home/visuals.tsx`; repository facts in `home/repo.ts`
- Quartz theme colours: `quartz.config.yaml`. Its `light`, `lightgray`, `gray`, `darkgray` and `dark` are ground, hairline, muted, body and ink; keep them equal to the tokens above.

## Colors

- **Ground, panel, raised**: three steps of near-black. Ground is the page; panel holds code, callouts, cards and inputs; raised is hover, the active row and tags.
- **Hairline**: every rule and border. **Hairline strong**: table headers, floating surfaces, and underlines that need to be found.
- **Ink**: headings, links, bold text, the primary button. **Body**: running text. **Muted**: the second tone of a headline, metadata, idle navigation.
- **Faint**: the `##` marks and the breadcrumb slash only.
- **Amber**: the prompt, the current contents marker, focus rings, link underlines on hover, status badges, the caret, text selection, and removed lines in the patch chart.
- **Syntax**: one set per theme, the same roles in both. Comments use muted; punctuation uses body.
- **Callout kinds** reuse the syntax hues (`--c-*`) and tint the icon only.

### Rules

**One accent.** Amber marks a prompt, a position or a status. It is never a button fill, a heading or a link's resting colour.

**No green.** No recognisably green hue in the interface, including diffs and success states: added lines are ink, removed lines are amber.

**Faint is not text.** It falls below 3:1. Anything a reader must read is muted or stronger, and muted passes 4.5:1 on ground and panel in both themes.

**Windows keep their own palette.** The hero's `.win` themes (amber, paper, white, blue, oxide, violet) illustrate themed editors. They are content. Never use their colours in the interface.

## Typography

Geist for everything read; Geist Mono for code, dates, counts and commands. Both are self-hosted at build time. Weight is 400 throughout: 500 is for bold text, h4, the primary button, the wordmark, badges and callout titles.

- **Hero** is the landing h1, **display** a docs page title, **section** a landing h2.
- **Headline** is a docs h2 and a landing feature title, both with the `##` mark. **Title** is h3. h4 is 1rem at 500.
- **Lede** sits under a title at most 34rem wide.

### Rules

**Two tones, one sentence.** A headline may have a second line in muted. It completes or answers the first; it is not a subtitle that repeats it. On the landing page, put a line break in the title. On a docs page, add `tagline` to the frontmatter. Keep it under about 28 characters so it holds one line.

**Hashes are drawn.** `##` comes from CSS with empty alternative text, so it is not read aloud or copied. Only section headings carry it.

**Mono means machine.** Use it for code, commands, dates, versions and counts. Never as a technical costume for labels or prose.

**No eyebrows, no uppercase labels.**

## Layout

**Shared chrome.** The header holds the wordmark, main links, then GitHub and Download, over a hairline. On mobile the links take a second row; nothing hides behind a menu. The footer is the mark and credit, then three link columns. Blog joins the header when the first post exists.

**Docs pages.** A 1440px container: explorer rail, reading column, contents rail. Rails have no frames or borders. Below 1200px the right rail moves under the article, without the contents list; below 800px the explorer becomes a drawer.

The page header runs breadcrumb, title, tagline, lede (`description` in the frontmatter), then date and reading time. The ghost mark sits behind it at the right.

**Two measures.** Code, tables and callouts take 44rem; prose stops at 38rem.

**Landing page.** A 1180px container in this order: header, hero, announcement row, compare, features, plans, questions, close, footer. Sections are separated by a hairline and `home-section` padding. A section head puts the headline left and the lede right, and stacks on mobile.

## Elevation, shape and motion

Flat. Only popovers and the search dialog cast a shadow (`--shadow`).

Radii grow with size: chips 5px, badges 6px, rows and inputs 8px, illustrated windows 10px, code and callouts 12px, cards and dialogs 14px. Buttons are pills. The mark and the contents marker are square and never rounded.

There is one authored moment: the hero wall settles into its tilt over 1.4s on load. Everything else is a 0.15 to 0.25s colour or position ease. `prefers-reduced-motion` removes the settle and all transitions.

## Components

**Mark.** Four square pixels (`Mark` in `site.tsx`), one colour. The **ghost mark** is the same shape at poster size in `ghost`, fading into the ground. It appears behind docs titles and the landing close, and is hidden on mobile.

**Buttons and actions.** One primary pill per group: ink fill, ground text. Every other action is a `more-link`: ink text and a drawn arrow that moves 3px on hover. There is no secondary button.

**Links in prose.** Ink, 1px muted underline, amber underline on hover.

**Section.** Hairline, 3rem, `##` heading, content.

**Code.** Panel fill, hairline border, muted line numbers, amber wash on highlighted lines, copy button at the top right. A one-line shell block shows an amber `❯` instead of its line number. The landing command does the same. Prompts are drawn, so they are never copied.

**Tables.** Hairline rows with no outer frame or fill; first column ink, the rest body, headers muted.

**Callouts.** Panel with a hairline; only the icon takes the kind's colour.

**Listings** (folder and tag pages, the blog index). One row per page: mono date, title, tags, arrow. The whole row is the link. An empty folder needs a sentence in its `index.md` body, such as "No posts yet."

**Contents.** A plain list. The current section is ink with a 5px amber square.

**Explorer and search.** Rows at nav size; hover and active take raised. Search is a panel field with a mono key hint.

**Badge.** Amber on `badge`, used for status such as "Planned". Anything unshipped carries one.

**Focus.** A 2px amber outline, 2px offset, on every focusable element.

## Landing content

A page becomes a landing page with `view: home`. Copy lives in its `home:` frontmatter, and every block is optional:

- `hero: { title, lede, primary, secondary, definition }`
- `announcement: { text, link }`
- `compare: { title, lede, with: { title, items }, without: { title, items } }`. Item n of each side shares a row, so keep them parallel.
- `features: { title, lede, items: [{ title, body, visual, status, link }] }`. `visual` is `mods`, `privacy`, `patches` or `remote`.
- `plans: { title, lede, items: [{ name, price, unit, body, status, cta }] }`
- `questions: { title, items: [{ q, a }] }`
- `close: { title, command, note, primary, secondary }`

Links are `{ label, href }`; relative paths resolve from the page. The Markdown body is not rendered on the landing page, but it still feeds search and RSS.

**Illustrations are working HTML** built from the product's real commands, files and settings. They are hidden from assistive technology, labelled as drawings, and mark sample values. Don't present them as screenshots.

**Facts are read, not typed.** The Zed version, patch count and line counts come from `upstream/stable.json` and `patches/` at build time. Don't write them into copy.

## Do and don't

- **Do** use the existing tokens, and give any new one a light and a dark value.
- **Do** reach for a hairline or space before a box.
- **Do** say what is planned, with a badge.
- **Don't** add a second accent, green, gradients in the interface, or a display face.
- **Don't** frame the rails, tables or section heads.
- **Don't** nest cards or add shadows to anything that doesn't float.
- **Don't** set text in faint, or use mono for prose.
- **Don't** copy Herdr's mascot, copy or screenshots.
