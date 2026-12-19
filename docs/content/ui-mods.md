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
layouts are opt-in. The programs provider reserves `programs.json`.

Press **Ctrl+Alt+Shift+Escape** to restore the editor's default bindings
without parsing your custom key files. Jeg moves `keymap.json` and
`keys.json` aside as `*.reset-<time>` backups. The recovery hook also
backs up the active layout and returns to the native workspace.
It leaves personal notes and other layouts alone.

## Contextual shortcuts

Put single GPUI keystrokes in `keys.json`. The example uses `secondary`
(Command on macOS, Ctrl elsewhere). Layout names are file stems. Mod keys
use manifest directory IDs.

```json
{
  "global": {
    "secondary-shift-f8": "app.palette",
    "secondary-shift-f9": "window.set_title My editor",
    "secondary-shift-f10": {"command":"window.set_visible","args":{"visible":true}}
  },
  "layouts": {"review": {"secondary-shift-f8": "app.settings"}},
  "terminal": {
    "secondary-shift-f8": {"passthrough":true},
    "f9": {"sendText":"pwd\r"}
  },
  "mods": {"notes": {"secondary-shift-f8": {
    "mod":"notes", "command":"jump", "args":{"line":12,"select":false}
  }}}
}
```

GPUI resolves the deepest focused context first. A focused mod or terminal
wins over the active layout, which wins over global. At equal depth these
bindings follow native `keymap.json` entries and win ties. Deeper editor or
modal bindings still take priority. Terminal passthrough suppresses a matching
shortcut and leaves the original key to the terminal encoder. Only terminal
bindings accept `sendText` and `passthrough`.

A string passes everything after the first space as one literal string.
Use the object form for typed host arguments. Jeg validates the entire map
before replacing bindings and refreshing menus. Check `keys.json.error` for
rejected edits. The last valid map stays active. An otherwise unbound
shortcut with invalid arguments shows an error when pressed. Plain Escape
remains available to dismiss mod dialogs and overlays.

A target with `mod` queues a message for each visible, approved copy of that
mod in the current workspace and requests a render. Import `nextCommand`
from `jeg` and drain it during render until it returns `null`. Each call
returns the oldest `{command, args}`. Each copy keeps the newest 32 messages
and starts empty on reload. Delivery grants no additional host permissions.

With no file, **Secondary+Shift+F12** opens the command palette outside
terminals. The version-one preset marker `{"defaults":1}` with an optional
empty `global` follows that default in memory. Jeg never rewrites personal
maps. Use `{}` to disable Jeg shortcuts and keep the native bindings.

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

The `pane.*` commands in [Typed host commands](#typed-host-commands) do the same
from mods, keybindings and the command line. `pane.go` moves to the nearest pane
in a direction, and prefers the one used most recently if several touch that
edge. Names given with `pane.rename` come back when the project is reopened.

A terminal shown in a block of its own, outside the editor block, isn't a pane.
It has no grip, and while it has the keyboard, pane commands that don't name a
pane fail instead of changing the pane it came from.

### Theme and fonts

Put these fields on a layout's root. They apply to the whole app while the
layout is active, and win over `settings.json`:

```json
{ "id": "workspace", "type": "row",
  "theme": { "light": "paper", "dark": "ink" },
  "colors": { "accent": "#a7b4c6" },
  "font": "Geist Mono", "font_fallbacks": ["JetBrains Mono"],
  "font_size": 15, "font_weight": 400, "font_weight_bold": 700,
  "ui_font": "Geist", "children": [] }
```

- `theme` is an installed theme's name, or one name for each appearance. A pair
  follows `theme.mode` in `settings.json`: `light`, `dark`, or `system`.
- `colors` overrides colors in every theme the layout shows.
- `font` is for editors and terminals, and `ui_font` for the interface.
  `font_fallbacks` and `ui_font_fallbacks` are tried in order if the font isn't
  installed. If none is, the font from `settings.json` stays.
- `font_weight_bold` is the weight of bold terminal text.

The theme picker and the light/dark toggle win over the layout. If the layout
sets a theme, a pick is remembered for that layout until you edit its `theme`
or reset it. Otherwise the pick goes to `settings.json`. Zoom applies on top of
the layout's `font_size`.

Every theme has the same short color names:

| Names | Used for |
| --- | --- |
| `background`, `canvas`, `chrome` | Editors and terminals, the area behind them, side panels and bars |
| `surface`, `popover`, `raised`, `hover`, `selected`, `selection` | Other fills |
| `border`, `input` | Lines |
| `foreground`, `muted`, `dim`, `accent`, `accent_foreground` | Text |
| `solid`, `solid_foreground` | A primary button |
| `working`, `blocked`, `done`, `idle`, `unknown` | Agent status |
| `ansi0` to `ansi15` | Terminal colors |

Native theme names such as `panel.background` work too. Overrides of `input`,
`accent_foreground`, the button colors, and the status colors reach only layout
fields and mods, because the editor has no matching color.

To add a theme, save `themes/<name>.json` in the config directory:

```json
{ "background": "#101020", "foreground": "#e0e0f0", "selection": "#334466",
  "cursor": "#ffcc66",
  "ansi": ["#1c1c2c", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd", "#56b6c2", "#abb2bf",
           "#5c6370", "#e88388", "#a9d08e", "#ecd08f", "#7fbff5", "#d19ae6", "#74c7d1", "#ffffff"],
  "colors": { "accent": "#ffcc66" } }
```

`cursor` and `colors` are optional. Panel colors are derived from the background
and foreground. Themes in Zed's own format also work.

Put `.ttf` and `.otf` files in `fonts/`, or in an approved mod's `fonts/`
folder. They load at startup and when the layout's look changes.

### Window

These fields also go on the root, except `window_drag`:

- `"titlebar": "none"` hides the title bar. It stays if no visible node has
  `window_drag`, because the window couldn't be moved. `"native"` shows the
  title bar even if `settings.json` hides it.
- `"window_drag": true` on any node lets you drag it to move the window and
  double-click it to maximize. A control in a mod opts out with
  `.on_mouse_down("left", (_e, cx) => cx.stop_propagation())`.
- `"traffic_lights": [12, 14]` places the macOS window buttons while the title
  bar is hidden. Leave room for them.
- `"window_blur": true` blurs what is behind the window on macOS, Windows, and
  Wayland compositors that support it. Give `background`, `canvas`, or `chrome`
  an alpha to see it. On X11, those colors become opaque instead.

On Windows and Linux, show the system's window buttons with a block:

```json
{ "id": "buttons", "type": "block", "window_drag": true,
  "size": { "px": 34 }, "content": { "slot": "window_controls" } }
```

The block is empty where the system draws the buttons itself.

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

### Popups, dialogs and windows

Use `commands.call` from a click or job to get the instance ID. Keep the ID
for a later close in the same workspace. Both commands need
`workspace.open_view`. Only the owning mod can close the instance.

```js
const result = await commands.call("overlay.open", {
  options: { kind: "popup", anchor: [120, 80] },
  props: { start: 10 }
});
if (result.ok) {
  const id = result.value.id;
  // To close this specific copy later, call commands.call("overlay.close", { id }).
}
```

Popup anchors use logical pixels from the viewport's top left. The card stays
inside the viewport. Use `{ kind: "dialog", frameless: true }` to draw your own
dialog contents without a host title bar. Dialogs block clicks behind them.
Escape dismisses the focused popup or dialog and restores focus.

Use `{ kind: "window" }` for simultaneous nonmodal cards. Press a card to raise
it and drag its title to move it. Windows close on layout changes. In a named
layout, add a unique `key` (up to 96 bytes) to remember placement. Add
`reopen: true` to reopen on returning to that layout or restarting with it
active. Explicit close cancels reopening and keeps placement. Reopening
requires an approved mod with the grant and starts a fresh instance with null
props. Keep durable data in mod state. A live key cannot be opened twice.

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

### Native motion

Use one animation per element. Nest elements to combine effects.

```js
import { div, icon, h_flex } from "gpui-kit";

h_flex().gap(8)
  .child(icon("rotate_cw").spin(2))
  .child(div().textFrames(["Saving.", "Saving..", "Saving..."], 300))
  .child(div().h(4).bg("#5b8def").loop("w", 8, 64, 1200))
  .transition("opacity", 0, 1, 200);
```

`textFrames` appends the current string after the other children. Supply 2–128
strings of at most 4096 UTF-8 bytes each. The interval is per frame. `spin`
takes 1–60 whole **seconds** per turn and defaults to one second. All other
timings take 16–60000 whole **milliseconds**.

`loop` makes a round trip in the specified time. `transition` runs once on
mount and restarts when its range, property or duration changes. Both accept
`opacity` (0–1), `w` and `h` (0–10000 logical pixels), or `left`, `right`,
`top` and `bottom` (−10000 to 10000 logical pixels). Geometry participates
in layout so the clickable area follows the element.

GPUI advances the cached tree without calling JavaScript on each frame.
Hidden or closed views stop animating. Reload creates a new timeline.
With reduced motion, icons stay still, text and loops show their first
value, and transitions show their final value.

### Styling and drawing

Elements take GPUI-like setters for size, flex alignment, position, padding,
borders, color and text. Lengths are logical pixels; sizes and positions also
accept a share of the parent, such as `"50%"`. Colors are `#rrggbb` or
`#rrggbbaa`. `icon(name)` shows an editor icon, and `.tooltip(text)` works on
any element with an `.id(...)`.

`canvas(width, height)` draws many shapes as one element. Its coordinates
stretch to fill the element, while strokes and dots keep their pixel size:

```js
import { canvas } from "gpui-kit";

canvas(100, 100).w("100%").h(120)
  .area([0, 100, 0, 60, 50, 20, 100, 40, 100, 100], "#5b8def80")
  .line([0, 60, 50, 20, 100, 40], "#ffffff", { width: 1.5 })
  .dot(100, 40, 4, "#ffffff")
```

Define `onKey({ key }, cx)` on the view class to handle unmodified keys while
the view has focus. Tab, Enter and Space always operate buttons. `cx.now` is
the current time in milliseconds. A tab or split can close itself with
`run("view.close")`, which needs no grant.

One render can describe up to 2,048 elements and 256 KiB of output.

### Elements and scrolling

Use `h_flex().children([a, b]).when(selected, el => el.bg("#334455"))` to
build a row. Give interactive elements stable IDs. Use `.focusable()` for
keyboard focus and `.hover_bg()`, `.active_bg()` and `.focus_bg()` for state
colors. `asset(width, height, pixels)` draws up to 64 × 64 row-major hex
colors. It accepts no paths or URLs. The render output limit still applies.

Register `.on(name, (event, cx) => …)` for left-button `mouse_down` and
`mouse_up`, `mouse_move`, `hover` (inside), `key_down` and `key_up` (key),
same-view `drop`, `wheel` (deltaX and deltaY), `pinch` (fractional delta),
and `size` (width and height). Positions are window-relative logical pixels.
A view can register 512 callbacks per render. The host drops excess element
events above 240 per second. Pass a second callback to `.onDrag(move, end)`
to receive `drag_end` on release anywhere in the window or `drag_cancel`
on Escape or window deactivation. Title bars use the view's `onDragEnd`.

Keep a scroll handle on the view. Use `.track_scroll(handle)` on a sized
container or pass it to a fixed-height virtual list.

```js
import { View, ScrollHandle, uniform_list, div } from "gpui-kit";

export default class Rows extends View {
  rows = new ScrollHandle("results");
  render() {
    return uniform_list(this.rows, 10000, 24, 240, i => div().child("Row " + i));
  }
}
```

Only intersecting rows run. `virtual_list` is an alias for `uniform_list`.
Each list accepts up to 100,000 rows, 8 million logical pixels of content
and a positive viewport spanning at most 255 row heights. Use up to 64
distinct scroll IDs per view. `handle.metrics()` gives the last render's
positive offsets x and y, maxX, maxY, width and height, initially zero.
Call `handle.scrollTo(x, y)` or `handle.scrollToItem(index)` and then
`cx.notify()` to apply a request on the next render. Indices start at zero.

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
| `workspace.open_view` | `run("pane.split", { direction, mod, props })`, `run("tab.open", { mod, props })`, `run("modal.open", { mod, props })`, and `run("overlay.open", { mod, props })` open another instance of the **same mod**. The `mod` field is optional, but `pane.split` needs `mod` or `props`; with neither, it opens a terminal. |
| `terminal.open` | `run("pane.split", { direction, argv })` opens a terminal beside a pane. `argv` is a program and its exact arguments, without a shell; leave it out to start your usual shell. This lets a mod run programs as you. |
| `notifications.show` | `run("notification.show", { message })` shows a short, mod-attributed toast. |
| `state.shared` | `shared(key)`, `setShared(key, value)`, and `removeShared(key)` access profile-wide JSON state. |
| `app.control` | `app.help`, `app.palette`, and `app.settings` open the editor's native surfaces. |
| `window.control` | `window.minimize`, `window.maximize`, `window.close`, `window.restart`, `window.set_title`, `window.set_visible`. |
| `focus.control` | `pane.focus` focuses an editor pane, or a terminal with `{ terminal }`. `pane.go` with `{ direction }` moves to the nearest pane. |
| `panes.control` | `pane.close`, `pane.zoom`, `pane.swap` with `{ direction }` or `{ target }`, `pane.rename` with `{ name }`, and `pane.resize` with `{ direction, px }`. Closing asks about unsaved changes. |
| `panes.read` | `panes()` lists each pane's ID, terminal, title, name, folder, branch, focus, zoom and scroll state. `agent` is always null for now. |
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
copy defaults to its own pane, and so does a pane header. The UI Mods dock,
modal and overlay use the last active center pane. A layout slot must name the
pane explicitly. Pane commands from keys, the palette and the command line
require actual focus in a center pane if they don't name one. `pane` and
`paneId` mean the same.

With `"focusable": true` in its `mod.json`, a mod shown by a layout block can get
the keyboard from `pane.go`. It receives keys in `onKey`, and can leave with
`run("pane.go", { direction })`.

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

Context menus, link handlers,
JavaScript frame callbacks, and batched canvas rendering are not part of this initial API.

## Native controls

Create a handle once per view. Each call to `render()` places its native widget
in the current tree. Keeping the handle mounted preserves focus, undo history,
and selection while you change wrapping or automatic indentation.

```js
import { View, v_flex, button, checkbox, editor, markdown } from "gpui-kit";

export default class Notes extends View {
  init(props) {
    this.wrap = true;
    this.field = editor(props.text ?? "", { language: "Rust" });
    this.preview = markdown("**café**", {
      highlights: [{ start: 2, end: 7 }],
      onSelectionChange: (range, cx) => {
        this.range = range;
        cx.notify();
      },
    });
  }
  render() {
    return v_flex()
      .child(button("edit", "Edit", (_, cx) => this.field.focus(cx)))
      .child(button("done", "Done", (_, cx) => this.field.blur(cx)))
      .child(checkbox("wrap", this.wrap, (checked, cx) => {
        this.wrap = checked;
        cx.notify();
      }))
      .child(this.field.render({ wrap: this.wrap, autoIndent: true }).h(240))
      .child(this.preview.render())
      .child(this.range ? JSON.stringify(this.range) : "Select Markdown text");
  }
}
```

- `button` has no default background. `toggle` and `checkbox` take the current
  boolean and report the next value. Store it and call `cx.notify()` to rerender.
- Use `input` for one line and `textarea` for several. Read `handle.value`
  or supply `onChange(value, cx)`. Call `blur(cx)` to return focus to the
  containing mod surface. Remove a handle from the tree when calling
  `release(cx)`. Further calls throw. Unmounting drops native state.
- `code(text, options)` is read-only. Choose `editor` explicitly for editing.
  Both accept a language name or extension, default to line numbers, and
  support `lineNumbers`, `folded`, `wrap` and `autoIndent`. These are local
  buffers. Passing a path displays the path itself. Supply file content via
  props to display it. The widgets never open or save files.
- `markdown` keeps HTML literal by default. Set `parseHtml: true` to use
  native Markdown HTML support. Links are inert. Highlights are sorted,
  non-overlapping ranges (up to 1,024). Both highlights and `selection`
  use half-open UTF-8 byte offsets in the source including markup. A cleared
  Markdown selection reports `null`. JavaScript string indices count UTF-16
  units, so they differ for text such as `é`.
- Mount each handle at most once, with up to 32 per view. Text counts toward
  the existing 256 KiB serialized tree limit.
