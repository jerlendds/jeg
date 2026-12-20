---
title: Jeg
description: Zed, built from a pinned release, with native UI mods and no usage metrics.
view: home
home:
  hero:
    title: "The Zed\nyou can mod."
    lede: Jeg builds Zed from a pinned release, adds native UI mods written in JavaScript, and ships with usage metrics and diagnostic uploads switched off.
    primary:
      label: Download Jeg
      href: https://github.com/jerlendds/jeg/releases
    secondary:
      label: Write a mod
      href: ui-mods
    definition: "jeg ~ noun (machinery): alternative form of jig."
  announcement:
    text: "Native UI mods are in: JavaScript that renders native GPUI elements."
    link:
      label: Read the API
      href: ui-mods
  compare:
    title: "Same editor.\nYour rules."
    lede: Jeg keeps Zed's editor and replays a short stack of patches on top. Here is what that stack changes.
    with:
      title: Jeg
      items:
        - Native UI mods written in JavaScript
        - Usage metrics and diagnostic uploads off at build time
        - Updates from Jeg's releases, never the upstream feed
        - User data kept apart from your Zed install
        - Focused patches on a pinned release
    without:
      title: Stock Zed
      items:
        - Extensions in WASM, no custom panels
        - Telemetry on until you switch it off
        - Updates from Zed's own feed
        - Settings shared with every Zed install
        - Whatever ships upstream, as it ships
  features:
    title: "Built for people\nwho change their tools."
    lede: Every claim below is a file you can read in the repository.
    items:
      - title: Mods that render native UI
        body: Write a view in JavaScript, open it as a dock, tab, split or modal. The bundled Project Health mod shows your LSP errors and warnings.
        visual: mods
        link:
          label: Open the bundled mod
          href: ui-mods#open-the-bundled-mod
      - title: Private by default
        body: Client-side usage metrics and diagnostic uploads are compiled out. Check for Updates opens Jeg's releases.
        visual: privacy
      - title: A patch stack, not a fork
        body: Jeg never merges upstream history. It fetches one pinned commit and replays each patch in order. A patch that does not apply stops the build.
        visual: patches
        link:
          label: Read the patches
          href: https://github.com/jerlendds/jeg/tree/main/patches
      - title: Your machines, one workspace
        status: Planned
        body: jegd will manage remote workspaces over your LAN or Tailscale, with Secure Sync as an optional paid service.
        visual: remote
        link:
          label: See the plan
          href: roadmap/jegd
  plans:
    title: "Free editor.\nOptional sync."
    items:
      - name: Jeg
        price: $0
        body: The editor, UI mods, and every patch. Download a release or build it from source.
        cta:
          label: Get Jeg
          href: https://github.com/jerlendds/jeg/releases
      - name: Secure Sync
        price: $5
        unit: / month
        status: Planned
        body: Keep workspaces in step across your machines. Not available yet.
        cta:
          label: Follow releases
          href: https://github.com/jerlendds/jeg/releases
  questions:
    title: Questions
    items:
      - q: Is Jeg a fork of Zed?
        a: Not a conventional one. The repository holds an upstream pin, build scripts, a source overlay and a stack of patches. It never merges upstream history.
      - q: Does Jeg send usage data?
        a: No. Client-side usage metrics and diagnostic uploads are disabled, and this site runs no analytics.
      - q: Where do updates come from?
        a: Jeg's releases page, or an update feed you configure. Jeg never uses Zed's editor feed.
      - q: Do UI mods replace Zed extensions?
        a: No. UI mods are JavaScript that renders native GPUI elements. They are separate from Zed's WASM extensions.
      - q: What is not finished?
        a: The mod marketplace and starter template, jegd for remote workspaces, and Secure Sync. None of them is available yet.
  close:
    title: "Build it\ntonight."
    command: ./dev/build.sh --strict --release
    primary:
      label: Download Jeg
      href: https://github.com/jerlendds/jeg/releases
    secondary:
      label: Read the docs
      href: ui-mods
---

## Write a mod

Start with [[ui-mods|Native UI mods]]. It covers the bundled **Project Health**
mod, where local mods live, the `mod.json` manifest, permissions, and the
JavaScript API.

## Build Jeg

Jeg is not a conventional fork. The repository holds an upstream pin, build
scripts, a source overlay, and a stack of focused patches. `get-repo.sh` fetches
only the pinned upstream commit. `prepare-zed.sh` copies the overlay and applies
the patch stack in filename order. A patch that does not apply stops the build.

## Privacy

Jeg disables client-side usage metrics and diagnostic uploads. Without a
configured update feed, **Check for Updates** opens
[Jeg Releases](https://github.com/jerlendds/jeg/releases). This site runs no
analytics.

## Planned

These are in progress and not available yet: a mod marketplace and starter
template, `jegd` for remote workspaces over a LAN or Tailscale, and Secure Sync.
The [[roadmap/index|roadmap]] describes the planned work. None of it is
implemented yet.
