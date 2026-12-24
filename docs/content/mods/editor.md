---
title: "Active editor API"
description: "Read selections, edit source and add color hints with the color picker example."
---

Read selections, edit source and add color hints with the color picker example.

## Active source editor

The optional [color picker example](https://github.com/jerlendds/jeg/tree/main/overlay/crates/zed/src/mods/color-picker)
lives in the source repository. To install it manually, copy `main.js`,
`colors.js` and `mod.json` into a new `mods/color-picker/` directory.
Review them and run `jeg mod check path/to/mods/color-picker`. After switching
to a build with editor support, merge this entry into `mod-permissions.json`.

```json
{
  "color-picker": [
    "editor.background", "editor.read", "editor.decorate",
    "editor.write", "workspace.open_view"
  ]
}
```

Open a source file and click the square or the literal. For example, in a
Markdown source buffer try this fenced block.

````markdown
```css
.a {
  color: #ffffff;
}
```
````

Adjust saturation and brightness in the square, opacity in the middle bar and
hue on the right. Apply commits one edit. Escape, Cancel and an outside click
dismiss the popup. Undo and redo use the editor history. The scanner recognizes
short and long hex colors with optional alpha and RGB/HSL functions. It works
on source text across languages, so selectors and ordinary strings can match.
Only the active single-buffer editor gets decorations. A native document-color
swatch at the same offset returns when the mod clears its decorations.

### Writing an editor mod

Declare and approve `editor.read`. Add `editor.background` to start a copy
with `props().editorBackground` in each workspace. From a job or event,
call `commands.call("editor.visible")`. On success its value contains
`editor`, `version`, `readOnly`, `start`, `end`, and `text`. Visible source
spans have a 64 KiB limit. Native source offsets count **UTF-8 bytes** from
the start of the document. Ranges exclude the end. Embedded native controls
use UTF-16 code units.

- With `editor.decorate`, send `editor.decorate` with the returned editor ID
  and version plus `swatches: [{offset, end, color}]`. Supply up to 512
  entries using #rrggbb or #rrggbbaa. Omit end for widget-only clicks.
  An empty list clears this copy's decorations.
- With `editor.write`, send `editor.replace` with editor, version, start,
  end and text. Treat any stale result as a reason to read again. Never
  replay old offsets against a newer version.
- Implement `onCommand({command, args}, cx)` for event-driven updates or
  consume the standard queue. After a visible read, `editor.changed`
  reports the editor ID and reason (document, scroll, viewport, focus, file,
  capability, active or closed). A click sends `editor.swatch` with editor,
  version, index, offset and window coordinates x and y. A popup needs
  `workspace.open_view`. Use `openOverlay({kind:"popup", at:[x,y], props})`
  and `closeOverlay(props().overlay)` from the popup. Element mouse listeners
  receive localX, localY, width and height in pixels.

[All mod documentation](../mods/index.md)
