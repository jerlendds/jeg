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
validates `layouts/*.json`, `keys.json`, and `programs.json`, but those
files do not customize the editor until their respective providers land.

Press **Ctrl+Alt+Shift+Escape** to restore the editor's default bindings
without parsing your custom key files. Jeg moves `keymap.json` and
`keys.json` aside as `*.reset-<time>` backups. The recovery hook also
supports backing up an active custom layout once a layout provider is installed.
It leaves personal notes and other layouts alone.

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
Host commands still require a synchronous click and the corresponding grant.

Jeg can probe initialization and the initial render without starting host
jobs. In that mode `cx.checking` is true. Removal, reload and quit cancel
regular jobs before calling the optional `close(cx)` hook. That hook can
await a `cx.sleep(ms)` started before its first `await`; cleanup is best
effort with a 100 ms budget. It cannot run commands or schedule regular jobs.
Revoked approval or removed required files stop the runtime without running
cleanup.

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

`run` (also available as `commands.run`) queues a command from a click handler.
The host validates it when the handler returns and reports failures as toasts.
The bridge does not dispatch arbitrary Zed actions. Call `cx.notify()` after
changing view state to replace the cached render description. Built-in
diagnostic data changes also invalidate views that have diagnostic access.

Jeg bounds VM memory, stack, execution time, output size, and live instances.
Script callbacks are scoped to their instance and render generation. There are
no filesystem, network, subprocess, timer, or worker APIs. These checks limit
the host API; the in-process VM is not an OS sandbox for a marketplace. Only
approve local code you trust.

Context menus, tab or pane chrome injection, link handlers,
custom animations, and batched canvas rendering are not part of this initial API.
