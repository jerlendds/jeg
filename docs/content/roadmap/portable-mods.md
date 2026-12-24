---
title: Portable mods
description: Planned cross-device mod architecture, manifest v2, host modules, and lifecycle.
tags:
  - roadmap
  - planned
  - mods
---

> [!warning] Not yet implemented
> Portable mods, manifest v2, and the `jeg.*` host modules below are
> **planned**. Today's mods are desktop-only. They run in the local QuickJS VM
> and use the API in [[mods/index|Native UI mods]]. That API keeps working.

## Goal

The goal is one JavaScript authoring API and one package format, rendered
natively on every platform. GPUI will not run on phones, and mods cannot call
arbitrary native methods remotely.

## Layers

1. **Authoring SDK.** It includes:
   - `View`, state, and props
   - Native element builders
   - Theme tokens and accessibility
   - Lifecycle hooks
   - Typed declarations for the Jeg host modules
2. **View IR.** A versioned, serializable intermediate representation (IR):
   - A keyed node tree with strict node and property schemas
   - Layout constraints, text, input primitives, and styles
   - Event IDs and animation declarations
   - References to specialized visual data

   No Rust references, function pointers, GPUI types, or platform API names
   cross the wire.
3. **Runtime.** It provides:
   - One isolated scope per installation
   - Independent view instances that can be canceled
   - Cached, immutable render snapshots
   - Callbacks bound to a render generation
   - Stable keys for native input state
4. **Renderer adapters.** GPUI renders on desktop, and first-party native
   components render on mobile, with a mapping table and conformance fixtures.
   An unsupported feature either uses its declared fallback or the contribution
   is unavailable. Nothing runs partially in silence.
5. **Host broker.** Every call is a typed, capability-checked RPC:
   - Remote operations go through `jegd`.
   - Editor operations go through a validated desktop adapter.
   - Device operations go through a separately reviewed first-party API.

## How it runs on mobile

1. Isolated mod logic runs on the daemon and produces view snapshots or keyed
   patches.
2. The phone renders native UI from that data and sends back semantic events.
3. Focus, typing, scroll, pan, zoom, and animation all stay local. Events are
   batched and responses are matched to the current generation.
4. Pointer frames and keystrokes are never sent to the daemon one at a time.

Cached views are read-only offline, except for drafts that are explicitly
supported. Not every desktop mod will run unchanged on a phone.

## Runtimes

| Runtime | Use |
| --- | --- |
| Local trusted (legacy) | Mods you install yourself. This is today's QuickJS VM. |
| Isolated portable | The default for downloaded third-party packages. |
| Bundled first-party | Reviewed mods that use the same public contracts where feasible. |
| Platform adapter | Desktop-only features. The store shows which surfaces a mod supports. |

The legacy modules `gpui-kit`, `gpui-base`, and `jeg` keep their current
behavior. The portable API gets its own version number and does not claim full
GPUI Kit compatibility. Zed's WASM extensions are unchanged.

## App store constraints

Apple's App Store guideline 4.7 and Google Play's rules on downloaded code both
restrict what a mobile app can run. Before any downloadable mobile execution or
remote-provided UI ships, the architecture needs an actual policy review.
Running code remotely does not get around these rules.

The first mobile catalog will offer only compatible, signed remote-view
packages, rendered by bundled renderers. Downloaded code gets no native bridge.

## Manifest v2 (draft)

This example is illustrative only. The final schema will be versioned and
tested.

```json
{
  "schemaVersion": 2,
  "id": "org.example.run-graph",
  "name": "Run Graph",
  "version": "0.1.0",
  "apiVersion": "^1.0",
  "entry": "main.js",
  "targets": ["desktop", "mobile"],
  "execution": "daemon-worker",
  "permissions": [
    { "capability": "agents.runs.read", "scope": "current-workspace" }
  ],
  "contributions": [
    {
      "id": "run-graph",
      "title": "Run Graph",
      "surfaces": ["tab", "dock", "mobile-sheet", "mobile-screen"]
    }
  ],
  "requires": ["native.graph.v1"],
  "fallback": "run-list"
}
```

Today's manifests, with `name`, `description`, `commands`, and the local
permissions file, will migrate with tests and warnings. Registry packages
carry:

- A publisher namespace and an immutable version
- A digest and a signature
- Declared assets
- Platform and feature constraints
- A permission set

A grant binds to a package's identity, its version policy, and a resource
scope. If the code changes or asks for more privileges, the old grant does not
carry over without an approved update policy.

## Contribution surfaces

- The existing dock, tab, split, and modal surfaces, plus a choice of dock
  position
- Full-screen workspace views, status bar and sidebar slots, navigation
  entries, and command palette entries
- Scoped context menus, tab and pane chrome, overlays, notifications, and
  declarative deep-link handlers
- Mobile equivalents:

  | Desktop | Mobile |
  | --- | --- |
  | Tab | Screen |
  | Dock | Drawer or bottom sheet |
  | Menu | Context actions |
  | Split | Tablet column, or stacked navigation |
  | Modal | Native sheet or dialog |

  The host keeps control of navigation, back, keyboard, safe areas,
  accessibility, and security chrome.

A mod may never:

- Replace the trusted permission UI
- Spoof the host's identity
- Capture all keyboard input
- Intercept security shortcuts
- Block the emergency disable

## Host modules (proposed)

| Module | Scope |
| --- | --- |
| `jeg.workspace` | `current`, `list`, `openView`, `layout`, `onChange` |
| `jeg.project` / `files` | Scoped list, read, search, and write, with revisions |
| `jeg.editor` / `buffers` | Desktop selections, commands, and semantic edits, gated by capability |
| `jeg.diagnostics` | `summary`, `list`, `subscribe`. The existing `summary()` stays. |
| `jeg.agents` / `tasks` / `approvals` | List and subscribe. Start, cancel, and approve need separate grants and trusted consent UI. |
| `jeg.git` / `artifacts` | Status, diff, and read. Mutations need narrower grants. |
| `jeg.commands` | An allowlisted command registry. It does not dispatch arbitrary Zed actions. |
| `jeg.storage` | Key-value storage scoped to the install or workspace, with quotas and migrations |
| `jeg.events` / `resources` | Subscriptions, cancelable scoped tasks, and bounded timers |
| `jeg.net` | Brokered fetch to allowlisted domains, with an explicit grant |
| `jeg.ui` | `openView`, dialogs, notifications, primitives, theme, and animation |

Declarations, docs, and validators will be generated from one shared contract,
with semantic versioning and feature discovery. JavaScript receives only
serializable objects and opaque handles.

## Lifecycle

```text
install -> disabled -> enabled -> instantiate -> mount -> update
        -> suspend/resume -> unmount -> unload
```

Each subscription, timer, process, and storage handle records:

- The mod and instance
- The workspace and generation
- The permissions in force
- Who can cancel it

Revoking or unloading a mod has these effects:

- Its async work is canceled.
- Its contributions are removed.
- Its generations are invalidated.
- Its UI is torn down.

Reloading keeps layout references and state only through explicit, versioned
migrations. A failing mod shows a placeholder that names it and offers a
recovery action. It does not crash the editor.
