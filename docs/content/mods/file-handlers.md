---
title: "Read-only file handlers"
description: "Associate an extension with a viewer and handle binary files without a text snapshot."
---

Associate an extension with a viewer and handle binary files without a text snapshot.

## Read-only file handlers

A local mod can open matching files in workspace tabs. To try the example,
copy the repository's `examples/csv-viewer/` directory into `mods/csv-viewer/`
and add `"csv-viewer": ["files.handle"]` to `mod-permissions.json`.
Open a small CSV or TSV file from the project panel or file finder.

Declare the association in `mod.json`. Jeg checks the last extension without
regard to ASCII case. Omit the leading dot. Each mod can declare up to 16
rules with 1–16 extensions each. Extensions can contain 1–32 ASCII letters,
digits, underscores or hyphens.

```json
{
  "name": "CSV Viewer",
  "permissions": ["files.handle"],
  "file_handlers": [{ "extensions": ["csv", "tsv"] }]
}
```

Import `file` from `"jeg"`. During initialization, `file.current()` returns
`name`, `extension`, worktree-relative `path`, `worktreeId`, `remote` (false)
and `readOnly` (true). It returns null in ordinary views and during manifest
checks. Handle that case so the mod can load before a file opens.

```js
import { View, div } from "gpui-kit";
import { file } from "jeg";

export default class Preview extends View {
  async init() {
    if (file.current()) this.text = await file.read();
  }

  render() {
    return div().p(12).child(this.text ?? "Open a matching file.");
  }
}
```

`file.read()` resolves to the selected file's original UTF-8 text and rejects
outside a file view. It takes no path. The grant allows a mod to receive the
contents of **every matching file you open**, including previews. It grants
no general file reads or writes. Close and reopen the tab to refresh its
snapshot after external edits.

The project panel, file finder and workspace file-open flow support handlers.
Only indexed regular files in visible local worktrees qualify. Symlinks
use native opening. For files over 4 KiB, invalid UTF-8 or text containing
NUL, the viewer still receives metadata through `file.current()`, but
`file.read()` rejects. A PDF viewer can use the path without reading text.
Jeg also uses native opening if multiple approved mods match, the viewer
cannot start or the view limit is reached. To return to native opening,
remove the grant and close the viewer tab before reopening the file.

## Trash a file in Explorer

Explorer handles Trash and Delete directly. Confirming removal closes the
matching viewer and cancels a pending open, including a split preview.
Cancelling the confirmation leaves the viewer alone. Restoring a trashed
file with Undo lets you open it again.

## Open a binary PDF

Use `"file_handlers": [{ "extensions": ["pdf"] }]` in a manifest with
`files.handle`. Grant that permission to the mod ID. This minimal viewer
shows which file reached the handler without calling `file.read()`.

```js
import { View, div } from "gpui-kit";
import { file } from "jeg";

export default class PdfInfo extends View {
  render() {
    return div().p(12).child(file.current()?.path ?? "Open a PDF");
  }
}
```

The path is relative to the selected worktree. The handler API exposes
metadata and optional text only. It has no API for raw bytes or PDF
rendering. The separate [scoped files API](files.md) also limits text reads.

[All mod documentation](../mods/index.md)
