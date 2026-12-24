---
title: "Mod API and permissions"
description: "Inspect grants, read workspace data and dispatch typed commands through the `jeg` module."
---

Inspect grants, read workspace data and dispatch typed commands through the `jeg` module.

## Capabilities

Declare permissions in `mod.json` and approve them in `mod-permissions.json` as described in [installation](getting-started.md). The following table covers common workspace capabilities. [File access](files.md), [file handlers](file-handlers.md) and [terminals](terminals.md) have separate grants.

| Capability | API |
| --- | --- |
| `diagnostics.read` | `diagnostics.summary()` returns workspace error and warning counts. |
| `diagnostics.open` | `run("diagnostics.open")` opens the built-in diagnostics view. |
| `workspace.open_view` | `run("pane.split", { direction, mod, props })`, `run("tab.open", { mod, props })`, `run("modal.open", { mod, props })`, and `run("overlay.open", { mod, props })` open another instance of the **same mod**. The `mod` field is optional, but `pane.split` needs `mod` or `props`; with neither, it opens a terminal. |
| `terminal.open` | `run("pane.split", { direction, argv })` opens a terminal beside a pane. `argv` is a program and its exact arguments, without a shell; leave it out to start your usual shell. This lets a mod run programs as you. |
| `notifications.show` | Show attributed [alerts](alerts.md) and acknowledge events. |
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
| `settings.read` | `settings()` returns font sizes and dark mode. `theme()` returns the [active colors](settings.md#portable-themes). `snapshot("theme")` includes the theme name, appearance and colors. |
| `layouts.read`, `keys.read` | `layouts` lists native center-pane IDs and the active layout name when available; `keys` reports binding count and revision, not keybinding arguments. |
| `features.read` | `features` contains the public read models registered by optional feature providers. |

## Typed host commands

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

## Guide command availability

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

[All mod documentation](../mods/index.md)
