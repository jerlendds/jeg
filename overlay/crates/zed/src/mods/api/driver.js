export { enqueue } from "@jeg/queue";
import { disposeControls, finishControls } from "@jeg/controls";
import { updateMetrics, withCache } from "@jeg/elements";
import { setProps } from "@jeg/host";
import { scope, close as closeView, setChecking, fireJob } from "@jeg/scope";
export { pending } from "@jeg/scope";
export { complete } from "@jeg/host";
import Mod from "@jeg/main";

let view;
let callbacks = [];
let dragCallbacks = [];
let previousCallbacks, previousDrags;
let dragHandler, dragEnd;

export function init(props, context, checking) {
  setChecking(checking);
  setProps(props);
  scope(context, "init", cx => {
    view = new Mod();
    return view.init?.(JSON.parse(props), cx);
  });
  return (typeof view.onDrag === "function" ? 1 : 0) | (typeof view.onKey === "function" ? 2 : 0);
}

const MAX_NODES = 2048;
const MAX_JSON = 256 * 1024;

export function render(context, metrics = "{}") {
  updateMetrics(metrics);
  const handles = new Set();
  previousCallbacks = callbacks;
  previousDrags = dragCallbacks;
  callbacks = [];
  dragCallbacks = [];
  let nodes = 0, dragEnds = 0;
  const controls = new Set();

  function describe(element, depth) {
    if (++nodes > MAX_NODES || depth > 24) throw new Error("UI tree is too large");
    if (typeof element === "string" || typeof element === "number") {
      return String(element).slice(0, 4096);
    }

    const { column, items, key, spacing, padding, pointer, click, drag, style, motion, drawing, glyph, hint } = element;
    const { events, focusTarget, scroll, extent, rowTop } = element;
    if ((events || focusTarget || scroll) && !key) throw new Error("Interactive elements need an id");
    if (scroll && (handles.has(key) || handles.size >= 64 || key !== scroll.id)) throw new Error("Invalid or duplicate scroll id");
    if (scroll) handles.add(key);
    const children = element.rows ? element.rows() : items;
    const target = scroll?.target;
    if (scroll) scroll.target = undefined;
    const listeners = {};
    for (const [name, handler] of Object.entries(events ?? {})) {
      if (typeof handler !== "function") throw new TypeError("Expected event handler");
      listeners[name] = callbacks.push(handler) - 1;
    }
    if (!Array.isArray(children) || children.length > MAX_NODES) {
      throw new Error("Expected a GPUI element");
    }
    if (click !== undefined && (typeof click !== "function" || typeof key !== "string" || !key)) {
      throw new Error("Clickable elements need an id and a handler");
    }

    const callback = click === undefined ? undefined : callbacks.push(click) - 1;
    if (hint !== undefined && (typeof key !== "string" || !key)) {
      throw new Error("Elements with a tooltip need an id");
    }
    if (drag !== undefined && (typeof drag !== "function" || typeof key !== "string" || !key)) {
      throw new Error("Draggable elements need an id and a handler");
    }
    if (element.dragEnd !== undefined && typeof element.dragEnd !== "function")
      throw new TypeError("Expected drag completion handler");
    const dragCallback = drag === undefined ? undefined : dragCallbacks.push([drag, element.dragEnd]) - 1;
    const control = element.describeControl?.(callbacks);
    if (control && (controls.has(control.id) || controls.size >= 32)) throw new Error("Duplicate or excess control");
    if (control) controls.add(control.id);
    if (drag && element.dragEnd) dragEnds++;
    if (callbacks.length + dragCallbacks.length + dragEnds > 512) throw new Error("Too many callbacks");
    return {
      bindings: { listeners, focusTarget, scroll: !!scroll, target, extent, rowTop },
      control, widget: element.widget, checked: element.checked,
      column, key, spacing, padding, pointer, callback, dragCallback, style, motion, drawing, glyph, hint,
      children: children.map(child => describe(child, depth + 1)),
    };
  }

  const tree = scope(context, "render", cx => withCache(() => encode(describe(view.render(cx), 0))));
  finishControls(controls);
  return tree;
}

export function click(index, context, payload = '{"type":"click"}', previous = false) {
  const requests = [];
  const callback = index == null ? dragEnd : (previous ? previousCallbacks : callbacks)[index];
  if (index == null) dragEnd = dragHandler = undefined;
  scope(context, "event", cx => callback?.(Object.freeze(JSON.parse(payload)), cx), requests);
  return encode(requests);
}

export function key(name, context) {
  if (typeof view.onKey !== "function") return "null";
  const requests = [];
  scope(context, "event", cx => view.onKey(Object.freeze({ type: "key", key: name }), cx), requests);
  return encode(requests);
}

export function fire(id, context) {
  const requests = [];
  fireJob(id, context, requests);
  return encode(requests);
}

export function startDrag(index, previous = false) {
  [dragHandler, dragEnd] = index == null ? [view.onDrag.bind(view), view.onDragEnd?.bind(view)] : (previous ? previousDrags : dragCallbacks)[index];
}

export function drag(x, y, deltaX, deltaY, context) {
  return scope(context, "drag", cx => {
    const event = Object.freeze({ type: "drag", x, y, deltaX, deltaY });
    return dragHandler(event, cx) !== false;
  });
}

export function close() {
  disposeControls();
  closeView(view);
}

function encode(value) {
  const json = JSON.stringify(value);
  if (json.length > MAX_JSON) throw new Error("UI output is too large");
  return json;
}
