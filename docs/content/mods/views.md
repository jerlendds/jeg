---
title: "Tabs, splits and overlays"
description: "Choose a surface for a manifest command and open or close additional copies of a view."
---

Choose a surface for a manifest command and open or close additional copies of a view.

## Manifest commands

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

## Popups, dialogs and windows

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

[All mod documentation](../mods/index.md)
