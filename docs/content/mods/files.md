---
title: "Scoped files"
description: "Read, create and replace text files, load mod assets, use a picker and watch folders."
---

Read, create and replace text files, load mod assets, use a picker and watch folders.

## Scoped files

Import `files` from `"jeg"`. Declare each permission in the mod manifest and
approve it in `mod-permissions.json`. Call the promise methods from a click or
job. Each returns a command result. Check `ok` before using `value`.

| Permission | API and scope |
| --- | --- |
| `files.read` | `files.read(path)` reads local UTF-8 text. `files.asset(path)` reads text relative to this mod's directory. |
| `files.create` | `files.create(path, text)` creates a local UTF-8 file in an existing directory. An existing file returns `file_exists` and stays unchanged. |
| `files.write` | `files.write(path, expected, text)` replaces an existing local file if its current text exactly matches `expected`. A mismatch returns `stale_version`. |
| `files.remote_read` | `files.remoteRead(path)` opens indexed text through the active remote project. Dirty buffers, private files, ignored entries and external paths are unavailable. |
| `files.pick` | `files.pick()` selects a file and `files.pick(true)` selects a folder. Cancellation returns null. Native drop events include `paths` with this permission. |
| `files.watch` | `files.watch(cx, path, callback)` returns a cancellation function. Pass true as the fourth argument for a remote folder, which also requires `files.remote_read`. |

The named export `createTextFile(path, text)` from `"jeg"` requires the same
`files.create` grant and throws on failure. Creation and replacement require
separate grants.

Use slash-separated paths relative to the first visible worktree on the
requested machine. Use an empty string to watch its root. Absolute paths,
parent traversal and symlinks are rejected. Picker and drop paths retain
native spelling, including Windows and WSL prefixes. Selection gives no
additional access. Text is limited to 4 KiB and the command queue's JSON
limit also applies. Writes compare against disk, so save editor changes first.

A watch uses one of the view's eight job slots. It polls once a second,
delivers the initial folder snapshot and coalesces changes between polls.
The callback receives a command result mapping immediate child names to
size, modification time and directory flag. An error stops that watch.
Closing the view stops all watches. Check mode starts none. Folders with
more than 128 entries exceed the scan limit. Watches skip `.git`,
`node_modules` and `target`. Remote polling uses the project's current
index, so unexpanded or ignored folders can be incomplete.

Dropping paths onto a local terminal quotes them without pressing Enter.
For a remote terminal, confirm the copy of one local regular file up to
1 MiB into the first visible remote worktree. Jeg gives the copy a fresh
name and pastes the remote path only after the transfer succeeds.
Directories, symlinks and paths containing control characters are refused
for remote transfers.

[All mod documentation](../mods/index.md)
