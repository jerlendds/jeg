---
title: "Props, storage and snapshots"
description: "Keep state local to one set of props or share JSON across approved mods."
---

Keep state local to one set of props or share JSON across approved mods.

## Props, storage, and live snapshots

`props()` from `jeg` returns a fresh copy of the view's original JSON props
(or `null`). The `localStorage` global, also exported by `jeg`, stores strings.
Copies with the same mod ID and equivalent props see the same values immediately.
Object key order does not matter; array order does. Mods with different IDs or
props do not share local storage. The null-props partition is reserved for standalone link handlers.

For deliberate sharing across mods and props, request **`state.shared`** in
the manifest and approve it in `mod-permissions.json`. Granted mods can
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

See the [mod API](mod-api.md) for snapshot permissions.

[All mod documentation](../mods/index.md)
