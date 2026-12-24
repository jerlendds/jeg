---
title: "Native controls"
description: "Keep editor, text input and Markdown state across renders and interpret selection offsets."
---

Keep editor, text input and Markdown state across renders and interpret selection offsets.

## Native controls

Create a handle once per view. Each call to `render()` places its native widget
in the current tree. Keeping the handle mounted preserves focus, undo history,
and selection while you change wrapping or automatic indentation.

```js
import { View, v_flex, button, checkbox, editor, markdown } from "gpui-kit";

export default class Notes extends View {
  init(props) {
    this.wrap = true;
    this.field = editor(props.text ?? "", { language: "Rust" });
    this.preview = markdown("**café**", {
      highlights: [{ start: 2, end: 6 }],
      onSelectionChange: (range, cx) => {
        this.range = range;
        cx.notify();
      },
    });
  }
  render() {
    return v_flex()
      .child(button("edit", "Edit", (_, cx) => this.field.focus(cx)))
      .child(button("done", "Done", (_, cx) => this.field.blur(cx)))
      .child(checkbox("wrap", this.wrap, (checked, cx) => {
        this.wrap = checked;
        cx.notify();
      }))
      .child(this.field.render({ wrap: this.wrap, autoIndent: true }).h(240))
      .child(this.preview.render())
      .child(this.range ? JSON.stringify(this.range) : "Select Markdown text");
  }
}
```

- `button` has no default background. `toggle` and `checkbox` take the current
  boolean and report the next value. Store it and call `cx.notify()` to rerender.
- Use `input` for one line and `textarea` for several. Read `handle.value`
  or supply `onChange(value, cx)`. Call `blur(cx)` to return focus to the
  containing mod surface. Remove a handle from the tree when calling
  `release(cx)`. Further calls throw. Unmounting clears selection and pending focus requests. Remounting restores
  the text without reclaiming focus.
- `code(text, options)` is read-only. Choose `editor` explicitly for editing.
  Both accept a language name or extension, default to line numbers, and
  support `lineNumbers`, `folded`, `wrap` and `autoIndent`. These are local
  buffers. Passing a path displays the path itself. Supply file content via
  props to display it. The widgets never open or save files.
- `markdown` keeps HTML literal by default. Set `parseHtml: true` to use
  native Markdown HTML support. Links are inert. Highlights are sorted,
  non-overlapping ranges (up to 1,024). Both highlights and `selection`
  use half-open UTF-16 code unit offsets in the source including markup.
  Use `source.slice(start, end)`. An emoji such as 🦀 takes two units.
  Combining marks count separately. A cleared Markdown selection reports
  `null`. Highlight endpoints must not split a surrogate pair.
- Mount each handle at most once, with up to 32 per view. Text counts toward
  the existing 256 KiB serialized tree limit.

For access to a workspace buffer, use the [active editor API](editor.md).

[All mod documentation](../mods/index.md)
