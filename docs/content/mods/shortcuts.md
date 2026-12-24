---
title: "Contextual shortcuts"
description: "Bind keys to actions according to the focused surface."
---

Bind keys to actions according to the focused surface.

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

[All mod documentation](../mods/index.md)
