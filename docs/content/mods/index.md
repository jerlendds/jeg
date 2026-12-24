---
title: Mods & Custom UI
description: Install a Jeg mod, build a native view in JavaScript, and connect it to the editor, files and terminals.
---

Jeg runs each JavaScript view in QuickJS and draws its elements with GPUI.
A mod can add a panel, open a file in a custom tab, or supply a block in a
workspace layout. Zed’s WASM extensions remain separate.

**First mod?** [Run Project Health and build a counter](getting-started.md).
Then use the [QuickJS UI API](quickjs-ui.md) to draw the view and the
[mod API](mod-api.md) to request data or actions from Jeg.

## Start here

- [Install and write a mod](getting-started.md) — Try the bundled view, create a local mod, approve permissions and recover from a broken configuration.
- [How Jeg extends Zed](patches.md) — Trace the downstream patches and source files behind mod loading, file interception and native images.

## Build a JavaScript view

- [QuickJS modules and jobs](quickjs-runtime.md) — Load local modules, schedule work, cancel callbacks and understand per-view resource limits.
- [QuickJS UI API](quickjs-ui.md) — Compose native GPUI elements, handle input, scroll lists and reuse rendered sections.
- [Native controls](controls.md) — Keep editor, text input and Markdown state across renders and interpret selection offsets.
- [Tabs, splits and overlays](views.md) — Choose a surface for a manifest command and open or close additional copies of a view.
- [Props, storage and snapshots](state.md) — Keep state local to one set of props or share JSON across approved mods.

## Connect to Jeg

- [Mod API and permissions](mod-api.md) — Inspect grants, read workspace data and dispatch typed commands through the `jeg` module.
- [Active editor API](editor.md) — Read selections, edit source and add color hints with the color picker example.
- [Read-only file handlers](file-handlers.md) — Associate an extension with a viewer and handle binary files without a text snapshot.
- [Scoped files](files.md) — Read and replace text, load mod assets, use a picker and watch folders.
- [Processes and HTTP](operations.md) — Declare named operations and constrain arguments, destinations and responses.
- [Alerts and feedback](alerts.md) — Show attributed notifications and open local feedback drafts.

## Configure a workspace

- [Workspace layouts](layouts.md) — Create a layout, arrange panes and floating blocks, and expose options in Settings.
- [Settings, themes and updates](settings.md) — Configure fonts, windows and worktrees, and inspect the Jeg updater.
- [Contextual shortcuts](shortcuts.md) — Bind keys to actions according to the focused surface.
- [Program identity and launchers](programs.md) — Configure terminal labels, icons and launch commands in `programs.json`.

## Sessions and terminals

- [Spaces, tabs and machines](sessions.md) — Manage workspace sessions and connect to remote machines.
- [Terminal views and agents](terminals.md) — Address a terminal, send input, read output and navigate agent activity.
- [Terminal links](terminal-links.md) — Match terminal output with manifest rules and run a standalone link handler.
- [Persistent Linux terminals](terminal-service.md) — Use the Linux terminal service and reconnect to running processes.

## Check and distribute mods

- [CLI and offline checks](cli.md) — Validate a mod, inspect command schemas and automate Jeg with `jeg` and `ja`.
- [Sharing layouts and mods](sharing.md) — Publish a mod, package a layout recipe and review an import.
