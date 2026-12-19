# Jeg local UI mod reference

If `AGENTS.local.md` exists in this config directory, read it for setup-specific
notes. Jeg generates this reference and `jeg-ui-mods.d.ts` from the running
build. It never writes `AGENTS.local.md`.

- Put each mod in `mods/<id>/` with `mod.json` and `main.js`. IDs use lowercase
  letters, digits, and hyphens. The manifest needs a `name` and can declare
  `description`, `permissions`, and palette `commands` (a `title` and a
  `surface`: `dock`, `tab`, `split`, `modal`, or `overlay`).
- Approve each mod ID explicitly in `ui-mod-permissions.json`. An empty array
  approves basic UI only. Optional grants are `diagnostics.read`,
  `diagnostics.open`, `workspace.open_view`, `notifications.show`,
  `state.shared`, `app.control`, `window.control`, `focus.control`,
  `project.read`, `workspace.read`, `window.read`, `settings.read`,
  `layouts.read`, `layout.write`, `keys.read`, and `features.read`.
- Export a default view class from `main.js`. Import from `gpui-kit`,
  `gpui-base`, `jeg`, and relative `.js` modules inside that mod directory.
  No symlinks, dynamic imports, top-level await, DOM, Node.js, or global timers.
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
- Import `commands` and `snapshot` from `jeg`. `commands()` lists granted
  schemas; `snapshot(topic)` reads a granted host topic and subscribes during
  render. From a click or job, await `commands.call(command, args?, windowId?)`
  for a structured result, without using `cx` after the await. Legacy
  `run(command, args?)` reports failures as toasts. IDs are session-local
  strings; invalid explicit targets never fall back to focus.
- Edit approved mods locally to reload all their open views. Bad code keeps
  the last good view; look in **UI Mods** or the affected file's `.error`
  sidecar. Deleting required files or losing approval stops the mod. The
  **Reload Mods** button forces a rescan.
- The editor already watches `settings.json` and `keymap.json`. The reload
  layer also tracks `layouts/*.json`, `keys.json`, and `programs.json`.
  Browse layouts in the command palette with **Layout:**; choose **Native
  Workspace** for the stock editor behavior. `keys.json` and `programs.json`
  are reserved for their respective providers.
- **Ctrl+Alt+Shift+Escape** sets the active layout and custom keys aside as
  `*.reset-<time>` backups and returns to the native workspace and bindings.
