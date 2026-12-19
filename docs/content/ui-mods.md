---
title: Native UI mods
description: Write JavaScript mods that render native GPUI elements in Jeg.
---

Jeg's UI mods run JavaScript in an embedded QuickJS VM and render native GPUI
elements. They are separate from Zed's existing WASM extensions. The UI API is
inspired by [Herdr](https://herdr.dev/) and GPUI Shell; it is not a drop-in
replacement for their APIs.

## Open the bundled mod

Search the command palette for **UI Mods: Toggle**, or click the **UI Mods**
icon on the right of the status bar. Open **Project Health** to see the current
workspace's LSP error and warning totals. **Open Diagnostics** opens Jeg's
native diagnostic list. **Open in Split** opens a second view with independent
state. You can also search for **UI Mods: Project Health: Open in Split**
directly in the command palette.
Choose **UI Mods: Project Health: Open as Overlay** to try a floating pane.
Drag its title bar to reposition it.

## Install a local mod

Put each mod in a directory under the Jeg configuration directory, for example:

```text
~/.config/jeg/
├── ui-mod-permissions.json
└── mods/
    └── counter/
        ├── mod.json
        └── main.js
```

On Linux the location respects XDG configuration; on Windows it is under
roaming AppData. With a custom Jeg user-data directory, use its `config`
subdirectory. Use lower-case letters, digits, and hyphens for mod IDs.

`mods/counter/mod.json`:

```json
{
  "name": "Counter",
  "description": "An independent count in each view.",
  "commands": [
    { "title": "Counter: Open Tab", "surface": "tab" }
  ]
}
```

`mods/counter/main.js`:

```js
import { View, div } from "gpui-kit";
import { v_flex } from "gpui-base";

export default class Counter extends View {
  init(props) {
    this.count = props?.start ?? 0;
  }

  render() {
    return v_flex()
      .gap(8)
      .p(12)
      .child(`Count: ${this.count}`)
      .child(
        div().id("increment").on_click((_event, cx) => {
          this.count += 1;
          cx.notify();
        }).child("Increment"),
      );
  }
}
```

Add the mod ID to `ui-mod-permissions.json`. An empty list approves the app's
basic UI API, but no additional capabilities:

```json
{
  "counter": []
}
```

Jeg watches mod files and approvals. A save reloads affected instances across
windows in place, keeping their surface and original props but starting a fresh
JavaScript instance. Invalid edits leave the last good instance running. Open
**UI Mods** for errors, or look for a sidecar such as `main.js.error` beside
the affected file. A good save clears the error. Deleting the mod, its manifest,
or its entry point stops the old runtime, as does revoking a required permission.
An unreadable or invalid approval file also disables local mods until fixed.

Use **Reload Mods** to force a rescan. A mod is disabled if its manifest
requests a capability not present in its grants entry. A grant the mod did
not request provides no access. Grants approve a local mod ID, not a hash of
a particular version.

## Local reference and recovery

On startup Jeg generates `AGENTS.md` and `jeg-ui-mods.d.ts` in the config
directory. If a destination is user-owned, Jeg writes the generated copy
under `generated/` instead. It never writes `AGENTS.local.md`.

Jeg also watches the native `settings.json` and `keymap.json`; invalid edits
leave the last good configuration active. The reload layer monitors and
validates `layouts/*.json`, `keys.json`, and `programs.json`. Named
layouts are opt-in; the other two files are reserved for future providers.

Press **Ctrl+Alt+Shift+Escape** to restore the editor's default bindings
without parsing your custom key files. Jeg moves `keymap.json` and
`keys.json` aside as `*.reset-<time>` backups. The recovery hook also
backs up the active layout and returns to the native workspace.
It leaves personal notes and other layouts alone.

## Workspace layouts

Use **Layout:** in the command palette to see layout titles and preview
descriptions, then choose a layout. **Layout: Native Workspace** turns file-defined
composition off. A fresh profile starts with the native workspace unchanged.

Create a layout in Jeg's config directory as `layouts/workbench.json`:

```json
{
  "title": "Workbench",
  "preview": "Files beside the editor",
  "root": {
    "id": "workspace",
    "type": "row",
    "dividers": true,
    "children": [
      { "id": "files", "type": "block", "content": { "panel": "ProjectPanel" },
        "size": { "px": 260 }, "min": 150, "max": 480, "optional": true },
      { "id": "editor", "type": "block", "content": { "tab": "active" },
        "size": { "weight": 1 } }
    ]
  }
}
```

Use exactly one `{"tab":"active"}` block. It shows the existing editor pane
group; a layout never moves or closes items. Rows and columns share remaining
space by weight after fixed-size siblings. Set `dividers: true` for drag handles,
and give every node a stable, unique `id`. A stack selects one child by its
`active` ID and uses native tabs, or a mod header such as
`"header":{"mod":"my-tabs","props":{}}`. `hidden` hides a node;
`optional` omits unavailable blocks instead of showing a placeholder.

A block can show an existing native `panel` (by panel key or persistent name),
the currently open `dock` (`left`, `right`, or `bottom`), an approved `mod`
(with optional `props`), a `terminal` (title or `active`), or an `agent`
(`focused` or a retained thread ID). Terminal and agent blocks reuse views;
they do not start a shell or agent. Named `slot` blocks can be supplied by a
workspace provider. Native zoom temporarily takes precedence over a composition.

Jeg remembers the selected layout, drag sizes, visibility, and stack selection.
An edit to an authored field clears that field's old click override. An invalid
save keeps the last good layout. **Duplicate Current** copies the authored
layout, clicks, and any saved option preferences, then switches to the copy.
**Reset Current Clicks** saves a backup, clears clicks, and restores the shipped
source for the bundled layout. On upgrade, edits to `stock.json` are saved as a
personal `stock-edited` layout rather than overwritten.

The host registry exposes `layout.list` (including previews) and
`layout.switch`, `layout.set`, `layout.select`, `layout.show`, `layout.hide`,
`layout.toggle`, `layout.resize`, `layout.clone`, and `layout.reset`.
Mods need `layouts.read` to list layouts and `layout.write` for mutations. Use
`layout.switch { "name": "native" }` to turn composition off.

## UI and host APIs

The modules `gpui-kit` and `gpui-base` describe native elements.
`jeg` exposes permission-checked app data and commands. See the
[TypeScript declarations](../../overlay/crates/zed/src/ui_mods/api/jeg-ui-mods.d.ts)
for the API surface. Import helpers with static relative specifiers such as
`./lib/counter.js`. Specifiers must stay inside the mod directory and cannot
pass through symlinks. The import graph is capped at 32 local modules,
128 import resolutions, 128 KiB per file, and 512 KiB total. Each copy
evaluates the same source snapshot in a separate VM; module variables are
not shared between copies. Dynamic imports, top-level await, Node modules,
and bytecode are not supported.

Manifest commands support `dock` (inside the right-hand UI Mods panel), `tab`,
`split`, `modal`, and `overlay`. A manifest contribution is a user-invoked open action,
not permission for JavaScript to open more views. Each open creates an
independent instance. Splits opened from the palette default to the right.

An `overlay` opens a centered floating pane above the current workspace without
blocking clicks outside the pane. Use **Close** or press **Escape** while the pane
has focus. A newer overlay covers the previous one; closing it reveals the
previous instance with its state intact. Reloading a mod keeps its overlay
and position, and replaces the JavaScript instance inside it.
To open one from a click handler, request `workspace.open_view` and call
`run("overlay.open", { props: { start: 10 } })`. Like tabs and splits, this opens
another instance of the calling mod.

### Jobs and view lifetime

Schedule work from `init`, a click, or another job. `cx.task(callback)` runs
on a later turn; `cx.after(ms, callback)` waits for a whole number of
milliseconds between 0 and 60,000. Both wait at least 16 ms. A copy can
have up to eight outstanding jobs; use `cx.cancel(id)` to cancel one.

```js
init(_props, cx) {
  this.ticks = 0;
  const tick = next => {
    if (next.visible) {
      this.ticks++;
      next.notify();
    }
    next.after(1000, tick);
  };
  cx.task(tick);
}
```

Hidden tabs, the closed dock, and covered overlays stay mounted. Jobs can
read `cx.visible` to skip unnecessary work. Initialization runs before the
copy is shown, so check visibility in the job rather than in `init`.
Each callback gets a fresh context, which expires when that callback returns,
even if it returns a promise. Do not hold it across `await`; put work that
needs a host context in a job callback. There are no global timers.
Submit host commands during the synchronous part of a click or a job. The corresponding grant is still required.

Jeg can probe initialization and the initial render without starting host
jobs. In that mode `cx.checking` is true. Removal, reload and quit cancel
regular jobs before calling the optional `close(cx)` hook. That hook can
await a `cx.sleep(ms)` started before its first `await`; cleanup is best
effort with a 100 ms budget. It cannot run commands or schedule regular jobs.
Revoked approval or removed required files stop the runtime without running
cleanup.

### Props, storage, and live snapshots

`props()` from `jeg` returns a fresh copy of the view's original JSON props
(or `null`). The `localStorage` global, also exported by `jeg`, stores strings.
Copies with the same mod ID and equivalent props see the same values immediately.
Object key order does not matter; array order does. Mods with different IDs or
props do not share local storage. The null-props partition is also reserved for
standalone link handlers when that feature lands.

For deliberate sharing across mods and props, request **`state.shared`** in
the manifest and approve it in `ui-mod-permissions.json`. Granted mods can
use `shared(key)`, `setShared(key, value)`, and `removeShared(key)` for JSON
values. Missing shared keys read as `null`. The shared store is not private
from other mods with that grant.

Read snapshots in `render(cx)` to subscribe automatically, or subscribe
explicitly with `cx.subscribe("local_storage")`, `cx.subscribe("shared")`,
`cx.subscribe("diagnostics")`, or `cx.subscribe("visibility")`. Subscriptions
are replaced each render; closing a copy removes its subscriptions. For
example, reading `cx.visible` in render subscribes to visibility changes
without a timer. Jobs always receive the current snapshot.

Write state from a synchronous init, click, drag, or job callback. Render
is read-only. Close hooks and expired callbacks cannot access state.
Writes become visible when the callback succeeds. A failed staged reload
does not publish any of its initialization writes. Check mode starts with
empty in-memory stores and never persists them.

Both stores are bounded and save asynchronously to `ui-mod-state.json` in
Jeg's current user data directory (isolated by `--user-data-dir`). Limits
include 128 local partitions per profile, 128 entries and 24 KiB of JSON
per partition or shared store, and 16 writes per turn. Interrupted writes
do not replace the last complete file; corrupt data is moved to a
`ui-mod-state.json.corrupt-*` backup before starting empty.

Add `.onDrag(handler)` to any element with an `.id(...)` to handle a left-button
drag. For example:

```js
div().id("drag-target").child("Drag me").onDrag((event, cx) => {
  this.offset = event.deltaX;
  cx.notify();
});
```

A drag event carries the pointer's window coordinates (`x`, `y`) and the
distance from the start of the drag (`deltaX`, `deltaY`), in logical pixels.
An element handler doesn't move the element automatically. To make an overlay
title bar draggable, define `onDrag(event, cx)` on the view class itself, as
Project Health does. The host moves the pane and keeps it in the window; return
`false` from the handler to reject a move. The **Close** button isn't a drag handle.

| Capability | API |
| --- | --- |
| `diagnostics.read` | `diagnostics.summary()` returns workspace error and warning counts. |
| `diagnostics.open` | `run("diagnostics.open")` opens the built-in diagnostics view. |
| `workspace.open_view` | `run("pane.split", { direction, mod, props })`, `run("tab.open", { mod, props })`, `run("modal.open", { mod, props })`, and `run("overlay.open", { mod, props })` open another instance of the **same mod**. The `mod` field is optional. |
| `notifications.show` | `run("notification.show", { message })` shows a short, mod-attributed toast. |
| `state.shared` | `shared(key)`, `setShared(key, value)`, and `removeShared(key)` access profile-wide JSON state. |
| `app.control` | `app.help`, `app.palette`, and `app.settings` open the editor's native surfaces. |
| `window.control` | `window.minimize`, `window.maximize`, `window.close`, `window.restart`, `window.set_title`, `window.set_visible`. |
| `focus.control` | `pane.focus` focuses an editor pane. |
| `project.read` | `snapshot("project")` exposes visible root names and whether the project is remote. |
| `workspace.read` | `workspace` and `focus` snapshots report pane count and actual center-pane focus. |
| `window.read` | `window` reports the window ID, visibility, maximized and fullscreen state. |
| `settings.read` | `settings` and `theme` expose configured font sizes, theme name and appearance, not raw settings. |
| `layouts.read`, `keys.read` | `layouts` lists native center-pane IDs and the active layout name when available; `keys` reports binding count and revision, not keybinding arguments. |
| `features.read` | `features` contains the public read models registered by optional feature providers. |

### Typed host commands

Import `commands` and `snapshot` from `jeg`. `commands()` returns the
command schemas available to your mod. Reading `snapshot(topic)` in
`render(cx)` subscribes to changes for that topic; an ungranted or unknown
topic is unavailable. A window-dependent snapshot can be `null` during
initialization, a check, or when its workspace is inactive. Window and pane
IDs are strings valid only for the current app session.

```js
div().id("open-settings").on_click(async () => {
  const result = await commands.call("app.settings");
  this.status = result.ok ? "Settings requested" : result.error.message;
}).child("Open settings")
```

`commands.call(command, args?, windowId?)` resolves to `{ ok: true, value }`
or `{ ok: false, error: { code, message } }`. It runs after the callback
returns control to Jeg, and a surviving view redraws when the result arrives.
Do not reuse `cx` after awaiting. The legacy `run` and `commands.run`
return nothing and report failed requests as toasts. Each click or job
can queue at most four requests. A reload or close drops pending work for
the old copy. Native window actions report acceptance, not completion of
a window manager operation or a save/restart prompt. Hiding minimizes;
showing requests native activation/restoration. The editor can replace a
temporary title when the active file or project changes.

A mod may open only its own approved views, in its owning window. An explicit
invalid ID is an error, not a request to use the focused target. A tab or split
copy opening another tab or split defaults to its own pane. The UI Mods dock,
modal and overlay use the last active center pane when opening another view.
A layout slot must name the pane explicitly. Other commands without a pane ID
require actual focus in a center pane.

The same allowlist serves **Jeg:** entries in the palette, native keybindings
and the CLI. These are user actions, not mod grants. A sample entry in
`keymap.json`:

```json
[{ "bindings": { "ctrl-alt-m": ["ui_mods::RunCommand", { "command": "window.maximize" }] } }]
```

Use the Jeg CLI executable (named `cli` in a development build) to discover,
read or invoke commands:

```sh
jeg --host-command commands.list
jeg --host-command host.snapshot --host-args '{"topic":"window"}'
jeg --host-command pane.focus --host-window WINDOW_ID --host-args '{"paneId":"PANE_ID"}'
```

The CLI emits one JSON result and exits nonzero on errors. With no window ID,
it uses the active editor window. Choose the profile with the existing
`--user-data-dir` option. User-initiated view opens require a `mod` ID; that
mod must already be approved. There is no arbitrary Zed action bridge.

Jeg bounds VM memory, stack, execution time, output size, and live instances.
Script callbacks are scoped to their instance and render generation. There are
no filesystem, network, subprocess, or worker APIs and no JavaScript global
timers. These checks limit the host API; the in-process VM is not an OS sandbox for a marketplace. Only
approve local code you trust.

Context menus, tab or pane chrome injection, link handlers,
custom animations, and batched canvas rendering are not part of this initial API.
