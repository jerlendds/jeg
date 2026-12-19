---
version: 1
slug: "quartz-components-frames-homeframe-tsx"
primary_target: "quartz/components/frames/HomeFrame.tsx"
related_targets: ["quartz/styles/home.scss", "content/index.md"]
---

## Scope

The docs site home page (`content/index.md` with `view: home`), rendered by the `home` frame (`quartz/components/frames/HomeFrame.tsx`, `quartz/styles/home.scss`). Mode: Persuade. Visitor: developers deciding whether to try Jeg; primary action is downloading a release, secondary is writing a mod.

## Direction contract

THESIS: A landing page that reads like an open buffer: near-black ground, two-tone Geist headlines, hairline sections, and one loud object, a tilted wall of editor windows in different palettes. Replaces the pixel-field signboard.

OWN-WORLD: See DESIGN.md. Dark by default, light theme supported. Amber is the only accent.

STORY: The visitor reads what Jeg is, sees an editor wearing many looks, compares Jeg with stock Zed row by row, reads each feature beside its illustration, learns what is free and what is planned, and leaves with a download or the mod docs.

FIRST VIEWPORT: Shared site header; headline, lede, Download Jeg and Write a mod at left with a mono line of repository facts; the window wall at right, labelled as drawn.

FORM: pinned by the user's five herdr.dev screenshots (2026-12-19).

## Unresolved decisions

- The Markdown body of the home page is not rendered on the landing; it still feeds search, RSS and the description.
