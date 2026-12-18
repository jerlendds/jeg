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

Choose **Reload Mods** in the panel to apply edits or revoke a grant. Reload
unloads existing instances across windows; reopen the views you want. A mod
whose manifest requests a capability missing from the corresponding grants
entry is disabled. A grant the mod did not request provides no access. Grants
approve the files at the given local mod ID, not a hash of a particular version.

## UI and host APIs

The modules `gpui-kit` and `gpui-base` describe native elements.
`jeg` exposes permission-checked app data and commands. See the
[TypeScript declarations](../../overlay/crates/zed/src/ui_mods/api/jeg-ui-mods.d.ts)
for the API surface. Mod entry points are plain synchronous JavaScript modules.
Bundle helper code into `main.js` if needed; the loader only provides these
three modules. It does not load relative modules, Node modules, or bytecode.

Manifest commands support `dock` (inside the right-hand UI Mods panel), `tab`,
`split`, `modal`, and `overlay`. A manifest contribution is a user-invoked open action,
not permission for JavaScript to open more views. Each open creates an
independent instance. Splits opened from the palette default to the right.

An `overlay` opens a centered floating pane above the current workspace without
blocking clicks outside the pane. Use **Close** or press **Escape** while the pane
has focus. A newer overlay covers the previous one; closing it reveals the
previous instance with its state intact. Reloading mods closes their overlays.
To open one from a click handler, request `workspace.open_view` and call
`run("overlay.open", { props: { start: 10 } })`. Like tabs and splits, this opens
another instance of the calling mod.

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
