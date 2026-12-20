# Jeg local UI mod reference

If `AGENTS.local.md` exists in this config directory, read it for setup-specific
notes. Jeg generates this reference and `jeg-ui-mods.d.ts` from the running
build. It never writes `AGENTS.local.md`.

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
- Approve each mod ID explicitly in `ui-mod-permissions.json`. An empty array
  approves basic UI only. Optional grants are `diagnostics.read`,
  `diagnostics.open`, `workspace.open_view`, `notifications.show`, `feedback.open`,
  `state.shared`, `app.control`, `window.control`, `focus.control`,
  `panes.read`, `panes.control`, `terminal.open`, `project.read`,
  `workspace.read`, `window.read`, `settings.read`, `layouts.read`,
  `layout.write`, `keys.read`, `sessions.control`, and `features.read`.
- Export a default view class from `main.js`. Import from `gpui-kit`,
  `gpui-base`, `jeg`, and relative `.js` modules inside that mod directory.
  No symlinks, dynamic imports, top-level await, DOM, Node.js, or global timers.
- Style elements with GPUI-like setters (`w`, `flex_1`, `bg`, `text_size`, …),
  draw charts with `canvas(width, height)`, and use `icon(name)` for the
  editor's icons. Colors are `#rrggbb` or `#rrggbbaa`. A view can define
  `onKey({ key }, cx)`. `cx.now` is the time; there is no `Date`. One render
  is limited to 2,048 elements and 256 KiB. See `jeg-ui-mods.d.ts`.
- Use `cx.task(callback)` or `cx.after(ms, callback)` from init, clicks or jobs.
  Each callback receives a fresh context. Do not retain a context or use it
  after `await`. Read `cx.visible` to skip unnecessary work while hidden.
  `close(cx)` can await a short `cx.sleep(ms)` for best-effort cleanup.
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
- With `workspace.open_view`, use `commands.call("overlay.open", { options })`.
  Options include `{ kind: "popup", anchor: [x, y] }`, a `dialog` with optional
  `frameless`, or a nonmodal `window`. In a named layout a window can use a
  stable `key` for placement and `reopen: true` to restart with null props.
  On success use `result.value.id` for a later `overlay.close` call with
  `{ id }`. Only the same mod in this workspace can close the copy.
- Edit approved mods locally to reload all their open views. Bad code keeps
  the last good view; look in **UI Mods** or the affected file's `.error`
  sidecar. Deleting required files or losing approval stops the mod. The
  **Reload Mods** button forces a rescan.
- The editor already watches `settings.json` and `keymap.json`. The reload
  layer also tracks `layouts/*.json`, `keys.json`, and `programs.json`.
  Browse layouts in the command palette with **Layout:**; choose **Native
  Workspace** for the stock editor behavior.
- Use `pane.program` and `programIcon(program)` from `gpui-kit` to show terminal
  identities. In `programs.json`, set `programs.<id>` fields `name`, `icon`
  (Zed icon or Unicode glyph), `tint`, `tile`, `color`, `match` and `run`.
  Import `knownAgents()` from `jeg` with `features.read`. With `terminal.open`,
  run `programs.check` and watch `features` for availability, then use
  `pane.split` with `{ launcher: id }` to start a configured launcher.
- In `keys.json`, focused `mods` (by ID) and `terminal` bindings beat
  `layouts` (by name), then `global`. For example,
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
- A layout can declare `options` that appear in **Settings > Look**. Import
  `layoutOptions()` from `jeg` to read the choices in render with
  `layouts.read`; `layout()` still returns the tree as written. Choices live
  in `settings.json` under `layout_options`, by layout name.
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
- **Ctrl+Alt+Shift+Escape** sets the active layout and custom keys aside as
  `*.reset-<time>` backups and returns to the native workspace and bindings.

The bundled `jeg-chrome` mod uses `props.region` to select spaces, agents,
tabs, header or status. Copy `generated/jeg-chrome/` into `mods/<new-id>/`
and approve that ID before pointing a duplicated layout at the copy.
Read `snapshot("features").sessions` with `features.read`. Use
`session.change` with `sessions.control` for session actions.

Create native controls once per view with `input`, `textarea`, `markdown`,
`code` (read-only) or `editor` (editable) from `gpui-kit`. Return
`handle.render()` each frame. Use UTF-8 byte offsets for Markdown highlights
and selection events. Pass source text directly. A path grants no file access.
Remove released handles from the tree.
