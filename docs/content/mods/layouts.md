---
title: "Workspace layouts"
description: "Create a layout, arrange panes and floating blocks, and expose options in Settings."
---

Create a layout, arrange panes and floating blocks, and expose options in Settings.

## Workspace layouts

Use **Layout:** in the command palette to see layout titles and preview
descriptions, then choose a layout. **Layout: Native Workspace** turns file-defined
composition off. A fresh profile starts with the native workspace unchanged.

### Shipped workspace controls

Choose **Layout: Jeg Main** or **Layout: Jeg Terminal**. The second layout
puts an available terminal first and the sidebar on the right. Both keep the
editor and use the platform window controls. Choose **Layout: Native Workspace**
to return to the standard editor.

In Spaces, register a saved local workspace. Use **New** to capture a session
tab or start a terminal beside a specific pane. The ellipsis beside a tab
renames it. The arrow returns to a recent tab. Use the pane header menu for
terminal actions, zoom, rename and close. The status bar toggles the sidebar
and remembers Files and Changes separately for each space until exit.
Tab and Enter operate buttons. With the tab strip focused, press **N** for
New. In Spaces, press **S** for the picker. Escape dismisses a dialog.

To replace just the main tab strip, install and approve a mod named
`sheet-tabs`. The terminal layout uses `tabs` independently. Removing the
override, revoking approval or a runtime failure restores the stock strip.
The replacement runs with its own permissions. Switch to the native layout
from Help to return to the editor's built-in controls.

In layout content, use `{"mod":"sheet-side"}` for a combined sidebar or
`spaces` and `agents` separately. Use `sheet-pane` or `pane` for pane headers,
`workspace-chrome` for navigation and `workspace-status` for status.
Modal providers include `menu`, `prompt`, `confirm`, `help`, `picker`, `toast`
and `peek`. The native worktree panel uses `{"slot":"worktree"}`.
Existing layouts using `jeg-chrome` directly keep their original behavior.

Use **Duplicate Current** before customizing. Move blocks with their
`content` intact or give a duplicate a unique layout node ID. The
`jeg-chrome` mod takes `props.region` set to `spaces`, `agents`, `tabs`,
`header` or `status`. Place `header` in the editor's pane header to receive
its pane ID. If you rename the sidebar container, pass its ID as
`props.sidebar` to Spaces and Status. For custom code, create a mod in
`mods/my-chrome/`, review and grant its requested permissions, then replace
the mod ID in the desired blocks. Jeg creates missing layout files and
preserves existing files.

With `features.read`, `snapshot("features").sessions` reports local spaces
grouped by `machine`, their tabs, active IDs and recent IDs. Remote sessions
are unavailable. With `sessions.control`, call `run("session.change", args)`.
Use `{action:"newSpace"}` or `{action:"newTab"}` for the active workspace,
`{action:"select",id}`, `{action:"rename",id,name}` or
`{action:"move",id,index}` for a space or tab. The index starts at zero.
Use `{action:"files",id}` or `{action:"changes",id}` with the active space
ID to toggle the native `space-files` or `space-changes` slot.

### Create a layout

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

### Appearance fields

Any node accepts these fields:

- `background`: a color, `{ "gradient": ["#2a6cbd", "#0b2a57"], "angle": 165 }`,
  or `{ "image": "backgrounds/sky.jpg", "fit": "cover" }`. An image path is
  relative to the config directory, and `fit` is `cover` or `contain`.
- `border`: `{ "width": 1, "color": "border" }`.
- `focus`: `{ "border": { "width": 1, "color": "accent" } }` replaces `border`
  while the node contains the keyboard focus.
- `radius`: rounds the node. Content moves in slightly to stay inside the curve.
- `shadow`: `sm`, `md`, or `lg`. Leave `gap` or `padding` around the node for it.
- `padding`: one number, or `[vertical, horizontal]`.

Rows and columns accept `gap`. Colors are theme color names or `#rrggbb[aa]`.

Rows, columns, and stacks can instead cut their square content with
`"corners": { "radii": [11, 11, 11, 11], "outside": "chrome" }`. Radii run from
top left, clockwise, and stop at 13. `outside` is the opaque color behind the
container. The cut is skipped where it would slice another outline: if the
container or a node in that corner has its own radius, border, or shadow.
It is also skipped inside another rounded container and in translucent windows.

The editor block can frame each native pane with `content.pane`:

```json
{ "tab": "active", "pane": {
  "gap": 6, "radius": 6, "background": "editor_background",
  "border": { "width": 1, "color": "border" },
  "focus": { "width": 1, "color": "accent" },
  "veil": 0.3,
  "header": { "content": { "mod": "pane" }, "height": 30, "position": "top" }
} }
```

- `focus` replaces `border` while the pane has focus. `gap` is the space between
  panes.
- `veil`, from 0 to 1, fades every pane except the selected one into the editor
  background. A lone or zoomed pane isn't faded.
- A pane on its own has no frame. Set `"lone": true` to frame it too, and
  `"focus_lone": false` to keep its regular border.
- `corners` cuts each pane's square content, with the same `radii` and `outside`
  as above. Give the editor block a solid `background` of the same color as
  `outside`. The cut is skipped if the pane has a `radius`, if a container
  around it is rounded, or if its lines are translucent without an opaque
  `background` behind them.

`header` without `content` styles the native tab bar. With `content`, the pane's
tab bar is replaced by one copy of that mod per pane:

- `height` is in pixels (30 by default) and `position` is `top` or `bottom`.
- `"reveal": "hover"` shows the header only while the pointer is on the pane. It
  is drawn over the content, which keeps its size. This works for native tabs too.
- `"hidden": true` removes the header, native or not.
- `"program_background": true` fills the header with the background of a
  full-screen terminal program when one solid color covers most of the screen.

If the mod isn't available, the pane shows its native tab bar.

### Arrange panes

In a split, move the pointer to a pane's top edge to show its grip, and drag it
onto another pane. Dropping on the center swaps the two; dropping near an edge
puts the pane beside the other. Press **Escape** or drop anywhere else to cancel.
Tabs, unsaved changes and focus stay as they were. A lone or zoomed pane has no
grip. Set `"movable": false` on a layout node to turn grips off inside it; the
nearest value wins. The native workspace has no grips.

The `pane.*` commands in [Typed host commands](mod-api.md#typed-host-commands) do the same
from mods, keybindings and the command line. `pane.go` moves to the nearest pane
in a direction, and prefers the one used most recently if several touch that
edge. Names given with `pane.rename` come back when the project is reopened.

A terminal shown in a block of its own, outside the editor block, isn't a pane.
It has no grip, and while it has the keyboard, pane commands that don't name a
pane fail instead of changing the pane it came from.

### Floating layout blocks

Add `floating` to a non-editor block directly inside the root row or column.
It takes no space in the split. For example, this block displays a live terminal
with its own keyboard and selection handling.

```json
{
  "type": "block", "id": "shell",
  "content": { "terminal": "active" },
  "floating": { "width": 480, "height": 300, "edge": "right", "offset": 40 }
}
```

Dimensions are logical pixels from 48 to 16384. Omit `edge` to center the
block or choose `left`, `right`, `top` or `bottom`. Offset runs along that
edge. Drag the title to move the block. It snaps within 12 pixels of an edge
and saves its position with the layout. Changing the floating settings or
resetting the layout clears that placement. To make an edge drawer, add
`"peek": 16` inside `floating`. Hovering the exposed strip slides the drawer
open. Leaving slides it back.

### Layout options

Add an `options` object at the root of a layout. While that layout is active,
its options appear in file order in **Settings > Look**:

```json
"options": {
  "compact": { "kind": "switch", "label": "Compact", "default": false,
    "set": { "on": { "files": { "size": { "px": 160 } }, "workspace": { "gap": 0 } } } },
  "detail": { "kind": "choice", "label": "Details", "default": "short",
    "description": "How much the side panel shows.",
    "choices": [
      { "value": "short", "label": "Short" },
      { "value": "full", "label": "Full" }
    ],
    "set": { "full": { "meter": { "hidden": false } } } }
}
```

Option names match `^[a-z_][a-z0-9_]*$`, and `__proto__` is reserved. A switch
has a boolean default and uses `"on"` and `"off"` in `set`. A choice has two to
six distinct values. `set` is optional, and a value with no entry leaves the
layout and its clicks alone.

`set` maps a value to existing node IDs and the fields to replace: `hidden`,
`size`, `min`, `max`, `dividers`, the appearance fields above, and
`content.pane`. Use `null` to clear an optional field. Structure, other content
and themes can't be changed; such a declaration is a layout error. Other unknown
fields of an option are ignored. An option with an unknown `kind` is skipped and
reported, and the rest of the layout loads.

A selected value applies at once and wins over saved clicks. If two options set
the same field, the last one in the file wins. Show, hide, toggle and resize
commands fail with `field_locked` on a size or visibility that an option sets,
and the affected dividers can't be dragged. Choosing a value that leaves the
field alone brings the saved click back.

A value that shows a block whose mod is missing can't be selected. If it was
already chosen, Jeg uses the default or the first available value and returns to
the choice when the mod does. Choices are saved by layout name in `settings.json`,
not in the layout file, and you can edit them there:

```json
"layout_options": { "my-layout": { "compact": true, "detail": "full" } }
```

They survive layout edits, upgrades and **Reset Current Clicks**, even if the
layout stops declaring them. Duplicating a layout copies them to the new name.

Mods with `layouts.read` can call `layoutOptions()` from `jeg` in render to get
the choices, for example `layoutOptions().compact === true`. It reports the
person's choice even during a fallback. `layout()` still returns the tree as written.

[All mod documentation](../mods/index.md)
