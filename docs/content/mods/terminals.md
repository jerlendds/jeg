---
title: "Terminal views and agents"
description: "Address a terminal, send input, read output and navigate agent activity."
---

Address a terminal, send input, read output and navigate agent activity.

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

[All mod documentation](../mods/index.md)
