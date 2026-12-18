---
version: 1
slug: "quartz-components-frames-homeframe-tsx"
primary_target: "quartz/components/frames/HomeFrame.tsx"
related_targets: ["quartz/styles/home.scss","content/index.md"]
---

## Scope

The docs site home page (`content/index.md` with `view: home`), rendered by the `home` frame (`quartz/components/frames/HomeFrame.tsx`, `quartz/styles/home.scss`). Mode: Persuade. Visitor: developers deciding whether to try Jeg; primary action is downloading a release, secondary is writing a mod.

## Direction contract

THESIS: A landing page set like a weathered dot-matrix signboard: a cream card inset into a dithered pixel field, the headline in dot-matrix type. Refuses the docs' green-accent instrument panel and the category's split hero with a product screenshot.

OWN-WORLD: Cream paper (#f3f2e9, card #f8f7f0), ink (#1c1f1c) for type and primary actions, a build-time pixel field in slate, wheat, oxide and ink. Oxide (#9a3b2a) is the only emphasis colour; no green anywhere. Doto for display, Geist for text, Geist Mono for measurements.

STORY: The visitor reads what Jeg is in one line, sees the proof (Zed v1.33.0 + 4 patches, real line counts), compares Jeg with stock Zed, sees each feature as working interface, learns the editor is free and Secure Sync ($5/mo) is planned, and leaves with a download or the mod docs.

FIRST VIEWPORT: Ink announcement bar; full-bleed pixel field; frosted ink nav pill top centre (pixel mark + jeg, Docs, Mods, Releases, GitHub); cream card bottom-centre holding the dot-matrix headline, lede, Download Jeg (ink pill) and Write a mod (outline pill), with a mono proof line and the jig definition at its foot.

FORM: pinned by the user's reference images 11–15 (request: "completely custom layout … view: home detection in frontmatter", "shouldnt use primary green accent"); seed: none (pinned).

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance

## Unresolved decisions

- Reference 13's large product panel on the field is not built. The feature cards carry the product as working interface; a full Jeg editor panel would need real screenshots or a large authored mock, deferred until real editor captures exist.
- The Markdown body of the home page is not rendered on the landing; it still feeds search, RSS and the description.
