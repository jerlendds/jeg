---
title: "How Jeg extends Zed"
description: "Trace the downstream patches and source files behind mod loading, file interception and native images."
---

Trace the downstream patches and source files behind mod loading, file interception and native images.

## Where the changes live

Jeg pins Zed in `upstream/stable.json`. During preparation, `prepare-zed.sh`
copies new files from `overlay/`, applies common patches in filename order,
then applies the selected platform stack. The generated `zed/` checkout
contains the result. Keep changes to new modules in the overlay and edits
to upstream code in the patch stack.

| Area | Patches | What changes for a mod author |
| --- | --- | --- |
| Views | `040-native-ui-mods`, `050-floating-ui-layer`, `060-live-config-reload` | The editor hosts JavaScript views, mounts overlays and watches local configuration. See [installation](getting-started.md). |
| Commands and layout | `065-host-commands`, `080-workspace-layouts` through `120-contextual-keymaps` | [Host commands](mod-api.md) act on native surfaces. [Layouts](layouts.md) position blocks and panes. |
| Controls and files | `125-markdown-controls`, `128-scoped-files` | Views can mount [native controls](controls.md) and request [scoped file access](files.md). |
| Sessions | `130-terminal-links` through `160-terminal-agents` | Mods can handle [terminal links](terminal-links.md), inspect [sessions](sessions.md) and interact with [terminal views](terminals.md). |
| Editor | `189-editor-extensions`, `191-editor-color-inlays` | The [editor API](editor.md) connects a view to the active buffer. |

## Follow a file click

`195-file-handlers.patch` routes explicit opens from the project panel,
file finder and workspace through a handler before the native loader.
In `overlay/crates/workspace/src/jeg_file_handlers.rs`, a successful handler
returns a tab builder. When it declines, the workspace calls its normal
loader. Editor commands and session restore keep their native paths.

Under `overlay/crates/zed/src/mods/`, `file_handlers.rs` checks the extension,
grant and worktree, then prepares a view. `files/local.rs` distinguishes
an inaccessible file from a readable file without a text snapshot.
For example, opening a binary PDF can start an approved viewer even when
`file.read()` cannot return text. See [file handlers](file-handlers.md).

## Follow an image request

`196-mod-images.patch` adds the SVG renderer dependency to the editor and
lockfile. In the overlay, `api/gpui-kit.js` requests an image through
`files.asset`. The native files module decodes the mod asset off the UI
thread and returns a key into the view’s image store. This API loads
[mod artwork](quickjs-ui.md#loading-images). It does not decode PDFs.

## Validate a change

Run `./dev/build.sh --strict` from the repository root to check the pinned
release, replay the stack and compile for the host platform. For a runtime
check, try a matching file with one approved handler, then close the tab,
remove the grant and reopen it to exercise native fallback.

[All mod documentation](../mods/index.md)
