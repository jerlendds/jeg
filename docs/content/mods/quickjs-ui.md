---
title: "QuickJS UI API"
description: "Compose native GPUI elements, handle input, scroll lists and reuse rendered sections."
---

Compose native GPUI elements, handle input, scroll lists and reuse rendered sections.

Import view and element builders from `gpui-kit`. Each call to `render(cx)`
returns the tree for this copy of the view. Update instance state in an
event handler and call `cx.notify()` to request a new render.

```js
import { View, div } from "gpui-kit";

export default class Greeting extends View {
  render() {
    return div().p(12).child("Hello from Jeg");
  }
}
```

See [installation](getting-started.md) for the manifest and [native controls](controls.md)
for stateful widgets.

## Native motion

Use one animation per element. Nest elements to combine effects.

```js
import { div, icon, h_flex } from "gpui-kit";

h_flex().gap(8)
  .child(icon("rotate_cw").spin(2))
  .child(div().textFrames(["Saving.", "Saving..", "Saving..."], 300))
  .child(div().h(4).bg("#5b8def").loop("w", 8, 64, 1200))
  .transition("opacity", 0, 1, 200);
```

`textFrames` appends the current string after the other children. Supply 2–128
strings of at most 4096 UTF-8 bytes each. The interval is per frame. `spin`
takes 1–60 whole **seconds** per turn and defaults to one second. All other
timings take 16–60000 whole **milliseconds**.

`loop` makes a round trip in the specified time. `transition` runs once on
mount and restarts when its range, property or duration changes. Both accept
`opacity` (0–1), `w` and `h` (0–10000 logical pixels), or `left`, `right`,
`top` and `bottom` (−10000 to 10000 logical pixels). Geometry participates
in layout so the clickable area follows the element.

GPUI advances the cached tree without calling JavaScript on each frame.
Hidden or closed views stop animating. Reload creates a new timeline.
With reduced motion, icons stay still, text and loops show their first
value, and transitions show their final value.

## Styling and drawing

Elements take GPUI-like setters for size, flex alignment, position, padding,
borders, color and text. Lengths are logical pixels; sizes and positions also
accept a share of the parent, such as `"50%"`. Colors are `#rrggbb` or
`#rrggbbaa`. `icon(name)` shows an editor icon, and `.tooltip(text)` works on
any element with an `.id(...)`.

`canvas(width, height)` draws many shapes as one element. Its coordinates
stretch to fill the element, while strokes and dots keep their pixel size:

```js
import { canvas } from "gpui-kit";

canvas(100, 100).w("100%").h(120)
  .area([0, 100, 0, 60, 50, 20, 100, 40, 100, 100], "#5b8def80")
  .line([0, 60, 50, 20, 100, 40], "#ffffff", { width: 1.5 })
  .dot(100, 40, 4, "#ffffff")
```

Define `onKey({ key }, cx)` on the view class to handle unmodified keys while
the view has focus. Tab, Enter and Space always operate buttons. `cx.now` is
the current time in milliseconds. A modal, tab or split can close itself with
`run("view.close")`, which needs no grant.

Each live view owns a QuickJS VM on its own background thread in the editor
process. While a render is running, the window keeps displaying the last
validated tree. Events run in order, and clicks use the handlers for the tree
you saw. Multiple requests to redraw during one turn become a single redraw.
A worker call has a 100 ms deadline. One render can describe up to 2,048
elements and 256 KiB of output.

## Reusing unchanged sections

Import `memo` from `gpui-kit` to skip rebuilding a section whose inputs are
unchanged. For example, keep a revision counter on the view and increment
it whenever the summary or its theme changes.

```js
return div()
  .child(memo("summary", this.revision, () => this.buildSummary()))
  .child(this.buildStatus(cx.now));
```

Use a unique string key per view and render. Jeg compares revisions with
`Object.is` and forgets keys absent from a render. Treat a cached element as
immutable. Include all inputs in the revision, including values captured by
handlers. Read subscribed host state outside the builder so the view continues
to receive invalidations. The worker still validates the entire output.

## Elements and scrolling

Use `h_flex().children([a, b]).when(selected, el => el.bg("#334455"))` to
build a row. Give interactive elements stable IDs. Use `.focusable()` for
keyboard focus and `.hover_bg()`, `.active_bg()` and `.focus_bg()` for state
colors. `asset(width, height, pixels)` draws up to 64 × 64 row-major hex
colors. It accepts no paths or URLs. The render output limit still applies.

Register `.on(name, (event, cx) => …)` for left-button `mouse_down` and
`mouse_up`, `mouse_move`, `hover` (inside), `key_down` and `key_up` (key),
same-view `drop`, `wheel` (`deltaX`, `deltaY`, and boolean flags for `control`,
`shift`, `alt`, `platform` (Command, Windows, or Super), and `function` (Fn)), `pinch` (fractional delta),
and `size` (width and height). Positions are window-relative logical pixels.
A view can register 512 callbacks per render. The host drops excess element
events above 240 per second. Pass a second callback to `.onDrag(move, end)`
to receive `drag_end` on release anywhere in the window or `drag_cancel`
on Escape or window deactivation. Title bars use the view's `onDragEnd`.

Keep a scroll handle on the view. Use `.track_scroll(handle)` on a sized
container or pass it to a fixed-height virtual list.

```js
import { View, ScrollHandle, uniform_list, div } from "gpui-kit";

export default class Rows extends View {
  rows = new ScrollHandle("results");
  render() {
    return uniform_list(this.rows, 10000, 24, 240, i => div().child("Row " + i));
  }
}
```

Only intersecting rows run. Both list functions accept an optional final
revision after the row builder. For example, pass
`uniform_list(this.rows, count, 24, 240, i => this.row(i), this.revision)`.
When the revision stays the same, only rows entering the viewport call the
builder. Change it when content, ordering, or captured values change. Omit
the revision to rebuild every visible row on each render.

For a changing history, pass options after the revision. Use `undefined`
for the shared revision if each item has its own revision.

```js
return uniform_list(this.rows, history.length, 80, 400,
  i => this.renderUsage(history[i]), undefined, {
    axis: "x",
    overscan: 2,
    key: i => String(history[i].id),
    itemRevision: i => history[i].revision,
  }).h(48);
```

Here the item width is 80 and the viewport width is 400 logical pixels.
The default axis is `"y"`. Overscan defaults to zero and adds up to the
specified number of items on each side, with a total limit of 256 items.
Keys default to indices. Supply unique nonempty strings up to 252 UTF-16
code units to reuse items across reordering. Either revision changing
rebuilds the item. Include any captured callback state, including the
index if used, in the revisions. Items leaving the range are evicted.
The same options work with `virtual_list`. On the horizontal axis,
`RowHeights` holds item widths.

`virtual_list` accepts the same arguments as
`uniform_list` or a variable-height index. Import `RowHeights` from
`gpui-kit` and store `new RowHeights([24, 48, 32])` on the view as
`this.heights`. Call `virtual_list(this.rows, this.heights, 60, i => String(i))`.
Rebuild the index when heights change. Each height must be 1–10,000 logical
pixels. A variable-height viewport may intersect at most 256 rows.
Each list accepts up to 100,000 rows, 8 million logical pixels of content
and a positive viewport up to 10,000 logical pixels tall. Fixed-height
viewports may span at most 255 row heights. Use up to 64
distinct scroll IDs per view. `handle.metrics()` gives the last render's
positive offsets x and y, maxX, maxY, width and height, initially zero.
Call `handle.scrollTo(x, y)` or `handle.scrollToItem(index)` and then
`cx.notify()` to apply a request on the next render. Indices start at zero.

### Control method matrix

| Guide operation | Jeg API and behavior |
| --- | --- |
| Nested gestures | Use `.on_mouse_down(button, handler)` and `.on_mouse_up(button, handler)` with left, middle, right, back or forward. Chain `.stop_propagation()` on the child to consume its handled events before worker dispatch. |
| Observe a drag | `.on_window_mouse_move(handler)` and `.on_window_mouse_up(button, handler)` observe capture without consuming events. Read `local_position` and the move's `pressed_button`. |
| Other listeners | `.on_hover` receives a boolean and context. `.on_key_down`, `.on_key_up`, `.on_mouse_move`, `.on_scroll_wheel`, `.on_pinch`, `.on_drop` and `.on_size_change` receive an event and context. |
| Keyboard focus | Save `cx.focus_handle()` in init, attach with `.track_focus(handle)` and call `handle.focus()` outside render. Each request applies once while mounted. |
| Scroll position | `ScrollHandle.new()` is available from either kit. Use `scroll_to(x, y)` or `scroll_to_item(index)`, then notify. Read `offset()`, `content_size()` and `viewport_size()` from the last layout. Up to 64 handles including hidden ones are retained. |
| Terminal drop | `.id("file").drag_paths([absolutePath], { on: machine })` accepts up to 16 paths totaling 4096 bytes. Omit the machine for local files. A remote project ID such as `remote-17` must match the target. Local-to-remote copies require confirmation. |
| Text fields | Keep `input`, `textarea` or `editor` state and call `render()` each frame. Selections and Markdown highlights use JavaScript string indices. |
| Approved images | In a click or job, await `image("logo.png")` or `svg("icon.svg")` from `gpui-kit`, retain the element and notify. Requires `files.read` for the mod's own files. PNG, JPEG (jpg or jpeg), WebP, GIF (first frame), BMP and SVG load at intrinsic size without a mod-specific byte or dimension cap. Use `.w(640).h(480)` to fit the image inside a box. External SVG resources are disabled. Images stay in native memory until replaced at the same path or the view unloads. Failures return a diagnostic element. |

## Mouse cursors

Use `.cursor(style)` on a `gpui-kit` element to set its native mouse cursor.
Clickable elements use `pointer` unless you choose another style. Use
`default` for the arrow. The existing `.cursor_pointer()` shorthand still works.

- Selection and text use `default`, `pointer`, `crosshair`, `text` or `vertical-text`.
- Drag and action feedback use `grab`, `grabbing`, `copy`, `alias`, `not-allowed` or `context-menu`.
- Resize handles use `n-resize`, `s-resize`, `e-resize`, `w-resize`, `ns-resize`,
  `ew-resize`, `nwse-resize`, `nesw-resize`, `col-resize` or `row-resize`.

To change the cursor from a dispatch, update view state and call
`cx.notify()`. GPUI applies the cursor over the element on the next render.

```js
render() {
  return div().id("handle").child("Drag")
    .cursor(this.held ? "grabbing" : "grab")
    .on_mouse_down("left", (_, cx) => { this.held = true; cx.notify(); })
    .on_window_mouse_up("left", (_, cx) => {
      if (this.held) { this.held = false; cx.notify(); }
    });
}
```

## Drag events

Add `.onDrag(handler)` to any element with an `.id(...)` to handle a left-button
drag. For example:

```js
div().id("drag-target").child("Drag me").onDrag((event, cx) => {
  this.offset = event.deltaX;
  cx.notify();
});
```

A drag event carries the pointer's window coordinates (`x`, `y`) and the
distance from the start of the drag (`deltaX`, `deltaY`), in logical pixels.
An element handler doesn't move the element automatically. To make an overlay
title bar draggable, define `onDrag(event, cx)` on the view class itself, as
Project Health does. The host moves the pane and keeps it in the window; return
`false` from the handler to reject a move. The **Close** button isn't a drag handle.

## Loading images

Request `files.read` in the manifest and grant it locally. Put `logo.png`
beside `main.js`. Load it once from a job and keep the element on the view.

```js
import { View, div, image } from "gpui-kit";

export default class Logo extends View {
  init(_props, cx) {
    cx.task((job) => {
      const loading = image("logo.png");
      job.spawn(async (task) => {
        const logo = await loading;
        if (task.cancelled) return;
        this.logo = logo;
        task.notify();
      });
    });
  }

  render() {
    return div().child(this.logo ?? "Loading…");
  }
}
```

The helper returns an element with a diagnostic if loading fails.
For user-selected files, see [file handlers](file-handlers.md).

[All mod documentation](../mods/index.md)
