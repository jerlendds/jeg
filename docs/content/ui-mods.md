---
title: Native UI mods
tagline: JavaScript in. GPUI out.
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

Use **Reload Mods** to force a rescan. Jeg waits for approval before loading
a mod that requests new permissions. During review, existing copies keep their
old code and grants as long as the manifest and grants file still allow all
their previous permissions. An unused grant provides no access.

### Reference manifests

The directory ID supplies the display name when `name` is omitted. For example,
a mod installed in `mods/photos` can use this manifest.

```json
{
  "place": "left",
  "size": 320,
  "focusable": true,
  "palette": [
    {"title": "Photos", "command": "mod.open", "args": {"name": "photos"}}
  ],
  "link_handlers": [{"kind": "file", "pattern": "(?i)\\.png$"}]
}
```

- Choose either `commands` or `palette`, and either `links` or `link_handlers`.
  Even empty arrays count. Unknown manifest fields fail validation.
- A nonempty `link_handlers` list requests `terminal.links`. Approve it
  explicitly in `ui-mod-permissions.json`. Legacy `links` also requires
  listing that permission in the manifest. Rules without an `action` use
  the mod's `link.js`.
- The UI Mods button opens the shared panel on the right by default.
  `left` and `bottom` move it to that dock. The default size is 320 pixels,
  subject to saved sizes. Jeg has no top dock, so `top` and `none` open an
  overlay on explicit selection. Discovery never auto-opens a mod. Existing
  layout placements and explicit command surfaces take precedence. Layout
  copies opt into keyboard navigation with `focusable`, off by default.
- In the palette, `mod.open` with just this mod's name opens an overlay.
  `tab.new` with just this mod's ID in `mod` opens a tab. Other host calls
  use the mod's own permissions. A command such as `photos.refresh` without
  arguments delivers `refresh` to shown copies in the current workspace.
  Repeated targets use the first title. Group and search words appear in the
  searchable label.
- With `files.read`, `files.asset("mods/photos/icon.svg")`, `./icon.svg` and
  `icon.svg` resolve to the same local text asset. Cross-mod paths, symlinks
  and parent traversal are rejected.

## Local reference and recovery

On startup Jeg generates `AGENTS.md` and `jeg-ui-mods.d.ts` in the config
directory. If a destination is user-owned, Jeg writes the generated copy
under `generated/` instead. It never writes `AGENTS.local.md`.

Jeg also watches the native `settings.json` and `keymap.json`; invalid edits
leave the last good configuration active. The reload layer monitors and
validates `layouts/*.json`, `keys.json`, and `programs.json`. Named
layouts are opt-in.

Press **Ctrl+Alt+Shift+Escape** to restore the editor's default bindings
without parsing your custom key files. Jeg moves `keymap.json` and
`keys.json` aside as `*.reset-<time>` backups. The recovery hook also
backs up the active layout and returns to the native workspace.
It leaves personal notes and other layouts alone.

## Program identity and launchers

Save `programs.json` in the Jeg config directory to change terminal labels,
icons and launchers live. Deleting the file restores the defaults. A JSON or
validation error leaves the last valid catalog active and writes
`programs.json.error`.

```json
{
  "programs": {
    "lazygit": { "name": "Git", "tile": "#f05032" },
    "review": {
      "name": "Review 工具", "icon": "🪶", "tint": false,
      "color": "#ffffff", "tile": "#334155",
      "match": ["review-dev"], "run": ["review", "--interactive"]
    }
  },
  "shells": ["xonsh"],
  "interpreters": ["pipx"]
}
```

With `panes.read`, use `pane.program` for a terminal or `pane.agent.program`
for its reported agent. Agent lists and alert views can use the same program
object. Render `programIcon(program)` from `gpui-kit` beside `program.name`.
Use an editor icon name such as `terminal` or a Unicode glyph. An agent report
wins over a local foreground process, then the stored task command. Remote
terminals use reports and task metadata. Explicit keys beat aliases except
for the generic `agent` match used by Cursor.

With `features.read`, read `features.programs.knownAgents` for the current
project. Each entry has an ID, program, run arguments and nullable `installed`.
Keep secrets out of `run` because readers can see those arguments. With
`terminal.open`, invoke `programs.check` to check availability and subscribe
to `features` for the result. A successful check lasts up to one minute.
A failed check leaves availability unknown and can be retried immediately.
Catalog changes invalidate checks.

Use `pane.split` with `{ "launcher": "review" }` to launch by ID with
`terminal.open`. Each entry with a nonempty `run` array is a separate
launcher. Use an executable or a supported shell function, without aliases.
Checks and launches use the project’s Unix shell, interactive on Linux and
interactive login on macOS and remote hosts. Unknown shells fall back to
`/bin/sh`. After the program exits, the terminal opens an interactive shell.
Codex uses `--no-daemon` to keep sessions separate.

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

The guide spellings `"layout:review": {...}` and `"mod:notes": {...}` work
alongside the nested maps. Jeg merges each section by keystroke. The prefixed
entry wins a duplicate regardless of file order. Inside `mod:notes`,
`"notes.jump"` queues the command `jump`. In `terminal`, `"send:pwd\r"` sends
text and `"terminal"` passes the key through.

GPUI resolves the deepest focused context first. A focused mod or terminal
wins over the active layout, which wins over global. At equal depth these
bindings follow native `keymap.json` entries and win ties. Deeper editor or
modal bindings still take priority. Terminal passthrough suppresses a matching
shortcut and leaves the original key to the terminal encoder. Only terminal
bindings accept `sendText` and `passthrough`.

Separate a command from its first argument with a colon or space.
For example, `pane.split:right` sets the direction, and `space.select:1`,
`tab.select:1` and `agent.select:1` pass numeric indexes. Other arguments
remain literal strings, including braces, spaces and subsequent colons.
Use the object form for typed host arguments. Jeg validates the entire map
before replacing bindings and refreshing menus. Check `keys.json.error` for
rejected edits. The last valid map stays active. An otherwise unbound
shortcut with invalid arguments shows an error when pressed. Plain Escape
remains available to dismiss mod dialogs and overlays.

A target with `mod` queues a message for each visible, approved copy of that
mod in the current workspace and requests a render. Import `nextCommand`
from `jeg` and drain it during render until it returns `null`. Each call
returns the oldest `{command, args}`. Each copy keeps the newest 32 messages
and starts empty on reload. A spawned task can also await messages from
this same queue. A waiting task receives the next message before render.
Delivery grants no additional host permissions.

With no file, **Secondary+Shift+F12** opens the command palette outside
terminals. The version-one preset marker `{"defaults":1}` with an optional
empty `global` follows that default in memory. Jeg never rewrites personal
maps. Use `{}` to disable Jeg shortcuts and keep the native bindings.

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

The `pane.*` commands in [Typed host commands](#typed-host-commands) do the same
from mods, keybindings and the command line. `pane.go` moves to the nearest pane
in a direction, and prefers the one used most recently if several touch that
edge. Names given with `pane.rename` come back when the project is reopened.

A terminal shown in a block of its own, outside the editor block, isn't a pane.
It has no grip, and while it has the keyboard, pane commands that don't name a
pane fail instead of changing the pane it came from.

### Personal settings

Use Jeg’s configuration directory for these files. The guide names below
describe the equivalent controls. Only `layouts` is also read as a settings
alias. Existing personal files stay in place.

| Guide | Where to configure it in Jeg |
| --- | --- |
| `layouts.<name>.<option>` | Settings → Look writes `layout_options.<name>.<option>`. Each native value wins over its guide counterpart. An omitted choice falls back to the guide value, then the declared default. |
| `font`, `font_size`, `font_weight` | Use `buffer_font_family`, `buffer_font_size`, `buffer_font_weight` for editors and `terminal.font_family`, `terminal.font_size`, `terminal.font_weight` for terminals. `font_weight_bold` is layout-only. |
| `ui_font`, `zoom` | Set `ui_font_family` and `ui_font_size`. The three `app.zoom_*` actions adjust UI font size. Whole-app scaling of layout pixels is unsupported. |
| `theme`, `appearance`, `colors` | Use a native `theme` name or an object with `light`, `dark` and `mode` (`system`, `light` or `dark`). Set `theme_overrides` by theme name using native color keys. |
| `terminal_line_height`, `terminal_scroll_speed`, `font_ligatures` | Use `terminal.line_height`, `terminal.scroll_multiplier` and `terminal.font_features.liga`. Guide `terminal_cell_width` and `terminal_rtl` are unsupported. |
| `sounds` and alerts | Mod events use opt-in `done`, `blocked`, `system`, `attention` and `badge` switches in `alerts.json`. Custom sound paths are unsupported. Native agents use `agent.play_sound_when_agent_done` and `agent.notify_when_agent_waiting`. |
| `updates` | For automatic updates set `auto_update` to true and `jeg_notify_only` to false. For notify mode set both to true. For manual checks set `auto_update` to false. Editor updates use Jeg releases or `JEG_UPDATE_FEED`. |
| `worktrees.directory`, `core`, `wsl` | Use `git.worktree_directory` for worktrees. The guide’s core and WSL selectors are unsupported. |

Fresh settings omit telemetry. Jeg disables metrics and diagnostic uploads
even when an imported file requests them.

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
  `.on_mouse_down("left", () => {}).stop_propagation()`.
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

### Files, Changes and worktrees

This layout places native panels beside the editor and reserves space for a
read-only preview. It reuses the workspace’s project, selection and Git store.

```json
{
  "title": "Repository review",
  "root": {
    "id": "review",
    "type": "row",
    "dividers": true,
    "children": [
      { "id": "files", "type": "block", "panel_mode": "compact",
        "content": { "panel": "ProjectPanel" }, "size": { "px": 240 } },
      { "id": "editor", "type": "block", "content": { "tab": "active" } },
      { "id": "git", "type": "column", "size": { "px": 360 }, "children": [
        { "id": "changes", "type": "block", "panel_mode": "bare",
          "content": { "panel": "GitPanel" } },
        { "id": "review-tools", "type": "block", "content": { "slot": "worktrees" } }
      ] }
    ]
  }
}
```

Use `panel_mode` on Files or Changes blocks. `normal` keeps the stock controls.
`compact` reduces tree indentation and hides the Git tabs and commit footer.
`bare` also omits sticky folder headers, indent guides and the Changes header.
For panel visibility controlled by the current space, replace the two panel
selectors with `{"slot":"space-files"}` and `{"slot":"space-changes"}` and
set `optional: true` on each block. A panel can occupy one visible block at a time.

Expand folders in Files as usual. After ten seconds without a native scan,
visible blocks check expanded local directories for added or removed names
and ask the local Git store to refresh status. Remote roots use the native
project transport. Hidden blocks stop scheduling checks.

**Preview** snapshots the selected file, including unsaved buffer text.
**Diff** shows the active repository’s tracked changes against HEAD. Both
snapshots are read-only and limited to 4 MiB. Click again to refresh.
The header shows the current branch, tracking counts when available and
whether the repository has changes.

**Worktrees** opens the native picker. Choose an existing checkout or type
a name such as `feature/search`. The default `git.worktree_directory` is
`../worktrees`. A repository named `app` places that checkout under
`../worktrees/app/feature/search/app` on the repository’s machine.
**New worktree + terminal** creates a generated-name checkout from the current
branch and starts a shell there after creation succeeds. **Terminal** opens a
session in the current workspace. Removing a checkout requires confirmation.
If Git refuses a dirty removal, cancel to keep the changes. Force deletion
requires explicit confirmation, including when using the modifier shortcut.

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
[TypeScript declarations](../../overlay/crates/zed/src/mods/api/jeg-ui-mods.d.ts)
for the API surface. Import helpers with static relative specifiers such as
`./lib/counter.js`. Specifiers must stay inside the mod directory and cannot
pass through symlinks. The import graph is capped at 32 local modules,
128 import resolutions, 128 KiB per file, and 512 KiB total. Each copy
evaluates the same source snapshot in a separate VM; module variables are
not shared between copies. Dynamic imports, top-level await, Node modules,
and bytecode are not supported.

Manifest commands support `dock` (inside the shared UI Mods panel), `tab`,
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
the current time in milliseconds. A modal, tab or split can close itself with
`run("view.close")`, which needs no grant.

Each live view owns a QuickJS VM on its own background thread in the editor
process. While a render is running, the window keeps displaying the last
validated tree. Events run in order, and clicks use the handlers for the tree
you saw. Multiple requests to redraw during one turn become a single redraw.
A worker call has a 100 ms deadline. One render can describe up to 2,048
elements and 256 KiB of output.

### Reusing unchanged sections

Import `memo` from `gpui-kit` to skip rebuilding a section whose inputs are
unchanged. For example, keep a revision counter on the view and increment
it whenever the summary or its theme changes.

```js
return div()
  .child(memo("summary", this.revision, () => this.buildSummary()))
  .child(this.buildStatus(cx.now));
```

Use a unique string key per view and render. Jeg compares revisions with
`Object.is` and forgets keys absent from a render. Treat a cached element as
immutable. Include all inputs in the revision, including values captured by
handlers. Read subscribed host state outside the builder so the view continues
to receive invalidations. The worker still validates the entire output.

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

Only intersecting rows run. Both list functions accept an optional final
revision after the row builder. For example, pass
`uniform_list(this.rows, count, 24, 240, i => this.row(i), this.revision)`.
When the revision stays the same, only rows entering the viewport call the
builder. Change it when content, ordering, or captured values change. Omit
the revision to rebuild every visible row on each render.

For a changing history, pass options after the revision. Use `undefined`
for the shared revision if each item has its own revision.

```js
return uniform_list(this.rows, history.length, 80, 400,
  i => this.renderUsage(history[i]), undefined, {
    axis: "x",
    overscan: 2,
    key: i => String(history[i].id),
    itemRevision: i => history[i].revision,
  }).h(48);
```

Here the item width is 80 and the viewport width is 400 logical pixels.
The default axis is `"y"`. Overscan defaults to zero and adds up to the
specified number of items on each side, with a total limit of 256 items.
Keys default to indices. Supply unique nonempty strings up to 252 UTF-16
code units to reuse items across reordering. Either revision changing
rebuilds the item. Include any captured callback state, including the
index if used, in the revisions. Items leaving the range are evicted.
The same options work with `virtual_list`. On the horizontal axis,
`RowHeights` holds item widths.

`virtual_list` accepts the same arguments as
`uniform_list` or a variable-height index. Import `RowHeights` from
`gpui-kit` and store `new RowHeights([24, 48, 32])` on the view as
`this.heights`. Call `virtual_list(this.rows, this.heights, 60, i => String(i))`.
Rebuild the index when heights change. Each height must be 1–10,000 logical
pixels. A variable-height viewport may intersect at most 256 rows.
Each list accepts up to 100,000 rows, 8 million logical pixels of content
and a positive viewport up to 10,000 logical pixels tall. Fixed-height
viewports may span at most 255 row heights. Use up to 64
distinct scroll IDs per view. `handle.metrics()` gives the last render's
positive offsets x and y, maxX, maxY, width and height, initially zero.
Call `handle.scrollTo(x, y)` or `handle.scrollToItem(index)` and then
`cx.notify()` to apply a request on the next render. Indices start at zero.

#### Control method matrix

| Guide operation | Jeg API and behavior |
| --- | --- |
| Nested gestures | Use `.on_mouse_down(button, handler)` and `.on_mouse_up(button, handler)` with left, middle, right, back or forward. Chain `.stop_propagation()` on the child to consume its handled events before worker dispatch. |
| Observe a drag | `.on_window_mouse_move(handler)` and `.on_window_mouse_up(button, handler)` observe capture without consuming events. Read `local_position` and the move's `pressed_button`. |
| Other listeners | `.on_hover` receives a boolean and context. `.on_key_down`, `.on_key_up`, `.on_mouse_move`, `.on_scroll_wheel`, `.on_pinch`, `.on_drop` and `.on_size_change` receive an event and context. |
| Keyboard focus | Save `cx.focus_handle()` in init, attach with `.track_focus(handle)` and call `handle.focus()` outside render. Each request applies once while mounted. |
| Scroll position | `ScrollHandle.new()` is available from either kit. Use `scroll_to(x, y)` or `scroll_to_item(index)`, then notify. Read `offset()`, `content_size()` and `viewport_size()` from the last layout. Up to 64 handles including hidden ones are retained. |
| Terminal drop | `.id("file").drag_paths([absolutePath], { on: machine })` accepts up to 16 paths totaling 4096 bytes. Omit the machine for local files. A remote project ID such as `remote-17` must match the target. Local-to-remote copies require confirmation. |
| Text fields | Keep `input`, `textarea` or `editor` state and call `render()` each frame. Selections and Markdown highlights use JavaScript string indices. |
| Approved images | In a click or job, await `image("logo.png")` or `svg("icon.svg")` from `gpui-kit`, retain the element and notify. Requires `files.read` for the mod's own files. PNGs are limited to 32 × 32 and 64 KiB. Self-contained SVGs up to 4096 bytes rasterize in color at 32 × 32. Failures return a diagnostic element. |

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
Each ordinary job gets a fresh context, which expires when that callback returns,
even if it returns a promise. Do not hold it across `await`; put work that
needs a host context in a job callback. There are no global timers.
Submit host commands during the synchronous part of a click or a job. The corresponding grant is still required.

For a loop that survives an `await`, start a task from init, an event or a
job. Its callback starts after the current callback returns. Only the task
context stays valid across awaits.

```js
init(_props, cx) {
  this.listener = cx.spawn(async task => {
    for (;;) {
      const { command, args } = await task.nextCommand();
      this.last = { command, args };
      task.notify();
    }
  });
}
```

Each copy supports eight spawned tasks. Each task can have one pending
command wait. Waiters run in registration order without polling.
`await task.sleep(ms)` uses the same timer limits and job slots as `cx.after`.
Timers continue while hidden. Hidden copies receive no new key commands.
Completion, `cx.cancel(id)`, reload and close remove the task’s waiter and
timers. Pending task waits stay suspended and late notifications do nothing.
Cancellation cannot interrupt unrelated promises, so check `task.cancelled`
after awaiting one before changing state. Checks skip spawned callbacks and
return zero from `cx.spawn`.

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
| `notifications.show` | Show attributed [alerts](#alerts-and-feedback) and acknowledge events. |
| `feedback.open` | Open an empty local feedback draft. |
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

### Alerts and feedback

With `notifications.show`, call `run("notification.show", { message: "Saved" })`
from a click or job. For a structured toast, provide a title, body or both.
The only registered button is **Open diagnostics**. It also requires
`diagnostics.open`, which Jeg checks again on click.

```js
run("notification.show", {
  title: "Build blocked",
  body: "Fix the errors to continue.",
  icon: "warning",
  level: "error",
  timeoutMs: 8000,
  event: "blocked",
  eventId: "build-42-blocked",
  action: "diagnostics.open"
});
```

Titles allow 120 UTF-8 bytes and bodies 512. Levels are `info`, `warning`
and `error`. Icons are `check`, `bell` and `warning`. The timeout is
1–30 seconds in milliseconds and defaults to 5000. Each mod has one
toast per workspace. Give each `done` or `blocked` event a distinct ID
(up to 96 bytes). Jeg remembers the last 128 IDs per mod and workspace.
Call `run("notification.show", { eventId: "build-42-blocked", acknowledged: true })`
to clear that event. Replaying an acknowledged ID stays quiet.

To opt in, save `alerts.json` beside `ui-mod-permissions.json`. For example,
this plays both sounds and uses the single-line renderer in the `review`
layout. Other layouts use a title above the body.

```json
{
  "done": true,
  "blocked": true,
  "system": false,
  "attention": false,
  "badge": false,
  "compactLayouts": ["review"]
}
```

All switches default to off. Missing or invalid preferences use the native
toast alone. Only background events can play a sound, request window
attention, show a status bar count and macOS Dock badge, or copy the toast
text to an OS notification. OS delivery is best effort. The in-app toast
remains available even when the OS suppresses notifications. Focusing
the window clears its badges and requests OS notification removal.

With `feedback.open`, `run("feedback.open")` opens a blank local editor.
Choose, paste or drop up to three PNG screenshots (5 MiB each, at most
8192 pixels per side and 12 megapixels). Review previews and remove any
sensitive images. Copy the draft text or individual screenshots manually
to share them. The mod receives no draft or image data. Jeg collects no
terminal output and sends nothing from this composer.

`await commands.call("privacy.status")` needs no additional grant. Its
success value always has `usageMetrics: false` and `diagnosticUploads: false`.
These settings cannot be enabled through mods.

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
mod must already be approved. There is no arbitrary editor action bridge.

### Guide command availability

Run the editor binary with `--jeg-schemas` to inspect the public registry
without opening a window. Pass a command name to inspect its arguments.
Inside a mod, use `commands()` to see the subset allowed by its grants.

| Command | Availability and behavior |
| --- | --- |
| `space.*`, `tab.*` | Use the local session model and the same `sessions.control` grant as `session.change`. Select by string ID or zero-based index. Tab operations use the active space. Relative moves wrap. Settle and unsettle apply to the current tab. |
| `space.new`, `tab.new` | Capture the workspace with optional boolean `focus`. A mod tab takes `mod` and optional `props` and also needs `workspace.open_view`. Use `terminal.open` for a program or folder. |
| `terminal.send_key` | Supply one keystroke in `keys`. Uses the same input grant and attached view as `terminal.key`. |
| `terminal.pin`, `terminal.keep`, `terminal.peek` | Linux service only. Pass an agent address in `terminal`. These share the grants and handlers of the corresponding `agent.*` commands. |
| `terminal.kill`, `terminal.park` | Linux users only. The address must resolve in this workspace. Service requests run asynchronously. |
| `terminal.paste_image`, clipboard paste | Users only. Native image paste depends on terminal and platform support. Mods with `terminal.input` must supply both `text` and `terminal` to `terminal.paste`. |
| `app.settings` | Omit `section` for the native Open Settings shortcut. Use `look` for theme, `machines` for Open Remote, `alerts` for terminal bell, `updates` for auto-update, or `privacy` for diagnostics. macOS also accepts `keyboard` for the base keymap. |
| `app.quit`, `app.hide`, `app.hide_others`, `app.show_all` | macOS only. |
| `app.check_updates`, `app.download_update`, `app.update` | Use Jeg’s updater. Download needs an available version and update needs a staged release. `app.restart` shares `window.restart` and requires no staged release. |
| `app.reset` | Users only. Backs up and resets keys and the active layout using the recovery shortcut’s handler. |
| `mod.clone` | Users only. Copies a local mod to `as` or `<name>-copy`. Existing files and grants cannot be reused. Review the new copy separately. |
| `mod.open` | Opens the first declared contribution. Mods may only open themselves. |
| `overlay.close` | Mods only. Omit `id` from an overlay to close that copy. Explicit IDs must belong to the calling mod. |

Two guide actions have no host command. The current terminal backend lacks a
per-terminal right-click policy for `terminal.right_click`. The editor updater
cannot independently replace the running service for `app.update_core`.

### CLI control and offline checks

Run `jeg --skill` for editor examples and `ja --skill` for Linux terminals.
The Linux aliases invoke the installed `jeg` on PATH.

| Editor command | Linux alias |
| --- | --- |
| `jeg commands [ID]` | `ja commands [ID]` |
| `jeg mod check DIR` | `ja check DIR` |
| `jeg app do ID [JSON]` | `ja do ID [JSON]` |
| `jeg app status` | `ja status` |
| `jeg screenshot FILE.png` | `ja shot FILE.png` |

Use an OpenSSH alias for a Linux host. Login can provision missing binaries
from the local installation and pins the machine and user IDs under
`JEG_CORE_HOME`. The CLI lists local and successfully enrolled hosts.
Subsequent commands require noninteractive SSH authentication.

```sh
ja machine login vps
ja machine ls
ja run --on vps --cwd /tmp -- sleep 30
ja exec --on vps uname -s
```

Remote run prints a qualified address such as `vps/t7`. Exec passes literal
arguments and preserves stdout, stderr and exit status. To inspect that
terminal, run `ja exec --on vps .local/share/jeg/core/ja read t7`.

```sh
jeg commands
jeg commands host.snapshot
jeg mod check ./mods/my-panel
jeg app list --profile /absolute/path/to/data
jeg app status --profile /absolute/path/to/data --window 1
jeg app do host.snapshot '{"topic":"focus"}' --window 1
jeg screenshot ./panel.png --window 1
```

Use `commands` for the user command registry, including argument schemas
and result types. Pass an ID to see one entry. Both schema lookup and
`mod check` run the matching editor executable before profile startup.
Checking a directory explicitly evaluates its modules in QuickJS. Use
trusted code. The checker reads the manifest, probes any required
`handleLink` export without calling it, and validates the initial render
with null props, empty state and no live workspace. It discards staged
writes and skips jobs and host actions. See `value.deferred` for untested
behavior. This command grants no permissions and ignores profile selectors.

For a running editor, pass the same data directory used with
`--user-data-dir` as `--profile`. Use the window IDs from `app list` within
that profile. Omit `--window` only for a single workspace. Status includes
focus, layout, overlays and configuration errors. `app do` uses the same
user command permissions as `--host-command`. Use `jeg -- app status` to
open files whose names would otherwise form a command.

Screenshots require a new output file and a visible window. The response
contains an absolute PNG path and pixel dimensions. Linux uses XComposite to read the selected
window's backing pixmap after a fresh frame. Native Wayland readback
is unavailable. macOS and Windows use GPUI window rendering. A failed
readback returns an error without falling back to a desktop capture.

```sh
jeg terminal list --machine local
jeg terminal run --cwd . -- /bin/cat
jeg terminal send local:t1 'hello'
jeg terminal read local:t1 --cursor 0
jeg terminal label local:t1 task=example
jeg terminal kill local:t1
jeg terminal wait local:t1 --timeout 10
```

Terminal commands use the separate Linux `jegd` service selected by
`JEG_CORE_HOME`. Replace `t1` with the returned address. A bare address
uses `local`. Unconnected machines fail without local fallback. Send writes
literal bytes without adding a newline. Read returns a byte array and a
next cursor. Wait reports the final status, with a timeout in seconds.
JSON results use `ok` and either `value` or `error`. Exit codes are 0 for
success, 1 for rejected commands or validation failures, 2 for CLI usage
errors and 3 for unavailable endpoints or transport I/O errors.

Jeg bounds VM memory, stack, execution time, output size, and live instances.
Script callbacks are scoped to their instance and render generation. There are
no unrestricted filesystem, network, subprocess, or worker APIs and no JavaScript global
timers. These checks limit the host API; the in-process VM is not an OS sandbox for a marketplace. Only
approve local code you trust.

Context menus, link handlers,
JavaScript frame callbacks, and batched canvas rendering are not part of this initial API.

## Active source editor

The optional [color picker example](../../overlay/crates/zed/src/mods/color-picker)
lives in the source repository. To install it manually, copy `main.js`,
`colors.js` and `mod.json` into a new `mods/color-picker/` directory.
Review them and run `jeg mod check path/to/mods/color-picker`. After switching
to a build with editor support, merge this entry into `ui-mod-permissions.json`.

```json
{
  "color-picker": [
    "editor.background", "editor.read", "editor.decorate",
    "editor.write", "workspace.open_view"
  ]
}
```

Open a source file and click the square or the literal. For example, in a
Markdown source buffer try this fenced block.

````markdown
```css
.a {
  color: #ffffff;
}
```
````

Adjust saturation and brightness in the square, opacity in the middle bar and
hue on the right. Apply commits one edit. Escape, Cancel and an outside click
dismiss the popup. Undo and redo use the editor history. The scanner recognizes
short and long hex colors with optional alpha and RGB/HSL functions. It works
on source text across languages, so selectors and ordinary strings can match.
Only the active single-buffer editor gets decorations. A native document-color
swatch at the same offset returns when the mod clears its decorations.

### Writing an editor mod

Declare and approve `editor.read`. Add `editor.background` to start a copy
with `props().editorBackground` in each workspace. From a job or event,
call `commands.call("editor.visible")`. On success its value contains
`editor`, `version`, `readOnly`, `start`, `end`, and `text`. Visible source
spans have a 64 KiB limit. Native source offsets count **UTF-8 bytes** from
the start of the document. Ranges exclude the end. Embedded native controls
use UTF-16 code units.

- With `editor.decorate`, send `editor.decorate` with the returned editor ID
  and version plus `swatches: [{offset, end, color}]`. Supply up to 512
  entries using #rrggbb or #rrggbbaa. Omit end for widget-only clicks.
  An empty list clears this copy's decorations.
- With `editor.write`, send `editor.replace` with editor, version, start,
  end and text. Treat any stale result as a reason to read again. Never
  replay old offsets against a newer version.
- Implement `onCommand({command, args}, cx)` for event-driven updates or
  consume the standard queue. After a visible read, `editor.changed`
  reports the editor ID and reason (document, scroll, viewport, focus, file,
  capability, active or closed). A click sends `editor.swatch` with editor,
  version, index, offset and window coordinates x and y. A popup needs
  `workspace.open_view`. Use `openOverlay({kind:"popup", at:[x,y], props})`
  and `closeOverlay(props().overlay)` from the popup. Element mouse listeners
  receive localX, localY, width and height in pixels.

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
      highlights: [{ start: 2, end: 6 }],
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
  `release(cx)`. Further calls throw. Unmounting clears selection and pending focus requests. Remounting restores
  the text without reclaiming focus.
- `code(text, options)` is read-only. Choose `editor` explicitly for editing.
  Both accept a language name or extension, default to line numbers, and
  support `lineNumbers`, `folded`, `wrap` and `autoIndent`. These are local
  buffers. Passing a path displays the path itself. Supply file content via
  props to display it. The widgets never open or save files.
- `markdown` keeps HTML literal by default. Set `parseHtml: true` to use
  native Markdown HTML support. Links are inert. Highlights are sorted,
  non-overlapping ranges (up to 1,024). Both highlights and `selection`
  use half-open UTF-16 code unit offsets in the source including markup.
  Use `source.slice(start, end)`. An emoji such as 🦀 takes two units.
  Combining marks count separately. A cleared Markdown selection reports
  `null`. Highlight endpoints must not split a surrogate pair.
- Mount each handle at most once, with up to 32 per view. Text counts toward
  the existing 256 KiB serialized tree limit.

## Scoped files

Import `files` from `"jeg"`. Declare each permission in the mod manifest and
approve it in `ui-mod-permissions.json`. Call the promise methods from a click or
job. Each returns a command result. Check `ok` before using `value`.

| Permission | API and scope |
| --- | --- |
| `files.read` | `files.read(path)` reads local UTF-8 text. `files.asset(path)` reads text relative to this mod's directory. |
| `files.write` | `files.write(path, expected, text)` replaces an existing local file if its current text exactly matches `expected`. A mismatch returns `stale_version`. |
| `files.remote_read` | `files.remoteRead(path)` opens indexed text through the active remote project. Dirty buffers, private files, ignored entries and external paths are unavailable. |
| `files.pick` | `files.pick()` selects a file and `files.pick(true)` selects a folder. Cancellation returns null. Native drop events include `paths` with this permission. |
| `files.watch` | `files.watch(cx, path, callback)` returns a cancellation function. Pass true as the fourth argument for a remote folder, which also requires `files.remote_read`. |

Use slash-separated paths relative to the first visible worktree on the
requested machine. Use an empty string to watch its root. Absolute paths,
parent traversal and symlinks are rejected. Picker and drop paths retain
native spelling, including Windows and WSL prefixes. Selection gives no
additional access. Text is limited to 4 KiB and the command queue's JSON
limit also applies. Writes compare against disk, so save editor changes first.

A watch uses one of the view's eight job slots. It polls once a second,
delivers the initial folder snapshot and coalesces changes between polls.
The callback receives a command result mapping immediate child names to
size, modification time and directory flag. An error stops that watch.
Closing the view stops all watches. Check mode starts none. Folders with
more than 128 entries exceed the scan limit. Watches skip `.git`,
`node_modules` and `target`. Remote polling uses the project's current
index, so unexpanded or ignored folders can be incomplete.

Dropping paths onto a local terminal quotes them without pressing Enter.
For a remote terminal, confirm the copy of one local regular file up to
1 MiB into the first visible remote worktree. Jeg gives the copy a fresh
name and pastes the remote path only after the transfer succeeds.
Directories, symlinks and paths containing control characters are refused
for remote transfers.

## Named process and HTTP operations

A mod must request `effects.run` in its manifest and receive that grant in
`ui-mod-permissions.json`. Separately, define each allowed operation in
`ui-mod-effects.json` in Jeg's config directory (64 KiB maximum). The outer
key is the mod ID. For example, this Linux configuration lets a panel display
the current UTC time.

```json
{
  "clock-panel": {
    "utc": { "kind": "process", "executable": "/bin/date", "args": ["-u"] }
  }
}
```

```js
init(_, cx) {
  if (cx.checking) return;
  this.job = cx.effect("utc", (fresh, result) => {
    this.label = result.error ?? result.stdout.trim();
    fresh.notify();
  });
}
```

Use `cx.effect(name, callback)` during init, events or jobs. Check mode throws
`effect-disabled`. Cancel with `cx.cancel(jobId)`. Reload and unload discard
pending callbacks. Each invocation checks the current grant and profile again.
Cancellation is best effort and cannot undo external changes.

- Process profiles use literal arguments, an empty environment, closed stdin
  and discarded stderr. Optional absolute local `cwd` defaults to the executable's
  directory. Windows requires a drive path and an EXE. Only approve trusted
  binaries, arguments and directories. A program can itself access files and
  the network or start descendants that survive cancellation. Avoid shells
  and interpreters. Results contain `kind: "process"`, `stdout` and `exitCode`
  (null for termination without an exit code).
- For a GET profile, use `{"kind":"get","url":"https://example.org/status","address":"93.184.216.34"}`
  with your own HTTPS hostname and its verified public IPv4 address. Update
  the pin if the service moves. The client uses no proxy, credentials from
  the editor, or redirects. Results contain `kind: "get"`, `status` and
  `body`, including for HTTP error statuses. Remote machine routes are unavailable.
- Four operations may run across the editor at once. Each has a five-second
  deadline and a 16 KiB stdout or response limit. Text uses UTF-8 with replacement.
  Failures return `{error}` with `denied` for missing or invalid approval,
  `busy` at capacity, `start` for setup or process I/O failure, `unreachable`
  for HTTP transport failure, `timeout` at the deadline or `limit` for excess output.

## Terminal links

Add `terminal.links` to the mod's requested permissions and its local grant.
A layout visits visible mod blocks in tree order, once per mod. Each mod can
declare up to 16 rules in `mod.json`. For example, these fields route Rust
diagnostics to a handler and suppress a particular URL.

```json
{
  "name": "Build links",
  "permissions": ["terminal.links"],
  "links": [
    { "kind": "file", "pattern": "\\.rs(:|#|$)" },
    { "kind": "url", "pattern": "^https://example\\.invalid/", "action": "handled" }
  ]
}
```

Patterns use Rust regex syntax against the original destination, including
OSC 8 destinations and file URIs. Rules run in declaration order. A static
`action` can return `"pass"` or `"handled"`. For rules without an action,
put a standalone `link.js` beside the view's `main.js`.

```js
/** @type {import("gpui-kit").HandleLink} */
export function handleLink({ target }) {
  if (target.kind === "file" && !target.verified) return "handled";
  return "pass";
}
```

The handler gets the original destination, zero-based rule index, target
and source terminal, machine, cwd, pane, tab and workspace. File targets
include the path, a canonical local path in `verified` when available, and
a nullable one-based anchor. A verified literal filename wins over a suffix
such as `:12:4`. Remote and UNC paths stay unverified.

Checking loads the module and checks its export without calling it. Each
click runs in a fresh background QuickJS context with a 20 ms deadline and
no imports or host commands. A failure appears in `link.js.error` and skips
the remaining rules of that mod. Passing continues to the next rule. If no
handler consumes the click, Jeg handles the allowed destination normally.

An OSC 8 destination of `jeg-terminal://local/12` previews live terminal 12
by selecting its existing workspace tab without requesting keyboard focus.
Use the source machine ID in place of `local` for remote projects. IDs are
session-local. Unknown addresses are ignored and plain terminal numbers
stay text.

## Spaces and session tabs

A space links a saved workspace to a machine. A session tab remembers a
group of center panes in that workspace. File tabs and their unsaved buffers
remain under editor control. Closing a session tab removes its saved grouping
and leaves the editor items open.

Use the native `jeg::SessionCommand` action in your editor keymap. These
example bindings register the current local workspace, save another group
without switching to it, and cycle through the groups.

```json
[
  {
    "context": "Workspace",
    "bindings": {
      "ctrl-alt-s": ["jeg::SessionCommand", {"command": "new_space"}],
      "ctrl-alt-t": ["jeg::SessionCommand", {"command": "new_tab", "focus": false}],
      "ctrl-alt-right": ["jeg::SessionCommand", {"command": "next_tab"}],
      "ctrl-alt-left": ["jeg::SessionCommand", {"command": "previous_tab"}]
    }
  }
]
```

Use `next_space` and `previous_space` for other retained projects in the
window. Switching projects needs native multi-workspace support. Open the same
saved workspace in another window and select its session tab to follow split
changes. Each window keeps its own focus and zoom. Restoring creates missing
panes and moves items from surplus panes into the selected pane, including
unsaved edits. A missing workspace reports an unavailable session.

Local clients sharing a Jeg data directory use the revisioned document
`db/sessions/ja`. On first use Jeg backs up the previous local record to
`db/sessions/v1.backup` and leaves the original database entry intact.
If a command conflicts with another client, wait for the new layout and retry.

Other command values include `{"rename_space":"Work"}`,
`{"rename_tab":"Build"}`, `{"move_space":0}`, `{"move_tab":0}`, and
`{"select":"<space or tab ID>"}`. Positions start at zero. An empty name
restores automatic naming. `adopt_label` copies the active terminal's custom
title. `settle` and `unsettle` mark the current window's selection.
`close_tab` and `close_space` guard dirty workspaces and ask before removing
a space or its last tab.

The native action handles local workspaces. Remote revisions, linked mod
views and kept terminal addresses are available to Rust session providers.
Live remote and terminal service connections require separate backends.

### Remote machines

Use Remote Projects to connect through a named OpenSSH host or edit a saved
server. **Copy SSH Login Command** copies the host alias and optional user and
port. Review it before running it. Custom arguments, port forwards and passwords
are omitted. The command is unavailable for names requiring shell quoting.
Resolve host-key warnings with the host administrator before reconnecting.

The native Rust API in `remote::jeg_machines` keeps machine discovery separate
from opening a project. Pass approved settings and parsed aliases to
`Machines::discover` and use `list(true)` for persistent views. Callers own
storage of verified service identities. A changed service identity requires
explicit acceptance and a fresh verification. This does not override SSH trust.

Service status, onboarding, login, and Jeg service updates require a host
implementation of `Transport`. Unknown capabilities do not enable updates or
linger advice. The editor remote-server updater is independent. WSL paths are
translated only for the selected distro's UNC share. Removing a record does
not stop the guest. These native operations are unavailable to mod JavaScript.

## Terminal views

Use the session-local `terminal` ID from `panes()` (requires `panes.read`).
Commands resolve that ID in the addressed workspace and window. A closed
terminal fails the call. Changes require a focused, writable terminal.
Use `pane.focus` with `focus.control` to focus it first.

```js
const pane = panes().find(p => p.focused && p.terminal);
if (pane) {
  const result = await commands.call("terminal.snapshot", { terminal: pane.terminal });
  if (result.ok) {
    const lines = result.value.rows.map(row => row.cells.map(cell => cell[2]).join(""));
  }
}
```

Every call below takes `{ terminal, ... }`. Request each permission in the
manifest and approve it locally. Terminal output can include secrets.
Grant `terminal.input` only to trusted code, since it can execute commands.

| Grant | Commands and additional arguments |
| --- | --- |
| `terminal.read` | `terminal.snapshot` reads the last rendered viewport, including unfocused views. |
| `terminal.control` | `terminal.scroll` takes signed integer `lines` (negative moves up, maximum magnitude 1,000,000). History scrolling is unavailable on the alternate screen. |
| `terminal.control` | `terminal.select` takes inclusive `anchor` and `head` pairs in zero-based viewport [row, column] order. Either can come first. Optional `unit` is `cell`, `word` or `line`. |
| `terminal.control` | `terminal.search` takes a native regex `query` up to 256 UTF-8 bytes. Omit it to repeat on that view. Use `reverse: true` to go back. The call acknowledges scheduling. |
| `terminal.control` | `terminal.motion` takes a vi motion `key` such as `w` or `left` while vi mode is active. `terminal.menu` opens the native context menu at the pointer. |
| `terminal.control` | `terminal.style` replaces the view's `style`. An empty object resets overrides. |
| `terminal.copy` | `terminal.copy` copies the selection to the system clipboard. |
| `terminal.input` | `terminal.key` takes a native `key` such as `ctrl-c` or `enter` outside vi mode. `terminal.paste` sends supplied `text` through native paste handling. It rejects NUL, ESC and more than 64 KiB. Newlines can execute shell commands. |

Each snapshot row has a grid `line`, a `wrap` flag for soft continuation onto
the next row and `cells` of [column, width, text]. A double-width glyph
occupies one tuple. Combining characters stay with their base. Selection
endpoints use grid lines, so subtract `offset` from a viewport row to compare
it with a selection. `history` counts scrollback lines. Snapshots are limited
to 65,536 grid cells and 256 KiB of glyph text.

`cellWidth` and `rowHeight` are logical pixels after layout. Style supports
`font`, `scale` (0.5–3), `padding` (0–64 logical pixels), background `opacity`
(0–1), `contrast` (1–21), `scroll` multiplier (0.1–20), `ligatures` and
`scrollbar` (false hides it, true follows native visibility settings).
On the alternate screen, `bands` lists [viewport row, HSLA] pairs with at
least 55% explicit background coverage. A dominant `background` enters at
55% of the grid and persists down to 45% between samples.

Terminal programs cannot read the clipboard through OSC 52. To allow writes,
set `terminal.osc52_write` to true in user settings. The decoded limit is
64 KiB. Native image paste delegates to the local application via Ctrl-V
when the platform supplies an image, including TIFF or BMP where recognized.
Remote file paste uses the same single-file confirmation as drop.
Mods cannot fetch clipboard bytes through these commands.

Keyboard input supports negotiated CSI-u disambiguation and basic all-key
press reporting. Key release reporting, Kitty graphics and image placeholder
rendering are unverified. The default `rtl: true` keeps native
bidirectional shaping within text runs. Set `rtl: false` to draw strong RTL
characters in grid order for programs that already reorder their output.
Selection and mouse positions always use terminal cells.

### Agent status and navigation

With `features.read`, import `agents()` from `jeg` to read `features.agents`.
Each row has an opaque `address`, a `kind` of `terminal` or `native`, an
`app`, program metadata, a status, a Unix millisecond timestamp (`since`),
`focused`, `pinned` and a nullable `paneId`. The native row represents the
active Agent panel session. A terminal can report its own status with
`ESC ] 7501 ; app ; status BEL`. The shorter `7501;status` uses the name
`agent`. A string terminator (ESC followed by a backslash) also works.
App names allow up to 64 ASCII letters, digits, dots, underscores or hyphens.
Output cannot choose the terminal address or trigger commands.

For example, a terminal program can print `printf '\033]7501;example;done\007'`.
`features.agentStatus` reports the workspace `status` and a `panes` map keyed by pane ID.
The highest priority is `blocked`, followed by `done`, `working` and `idle`.
Viewing a done terminal changes it to idle while preserving its timestamp.

With `focus.control`, publish up to 4096 addresses with
`setAgentOrder(addresses)` from a click or job. The workspace keeps the
order across mod reloads, skips missing and duplicate addresses and appends
unlisted agents in model order. Use `run("agent.next")`, `run("agent.prev")`,
`run("agent.select", { index: 1 })` or `run("agent.focus", { address })`.

On Linux with the terminal service enabled, a child without a pane inherits
its ancestor's pane. Focusing the child or running `agent.peek` with
`{ address }` opens a read-only snapshot of its retained output.
`agent.keep` with `{ address }` requires `terminal.open` and attaches the
child in a split. With `terminal.control`, use `agent.pin` with
`{ address, pinned }` or `agent.label` with `{ address, label }` for a
service terminal. Labels are limited to 128 UTF-8 bytes. A command queues
the change. Read the snapshot for the confirmed value.

## Persistent local terminals on Linux

Linux builds place `jegd` and `ja` beside the editor. Keep all three together
when installing or updating Jeg. Local interactive shells start or reuse
the per-user daemon automatically. Concurrent clients serialize startup and
check the protocol version before creating or attaching a shell. Run
`ja ready` to start or check the service and print its PID. Set
`JEG_TERMINAL_SERVICE=0` before launching the editor to opt out. Tasks,
remote shells and headless runs keep their existing backends.

If startup or attachment fails, the editor logs the reason and opens a
native shell without a service address. The native shell cannot reconnect.
`ja shell [ID]` uses the same startup and session checks from a tty and
reports fallback on stderr.

With workspace restoration enabled, reopening a saved service terminal
reattaches to its live process. Closing the relay leaves the process running.
Use `ja ls --json` to find it even after closing its tab. The service address
is separate from the workspace terminal ID used by UI mod commands.
Editor shells start kept. `ja park ID` leaves the live shell running and
available via `ja attach ID`, but disables editor reattachment and marks it
for loss on daemon restart. `ja keep ID` restores both while it is live.
`ja kill ID` terminates the session. After daemon loss, `ja ls` distinguishes
a replacement shell (`Recovered`) from an unkept session (`Lost`).
A recovered session has a new process and no replay of the old command,
environment or output. A kept session lost to a crash or reboot gets a
fresh shell in its last recorded directory at the same address. Recovery
requires an accessible directory and a working default shell. Exited and
killed sessions stay closed.

```sh
id=$(ja run --keep --label jeg.space=dev --label jeg.tab=logs -- sh)
ja send "$id" $'pwd\r'
ja read "$id" --lines 20
ja label "$id" purpose=example
ja attach "$id"
```

Use `ja keep ID` to enable recovery or `ja park ID` to disable recovery while
leaving the process running. `ja kill ID` stops it. `ja wait ID` reports its
final status. A nested `ja run` inherits its parent from `JEG_TERMINAL`.
Parent exit or kill closes dependent children, including kept ones.
Pass `--outlive-parent` to start an independent child. Labels are metadata.
Space and tab placement require a workspace consumer.

The private directory defaults to `~/.local/state/jeg/core-v1`. Set
`JEG_CORE_HOME` to the same absolute, owner-only directory for all clients
and the daemon to isolate a profile. The directory contains a Unix socket
and a metadata journal. Labels and paths are stored in plain text. Keep
secrets out of labels. Terminal output, launch arguments and environment
values are excluded from recovery data. Local programs running under your
user ID can access the service. UI mods retain their existing grants.

Rust consumers use `terminal::jeg_service::Backend` with the Linux `Client`
or the in-memory `Memory` fake. Attach returns metadata and the first chunk.
Pass `Frame.next` to Read for subsequent chunks. Each terminal retains the
last 256 KiB of raw PTY output in memory. Reads return up to 16 KiB and
flag a stale cursor with `truncated`. Replay can start mid-sequence and
does not reconstruct a full alternate screen. Input queues hold 64 KiB.
Both peers check the local UID. Protocol v1 uses a big-endian 32-bit length
and a JSON pair containing the version and request or result. The maximum
frame size is 4 MiB. The reference guide describes CLI behavior without a
wire schema. Compatibility with other binaries named `jegd` is unverified.
Use the matching pair built with Jeg.

### Jeg updates

With `features.read`, read `features.updates` for the installed editor version
(`current`), preferred `mode`, installation type, whether the editor can query a
Jeg feed (`feed`), and native updater `status`. The target `version` and fractional
download `progress` may be null. `waiting` is true when the title bar offers an
available release or a restart. The snapshot is null if the updater is absent.
Mods cannot approve an install, restart the editor, or change the feed.
`service` is null because the local terminal protocol has no managed upgrade
that preserves running terminals.

Set `auto_update` to false for manual checks only. With background checks
enabled, set `jeg_notify_only` to true to wait for a download click. The
default is automatic installation on eligible bundles. Use **Check for Updates**
to check manually and **View Release Notes Locally** for the current version.

## Sharing layouts and mods

To list a mod in the [Marketplace](marketplace.md), add the
[`jeg-community-mod`](https://github.com/topics/jeg-community-mod) topic to its public GitHub repository.
Jeg refreshes the listing when the docs build. The repository owner, name,
description, update date and latest default-branch commit come from GitHub.
For a cover, put `cover.png`, `cover.webp`, `cover.jpg`, `cover.jpeg` or
`preview.png` at the repository root. The first matching file wins.
A listing does not imply review or approval by Jeg.

Assemble a clean distribution folder. Include only files you intend to
share. Export includes every file under the listed mods, including assets.
Keep credentials, personal state, grant files and machine profiles out of it.

```text
review-kit/
  package.json
  RECIPE.md
  preview.png
  keys.json
  layouts/review.json
  mods/notes/mod.json
  mods/notes/main.js
  mods/notes/icon.txt
```

Use this format for `package.json`. The two ID lists declare the complete
set of bundled dependencies. Include at least one layout or mod. Each ID
uses 1–64 lowercase ASCII letters, digits or hyphens. List any files,
network destinations, processes and other host changes under `effects`.
Use an empty array when none apply.

```json
{
  "version": 1, "id": "review-kit",
  "mods": ["notes"], "layouts": ["review"],
  "effects": ["Read the bundled icon using files.asset"]
}
```

Use the normal layout and mod formats. Include a plain-text `RECIPE.md`
with the following sections.

- **Look** describes colors, typography, spacing and theme.
- **Interactions** describes clicks, focus, shortcuts and overlays.
- **Node tree** lists the root, child IDs, sizing and mod slots.
- **APIs** names requested permissions and why each is needed.
- **External programs** lists commands, arguments, working directories,
  network endpoints and file access.
- **Assumptions** lists supported hosts and required local configuration.
- **Acceptance checks** gives reproducible steps and expected results.

Both `preview.png` and `keys.json` are optional. Capture a preview using
`jeg screenshot ./review-kit/preview.png` where supported. Inspect it
for sensitive content before sharing. Suggest single keystrokes that deliver commands to bundled mods. A flat
map applies globally.

```json
{"f8":{"mod":"notes","command":"jump","args":{"line":12}}}
```

```sh
jeg mod export ./review-kit ./review-kit.jeg
jeg mod review ./review-kit.jeg
jeg mod preview ./review-kit.jeg ./inspect.png
jeg mod install ./review-kit.jeg
jeg mod uninstall review-kit
```

A guide-style `keys.json` can group bindings under `global`, `terminal`,
`layout:<id>` or `mod:<id>`. Use bundled IDs. The importer expands
`mod.command` strings and updates section names and targets after
collisions. Host commands and terminal input are unsupported.

```json
{"global":{"f8":"notes.jump"},"layout:review":{"f9":"notes.show"}}
```

Review, preview and install also accept the folder directly. Pass
`--profile DATA_DIR` to use an existing profile's config directory.
Export and preview require new output files. The local archive is a JSON
array of pairs containing a relative path and an array of byte values.
The limit is 16 MiB for the serialized archive or total folder contents,
512 entries and ten directory levels. Use portable ASCII filenames with
letters, digits, dots, underscores or hyphens. Hidden files, links,
absolute paths and parent traversal are rejected. Preview checks the PNG
signature and copies the bytes without displaying or executing them.

Review reads metadata without running scripts. Check the ID mapping,
manifest requests, key suggestions and author-declared effects. Treat the
recipe and effects as unverified claims. Inspect the scripts before trusting
them. Installation prompts before running the offline mod checks in QuickJS,
which provides no OS sandbox. The installer validates layouts, stages and
checks all mods, and asks separately about keys and each conflicting
binding. Global keys can shadow native shortcuts. Type `yes` to approve.

Collisions receive a numeric suffix, including IDs with leftover grants.
Use structured references in layout props and key arguments, for example
`{"mod":"notes","layout":"review","selfOverlay":"notes","asset":"mods/notes/icon.txt"}`.
These fields follow the renamed IDs. JavaScript stays unchanged. Use
relative imports, mod-relative asset paths and same-mod overlay calls in
code. The installer never supplies grants or effect profiles. Approve each
installed mod under its final ID and select the layout yourself.

Keep the private originals in `.packages/<package-id>` for uninstall.
Uninstall removes unchanged package files, keeps modified mod directories
and layouts, and restores prior keys only if the merged file still matches.
It leaves grants, saved state and stock layouts alone. A second install
with the same package ID requires uninstalling the first copy.

### Importing a shared recipe

A guide folder can omit `package.json`. Its name supplies the package ID.
Jeg infers dependencies from `layouts/<id>.json` and `mods/<id>/mod.json`.
A mod-only folder works too. The older top-level `layout.json` takes the
folder name as its ID. Export records the inferred manifest and marks
effects undeclared. Layouts can reference shipped chrome slots,
`jeg-chrome` and `project-health` without bundling them.

Find public recipes through the GitHub topics [jeg-layout](https://github.com/topics/jeg-layout)
and [jeg-mod](https://github.com/topics/jeg-mod). Select a repository root
or a folder under a single-component branch, tag or commit. Review,
preview, export and install accept the same HTTPS URL. Export once to
review and install the same snapshot even if the branch changes.

```sh
jeg mod export https://github.com/OWNER/REPO/tree/main/review-kit ./kit.jeg
jeg mod review ./kit.jeg
jeg mod preview ./kit.jeg ./preview.png
jeg mod install ./kit.jeg
```

GitHub import requires `curl` on PATH. It requests the public repository
tree and one blob per selected file without credentials. GitHub rate
limits, incomplete trees and failed downloads stop the import before
staging. Review and preview run no mod code. Installation uses the local
approval prompts and leaves the active layout unchanged.
