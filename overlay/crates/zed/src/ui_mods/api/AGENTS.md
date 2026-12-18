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
  `diagnostics.open`, `workspace.open_view`, and `notifications.show`.
- Export a default view class from `main.js`. Import from `gpui-kit`,
  `gpui-base`, and `jeg`. Bundle private helpers into `main.js`; there is no
  DOM, Node.js, or relative module loader.
- Edit approved mods locally to reload all their open views. Bad code keeps
  the last good view; look in **UI Mods** or the affected file's `.error`
  sidecar. Deleting required files or losing approval stops the mod. The
  **Reload Mods** button forces a rescan.
- The editor already watches `settings.json` and `keymap.json`. The reload
  layer also tracks `layouts/*.json`, `keys.json`, and `programs.json` for
  future consumers; those files do not yet customize the editor.
- **Ctrl+Alt+Shift+Escape** sets custom keys aside as `*.reset-<time>` and
  restores stock bindings, even if the user keymap binds that chord.
