---
title: "Sharing layouts and mods"
description: "Publish a mod, package a layout recipe and review an import."
---

Publish a mod, package a layout recipe and review an import.

## Sharing layouts and mods

To list a mod in the [Marketplace](../marketplace.md), add the
[`jeg-community-mod`](https://github.com/topics/jeg-community-mod) topic to its public GitHub repository.
Jeg refreshes the listing when the docs build. The repository owner, name,
description, update date and latest default-branch commit come from GitHub.
For a cover, put `cover.png`, `cover.webp`, `cover.jpg`, `cover.jpeg` or
`preview.png` at the repository root. The first matching file wins.
A listing does not imply review or approval by Jeg.

Assemble a clean distribution folder. Include only files you intend to
share. Export includes every file under the listed mods, including assets.
Keep credentials, personal state, grant files and machine profiles out of it.

```text
review-kit/
  package.json
  RECIPE.md
  preview.png
  keys.json
  layouts/review.json
  mods/notes/mod.json
  mods/notes/main.js
  mods/notes/icon.txt
```

Use this format for `package.json`. The two ID lists declare the complete
set of bundled dependencies. Include at least one layout or mod. Each ID
uses 1–64 lowercase ASCII letters, digits or hyphens. List any files,
network destinations, processes and other host changes under `effects`.
Use an empty array when none apply.

```json
{
  "version": 1, "id": "review-kit",
  "mods": ["notes"], "layouts": ["review"],
  "effects": ["Read the bundled icon using files.asset"]
}
```

Use the normal layout and mod formats. Include a plain-text `RECIPE.md`
with the following sections.

- **Look** describes colors, typography, spacing and theme.
- **Interactions** describes clicks, focus, shortcuts and overlays.
- **Node tree** lists the root, child IDs, sizing and mod slots.
- **APIs** names requested permissions and why each is needed.
- **External programs** lists commands, arguments, working directories,
  network endpoints and file access.
- **Assumptions** lists supported hosts and required local configuration.
- **Acceptance checks** gives reproducible steps and expected results.

Both `preview.png` and `keys.json` are optional. Capture a preview using
`jeg screenshot ./review-kit/preview.png` where supported. Inspect it
for sensitive content before sharing. Suggest single keystrokes that deliver commands to bundled mods. A flat
map applies globally.

```json
{"f8":{"mod":"notes","command":"jump","args":{"line":12}}}
```

```sh
jeg mod export ./review-kit ./review-kit.jeg
jeg mod review ./review-kit.jeg
jeg mod preview ./review-kit.jeg ./inspect.png
jeg mod install ./review-kit.jeg
jeg mod uninstall review-kit
```

A guide-style `keys.json` can group bindings under `global`, `terminal`,
`layout:<id>` or `mod:<id>`. Use bundled IDs. The importer expands
`mod.command` strings and updates section names and targets after
collisions. Host commands and terminal input are unsupported.

```json
{"global":{"f8":"notes.jump"},"layout:review":{"f9":"notes.show"}}
```

Review, preview and install also accept the folder directly. Pass
`--profile DATA_DIR` to use an existing profile's config directory.
Export and preview require new output files. The local archive is a JSON
array of pairs containing a relative path and an array of byte values.
The limit is 16 MiB for the serialized archive or total folder contents,
512 entries and ten directory levels. Use portable ASCII filenames with
letters, digits, dots, underscores or hyphens. Hidden files, links,
absolute paths and parent traversal are rejected. Preview checks the PNG
signature and copies the bytes without displaying or executing them.

Review reads metadata without running scripts. Check the ID mapping,
manifest requests, key suggestions and author-declared effects. Treat the
recipe and effects as unverified claims. Inspect the scripts before trusting
them. Installation prompts before running the offline mod checks in QuickJS,
which provides no OS sandbox. The installer validates layouts, stages and
checks all mods, and asks separately about keys and each conflicting
binding. Global keys can shadow native shortcuts. Type `yes` to approve.

Collisions receive a numeric suffix, including IDs with leftover grants.
Use structured references in layout props and key arguments, for example
`{"mod":"notes","layout":"review","selfOverlay":"notes","asset":"mods/notes/icon.txt"}`.
These fields follow the renamed IDs. JavaScript stays unchanged. Use
relative imports, mod-relative asset paths and same-mod overlay calls in
code. The installer never supplies grants or effect profiles. Approve each
installed mod under its final ID and select the layout yourself.

Keep the private originals in `.packages/<package-id>` for uninstall.
Uninstall removes unchanged package files, keeps modified mod directories
and layouts, and restores prior keys only if the merged file still matches.
It leaves grants, saved state and stock layouts alone. A second install
with the same package ID requires uninstalling the first copy.

### Importing a shared recipe

A guide folder can omit `package.json`. Its name supplies the package ID.
Jeg infers dependencies from `layouts/<id>.json` and `mods/<id>/mod.json`.
A mod-only folder works too. The older top-level `layout.json` takes the
folder name as its ID. Export records the inferred manifest and marks
effects undeclared. Layouts can reference shipped chrome slots,
`jeg-chrome` and `project-health` without bundling them.

Find public recipes through the GitHub topics [jeg-layout](https://github.com/topics/jeg-layout)
and [jeg-mod](https://github.com/topics/jeg-mod). Select a repository root
or a folder under a single-component branch, tag or commit. Review,
preview, export and install accept the same HTTPS URL. Export once to
review and install the same snapshot even if the branch changes.

```sh
jeg mod export https://github.com/OWNER/REPO/tree/main/review-kit ./kit.jeg
jeg mod review ./kit.jeg
jeg mod preview ./kit.jeg ./preview.png
jeg mod install ./kit.jeg
```

GitHub import requires `curl` on PATH. It requests the public repository
tree and one blob per selected file without credentials. GitHub rate
limits, incomplete trees and failed downloads stop the import before
staging. Review and preview run no mod code. Installation uses the local
approval prompts and leaves the active layout unchanged.

[All mod documentation](../mods/index.md)
