---
title: "Install and write a mod"
description: "Try the bundled view, create a local mod, approve permissions and recover from a broken configuration."
---

Try the bundled view, create a local mod, approve permissions and recover from a broken configuration.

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
├── mod-permissions.json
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

Add the mod ID to `mod-permissions.json`. An empty list approves the app's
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
  explicitly in `mod-permissions.json`. Legacy `links` also requires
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

On startup Jeg generates `AGENTS.md` and `jeg-mods.d.ts` in the config
directory. Jeg replaces `AGENTS.md` on every startup. Keep personal notes
in `AGENTS.local.md`, which Jeg leaves untouched. If you maintain your own
`jeg-mods.d.ts`, Jeg writes its declarations to `generated/jeg-mods.d.ts`.

Jeg also watches the native `settings.json` and `keymap.json`; invalid edits
leave the last good configuration active. The reload layer monitors and
validates `layouts/*.json`, `keys.json`, and `programs.json`. Named
layouts are opt-in.

Press **Ctrl+Alt+Shift+Escape** to restore the editor's default bindings
without parsing your custom key files. Jeg moves `keymap.json` and
`keys.json` aside as `*.reset-<time>` backups. The recovery hook also
backs up the active layout and returns to the native workspace.
It leaves personal notes and other layouts alone.

For reusable view code, see [QuickJS modules and jobs](quickjs-runtime.md). Check a mod before installing it with [the CLI](cli.md).

[All mod documentation](../mods/index.md)
