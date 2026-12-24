# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

Primary: developers who write native UI mods for Jeg and publish them to the
marketplace repository (`github.com/jerlendds/jeg-marketplace`). They arrive
with an editor open beside the browser, looking for an API detail, a manifest
field, a permission rule, or a template to copy.

Secondary: people who run Jeg as their daily editor and need install, update,
and remote-workspace setup guides.

## Product Purpose

Jeg is a patch-based distribution of Zed: build scripts, a source overlay, and
downstream patches that turn a pinned upstream release into Jeg binaries. Its
own additions include a native mod surface for additions/changes to the Zed GUI (*JavaScript in an embedded QuickJS VM that renders native GPUI elements). The docs site (`./docs`, built with Quartz 5*) explains how to use Jeg and how to build mods for it. **Success**: a mod author finds the exact API, manifest, or permission answer in seconds and leaves with working code.

## Positioning

Not a conventional fork: Jeg never merges upstream history, it replays a small,
focused patch stack on a pinned upstream commit. UI mods render native
GPU elements, separate from Zed's WASM extensions.

## Operating Context

Readers keep the docs open next to the editor and a terminal. Pages are mostly
reference material: manifests (`mod.json`), JavaScript examples, directory
trees, command palette names, and permission files.

## Capabilities and Constraints

- Planned (not yet shipped, do not document as available): the
  `jeg-marketplace` repository and mod template, the `jegd` daemon for remote
  workspaces over LAN or Tailscale, and a paid "Secure Sync" service.
- Client-side usage metrics and diagnostic uploads stay disabled in Jeg; the
  docs site ships without analytics.
- Jeg's user data is separate from Zed's. The internal Cargo binary is still
  named `zed`.

## Brand Commitments

- Name: Jeg (lower-case `jeg` in code and paths). "jeg ~ Noun (machinery):
  alternative form of jig."
- Binding visual references (supplied 2026-12-17): dark instrument panels with
  hairline borders, dotted grids and timelines, monospace numerals and
  measurements, a green status accent, categorical colour dots, and light
  blueprint-style measurement canvases. Dark-first, with a light theme.

## Evidence on Hand

- Real content: `docs/content/mods/index.md` (UI mod API), the repository
  `README.md` (build, patch workflow, update feed).
- Absent and not to be invented: pricing pages, testimonials, user counts,
  benchmark numbers, marketplace listings.

## Product Principles

1. The answer before the atmosphere: reference content is findable in seconds.
2. Say only what ships; label what is planned.
3. Private by default: no tracking on the product or its docs.
4. Downstream, not divergent: explain changes relative to upstream Zed.
