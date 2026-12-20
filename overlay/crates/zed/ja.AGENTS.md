# Jeg local UI mod reference

If `AGENTS.local.md` is in this folder, read it too: the person's own notes
on their setup (what they changed and how they like it). Jeg never writes
or replaces it; put lasting notes about this machine's setup there.

Work in Jeg's config directory (normally `~/.config/jeg/` on Linux).
Paths below are relative to that directory, even when reading this guide in
`generated/`. Jeg refreshes this guide and `jeg-ui-mods.d.ts` at startup.
If either filename is user-owned, look under `generated/` for the current copy.
Edits under the generated header will be overwritten.

## Changing things safely

Use `settings.json` for personal preferences, `layouts/<name>.json` for
window structure, `keys.json` for shortcuts and `programs.json` for launchers.
Write a JavaScript mod for a new interactive panel. Copy shipped layouts
and mods under new names before editing them. Inspect the existing files
and merge changes so unrelated preferences survive.

- Edit approved mods locally to reload all their open views. Bad code keeps
  the last good view; look in **UI Mods** or the affected file's `.error`
  sidecar. Deleting required files or losing approval stops the mod. The
  **Reload Mods** button forces a rescan.
- The editor already watches `settings.json` and `keymap.json`. The reload
  layer also tracks `layouts/*.json`, `keys.json`, and `programs.json`.
  Browse layouts in the command palette with **Layout:**; choose **Native
  Workspace** for the stock editor behavior.
- **Ctrl+Alt+Shift+Escape** sets the active layout and custom keys aside as
  `*.reset-<time>` backups and returns to the native workspace and bindings.

## Two programs and the terminal service

Use `jeg --skill` for editor control. On Linux, `ja --skill` describes
the terminal client. It talks to `jegd`, the service that hosts persistent
terminals. Use `ja read t7` for a service terminal with that address.
The Linux shortcuts below forward editor requests to `jeg` on PATH.

| Editor | Linux shortcut |
| --- | --- |
| `jeg commands [ID]` | `ja commands [ID]` |
| `jeg mod check DIR` | `ja check DIR` |
| `jeg app status` | `ja status` |
| `jeg app do ID [JSON]` | `ja do ID [JSON]` |
| `jeg screenshot FILE.png` | `ja shot FILE.png` |

### Seeing the window

Run `jeg app list` and use the selected window ID in place of 1 below.
Pass `--profile DATA_DIR` for a running editor using a custom data directory.
A screenshot needs a visible window and a new output path.

```sh
jeg commands host.snapshot
jeg app do host.snapshot '{"topic":"focus"}' --window 1
jeg screenshot ./panel.png --window 1
```

## The model of spaces, tabs and terminals

A space groups tabs. A tab can contain several panes. A layout arranges
the active workspace and its surrounding controls. Switch layouts to change
the presentation. Use session commands to change the underlying structure.

Read `snapshot("features").sessions` with `features.read`. Use
`session.change` with `sessions.control` for session actions.

- With `features.read`, `spaces()` and `machines()` describe this workspace.
  A local machine has a null name. A remote machine can have a null ID until
  connected. Its layout is loading, ready or unavailable. Disconnected
  machines report unavailable and no spaces. Local spaces have a null
  machine. Only the active space reports live status and, with `panes.read`,
  the first terminal pane’s folder and branch. Missing values are null.
- With `panes.read`, `terminals()` lists the window's terminal views and
  their core descendants. Detached descendants have a null view. `focused()`
  reports pane ID, shown pane facts, terminal address and cwd. A layout
  terminal has null pane and shown. Unknown cwd is null. Space, tab and
  agent IDs require `features.read` and otherwise return null.
- With `terminal.read`, call `await terminalRows(address, from, count)` from a job
  or event. Row zero is the oldest retained row. Each row has `line`, `wrap`
  (continues onto the next row), and `cells` of `[column, width, text]`.
  Reads return at most 128 rows, or null for a detached terminal, without
  subscribing to output.
## Layouts in `layouts/<name>.json`

Give each node a unique stable ID and include exactly one active tab block.
Rows arrange children horizontally and columns vertically. Fixed pixel sizes
come out first, then weights divide the remaining space. For example, save
this as `layouts/branches.json` after installing the branches mod below.

```json
{
  "title": "Branches",
  "root": {
    "id": "workspace", "type": "row", "dividers": true,
    "children": [
      { "id": "sidebar", "type": "block", "size": { "px": 240 },
        "optional": true, "content": { "mod": "branches" } },
      { "id": "editor", "type": "block", "content": { "tab": "active" } }
    ]
  }
}
```

### Layout options

Merge this fragment at the top level alongside `root`.

```json
{
  "options": {
    "compact": { "kind": "switch", "label": "Compact labels", "default": false },
    "detail": {
      "kind": "choice",
      "label": "Details",
      "description": "How much detail the panel shows.",
      "default": "short",
      "choices": [
        { "value": "short", "label": "Short" },
        { "value": "full", "label": "Full" }
      ]
    }
  }
}
```

Keys match `^[a-z_][a-z0-9_]*$`. The key `__proto__` is reserved. Labels
must be nonempty. Switch defaults are booleans. Choices need
two to six distinct, nonempty string values, each with a label, and a
default matching one value. Each option can have a description.

- A layout can declare `options` that appear in **Settings > Look**. Import
  `layoutOptions()` from `jeg` to read the choices in render with
  `layouts.read`; `layout()` still returns the tree as written. Choices live
  in `settings.json` under `layout_options`, by layout name. A missing option
  also reads `layouts.<name>.<option>` before using its declared default.
  Use `layoutOptions().compact === true` to test the switch above.
  An option can also declare `set` patches keyed by choice value or by
  `on` and `off` for a switch. Target existing nodes by ID.

### Appearance and pane frames

- A layout's root can set `theme` (a name, or `{ "light", "dark" }`), `colors`,
  `font`, `font_size`, `font_weight`, `ui_font`, `titlebar: "none"`,
  `traffic_lights`, and `window_blur`. They win over `settings.json`; the theme
  picker wins over them. Any node accepts `background` (color, gradient, or
  image), `border`, `focus`, `radius`, `shadow`, `padding`, and `window_drag`.
- The editor block's `content.pane` frames each pane: `gap`, `radius`,
  `corners`, `background`, `border`, `focus`, `veil`, `lone`, `focus_lone`, and
  `header` (`content: { "mod", "props" }`, `height`, `position`, `reveal`,
  `hidden`, `program_background`). `"movable": false` on a node stops panes
  inside from being dragged by their top edge.
- A header mod gets `props().pane` and `props().terminal`. Import `panes()` from
  `jeg` (grant `panes.read`) for live facts and pass that pane to `pane.split`,
  `pane.zoom`, `pane.close`, `pane.swap`, `pane.resize`, or `pane.rename`.
- `"focusable": true` in `mod.json` lets `pane.go` give a copy shown by a layout
  block the keyboard. Handle keys in `onKey` and leave with
  `run("pane.go", { direction })`.
- Personal themes go in `themes/<name>.json`: `background`, `foreground`,
  `selection`, `ansi` (16 colors), and optional `cursor` and `colors`, all
  `#rrggbb`. Fonts go in `fonts/` or in a mod's own `fonts/` folder.
- Use `snapshot("theme").colors` (grant `settings.read`) for named colors such
  as `chrome`, `accent`, and `muted`, so a mod follows every theme.
- `theme()` returns named colors and `settings().dark` follows appearance
  with `settings.read`. Use `keys()` for the binding count and revision
  with `keys.read`, and `layouts()` for layout names with `layouts.read`.

The bundled `jeg-chrome` mod uses `props.region` to select spaces, agents,
tabs, header or status. For custom chrome, create a mod under
`mods/<new-id>/` and approve that ID before using it in a duplicated layout.

## Keys in `keys.json`

- In `keys.json`, focused `mods` (by ID) and `terminal` bindings beat
  `layouts` (by name), then `global`. At the same focus depth these beat
  native `keymap.json`. A `mod:<id>` or `layout:<name>` section overrides matching
  keys in the nested form. Terminal bindings accept `send:<text>` and `terminal`.
  For example,
  `{"global":{"f8":{"mod":"notes","command":"jump","args":{"line":2}}}}`
  queues a message for each visible notes copy in this workspace. Import
  `nextCommand` from `jeg` and drain it during render until it returns null.
  Each copy keeps its newest 32 messages. For asynchronous consumption use
  `cx.spawn(async task => { for (;;) { this.last = await task.nextCommand(); task.notify(); } })`
  in init. Both APIs consume the same queue. The task context survives awaits
  and offers `task.sleep(ms)` with the same limits as `cx.after`. Checks skip
  spawned callbacks. Completion, `cx.cancel(id)`, reload and close remove the
  task’s timers and waiter. Pending waits stay suspended. Check `task.cancelled`
  after unrelated awaits before changing state.

## Programs in `programs.json`

- Use `pane.program` and `programIcon(program)` from `gpui-kit` to show terminal
  identities. In `programs.json`, set `programs.<id>` fields `name`, `icon`
  (Zed icon, Unicode glyph or image path relative to the config directory), `tint`, `tile`, `color`, `match` and `run`.
  Import `knownAgents()` from `jeg` with `features.read`. Entries are ranked by successful
  launches on this machine during the app session. Pass `{ on: space.machine }` to
  check that the workspace matches the requested machine. With `terminal.open`,
  run `programs.check` and watch `features` for availability, then use
  `pane.split` with `{ launcher: id }` to start a configured launcher.

## Mods in `mods/<id>/`

Mods describe native GPUI elements in JavaScript. Use the declarations in
`jeg-ui-mods.d.ts` for the installed build's modules and signatures.

- Put each mod in `mods/<id>/` with `mod.json` and `main.js`. IDs use lowercase
  letters, digits, and hyphens. The display `name` defaults to the ID. You can declare
  `description`, `permissions`, and palette `commands` (a `title` and a
  `surface`: `dock`, `tab`, `split`, `modal`, or `overlay`).
- Use either `commands` or `palette`. A palette entry like
  `{"title":"Photos","command":"mod.open","args":{"name":"photos"}}`
  opens this mod as an overlay. Host commands use the mod's grants.
  `photos.refresh` sends `refresh` to shown copies without arguments.
  Choose `links` or `link_handlers`. Nonempty `link_handlers` requests
  `terminal.links` and still needs approval. Use `link.js` for dynamic rules.
- `place` defaults to `right` and `size` to 320 pixels. The panel supports
  `left`, `right`, and `bottom`. Selecting `top` or `none` opens an overlay.
  Explicit layouts win. With `files.read`, `files.asset` reads local text
  using `icon.svg`, `./icon.svg` or `mods/<id>/icon.svg` within your own mod.
- Declare required capabilities in the manifest and ask the user to approve
  them by ID in `ui-mod-permissions.json`. Review the code first. An empty
  array approves only basic UI.
  Treat `terminal.open` as permission to launch programs as the user.
- Export a default view class from `main.js`. Import from `gpui-kit`,
  `gpui-base`, `jeg`, and relative `.js` modules inside that mod directory.
  No symlinks, dynamic imports, top-level await, DOM, Node.js, or global timers.

### A branch panel

Save this as `mods/branches/mod.json`.

```json
{
  "name": "Branches",
  "permissions": ["features.read", "panes.read"],
  "commands": [{ "title": "Show Branches", "surface": "dock" }]
}
```

In `mods/branches/main.js`, read the active space during render so the
panel follows changes without polling Git. Handle missing workspace data.

```js
import { View, div } from "gpui-kit";
import { spaces } from "jeg";

export default class Branches extends View {
  render() {
    const active = spaces().find(space => space.active);
    return div().child(active?.branch ?? "No branch available");
  }
}
```

### Check before you finish

Run `jeg mod check ./mods/branches` on trusted source. This offline check
executes JavaScript, checks the manifest and initial render with null props
and empty state, and probes any required link handler. It grants nothing.
Read `value.deferred` for behavior that still needs live testing, including
jobs, events and workspace-dependent states. After review, the approval
entry for this example is `"branches": ["features.read", "panes.read"]`.
Open **Show Branches** and test with and without an active Git terminal.

### UI and lifecycle

- Style elements with GPUI-like setters (`w`, `flex_1`, `bg`, `text_size`, …),
  draw charts with `canvas(width, height)`, and use `icon(name)` for the
  editor's icons. Colors are `#rrggbb` or `#rrggbbaa`. A view can define
  `onKey({ key }, cx)`. `cx.now` is the time; there is no `Date`. One render
  is limited to 2,048 elements and 256 KiB. See `jeg-ui-mods.d.ts`.
- Use `cx.task(callback)` or `cx.after(ms, callback)` from init, clicks or jobs.
  Each callback receives a fresh context. Do not retain a context or use it
  after `await`. Read `cx.visible` to skip unnecessary work while hidden.
  `close(cx)` can await a short `cx.sleep(ms)` for best-effort cleanup.

Create native controls once per view with `input`, `textarea`, `markdown`,
`code` (read-only) or `editor` (editable) from `gpui-kit`. Return
`handle.render()` each frame. Use UTF-16 code unit offsets for Markdown highlights
and selection events. Pass source text directly. A path grants no file access.
Remove released handles from the tree.

Keep `cx.focus_handle()` and `ScrollHandle.new()` from init. Attach them
with `track_focus` and `track_scroll`. Call `handle.focus()` outside render.
After `scroll_to_item(index)`, call `cx.notify()`. Inspect the last layout
with `offset()`, `viewport_size()` and `content_size()`.
Chain `.stop_propagation()` on a child with a gesture listener to stop
bubbling before worker dispatch. Window mouse observers never consume events.
Plain elements with IDs accept `.drag_paths([absolutePath], { on: machine })`
for terminal drops. Omit `on` for local paths.
With `files.read`, await `image("logo.png")` or `svg("icon.svg")` from
`gpui-kit` in a click or job. Retain the result and notify. Invalid files
produce a diagnostic element. PNGs must fit 32 × 32 and 64 KiB. SVGs must
be self-contained and fit 4096 bytes.

## The `jeg` module and commands

- Import `props()` from `jeg` for a copy's original props. `localStorage`
  stores strings for the same mod and canonical props; `shared(key)`,
  `setShared(key, value)`, and `removeShared(key)` access profile-wide JSON
  with the separate `state.shared` grant. Read from render for reactive updates,
  or use `cx.subscribe(topic)`. Write from a synchronous init, click, drag
  or job callback, not from render or after `await`.
- `notification.show` accepts a short message or structured title/body.
  Give each done or blocked event a unique eventId. The optional
  `diagnostics.open` action needs its own grant. Background sounds, OS
  notifications and badges are opt-in through local `alerts.json`.
  `feedback.open` opens an empty, local-only review draft. `privacy.status`
  reports disabled usage metrics and diagnostic uploads.
- Import `commands` and `snapshot` from `jeg`. `commands()` lists granted
  schemas; `snapshot(topic)` reads a granted host topic and subscribes during
  render. From a click or job, await `commands.call(command, args?, windowId?)`
  for a structured result, without using `cx` after the await. Legacy
  `run(command, args?)` reports failures as toasts. IDs are session-local
  strings; invalid explicit targets never fall back to focus.
- All reads in a callback use one capture of this window. `revision()` is its
  number (zero during preflight). Read accessors in render to subscribe.
  Each read returns a separate copy. `placement()` returns a floating window's
  key and [x, y] position, or null for other copies.

Use `jeg commands ID` to inspect CLI arguments. Check the mod's own
`commands()` before relying on a command inside a view. For example,
`pane.go` needs `focus.control` and `pane.resize` needs `panes.control`.

### Floating blocks

- With `workspace.open_view`, use `const id = await openOverlay({ mod, props, kind, at, width, height, frame })`.
  A popup needs `at: [x, y]`. Escape closes a popup or dialog. Use
  `frame: "none"` for custom chrome. Close with `closeOverlay(id)` or
  `closeOverlay(props().overlay)` inside the hosted mod.
  A window can use a mod or a row, column or block layout. For example,
  `openOverlay({ kind: "window", key: "shell", keep: true, width: 600, height: 400, layout: { type: "block", content: { terminal: "t7" } } })`.
  A key replaces the same owner's window and remembers its position in the
  current layout. Kept windows save their definition including props to disk
  until closed. Leave secrets out of these props.

## Approved host helpers

Import these helpers from `jeg`. Use a click or job for commands and file
operations. They return promises and reject on host errors. Use `commands.call`
or `files` directly for structured results.

- `exec("clock")` runs the exact profile named `clock` under your mod ID in
  `ui-mod-effects.json` with `effects.run`. It returns a process or GET result
  like `cx.effect` and rejects after five seconds. `ja()` selects the profile
  named `ja`. Neither accepts arguments, machine, cwd or timeout overrides.
  Unrestricted process, CLI and network imports are unavailable.
- `pickFolder({prompt})` and `pickFiles({prompt, multiple})` need `files.pick`.
  Cancel returns null. Selecting a path grants no access. `home` and `appHome`
  are unavailable because the host exposes no home-directory capability.
- `readTextFile(path)` needs `files.read`. Use `{on:"remote"}` as the second
  argument for the connected project with `files.remote_read`. Local
  `writeTextFile(path, text, expected)` needs `files.write` and rejects stale
  contents. Use project-relative paths with forward slashes.
- `const watch = watchFolder("src")` needs `files.watch`. Await it once for
  changed child paths or call `watch.cancel()` to resolve with an empty array.
  Close cancels pending watches. Each view shares one poll per local folder
  across callers, up to 64 subscribers total within the eight-job budget.
  Polls compare immediate children about once a second, skip symlinks,
  .git, node_modules and target, and fail above 128 entries. More than 32
  changes return the folder itself. Reload when subscribing because changes
  before the first snapshot or between polls can be missed.
- `setWindowTitle(title)` needs `window.control`. Null restores Jeg.
  `notify({body, timeout, action:{name:"diagnostics.open"}})` needs
  `notifications.show` and the action needs `diagnostics.open`. Omit action
  for a plain toast. Direct `playSound` and `setBadge` imports are unavailable.
  Use `notify({body, event:"done", eventId})` or a blocked event for background
  sound and badge behavior subject to local alert preferences.

## Active editor and color picker

If you install the optional color picker, review its source and approve
its five permissions in `ui-mod-permissions.json`. With `editor.background` and
`editor.read`, one copy per workspace starts with `props.editorBackground`.
The picker uses `workspace.open_view` for the popup. Click a swatch or its
literal, adjust the color, then Apply or Cancel.

- With `editor.read`, call `commands.call("editor.visible")` for the active
  single-buffer editor. The result includes editor ID, version, readOnly,
  text, start and exclusive end. Positions are absolute UTF-8 byte offsets.
  Visible spans above 64 KiB are unsupported.
- With read and `editor.decorate`, send `editor.decorate` with editor,
  version and up to 512 swatches. Each has an offset, #rrggbb or #rrggbbaa
  color and optional exclusive end for clicks on the literal (up to 1024
  bytes). An empty list clears this copy's swatches. Listen for
  `editor.swatch` and `editor.changed` with `nextCommand()` or implement
  `onCommand({command, args}, cx)` to receive messages directly in a fresh
  callback. The latter consumes messages before queueing. Changes include
  editor ID and reason (document, scroll, viewport, focus, capability, file,
  active or closed). Mouse listeners receive localX, localY, width and height.
- With read and `editor.write`, send `editor.replace` with editor, version,
  start, end and text. Each successful edit has its own undo step.
  Re-read after a stale target or revision error.

## Deferred capabilities

Independent service updates through `app.update_core` and arbitrary shell
or HTTP calls through mod helpers are unavailable. Use the approved profiles
above for fixed operations. A passing offline check cannot verify live host
permissions or interaction with a running workspace.
