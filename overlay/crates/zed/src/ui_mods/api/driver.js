import { begin } from "@jeg/host";
import Mod from "@jeg/main";

let view;
let callbacks = [];
let dragCallbacks = [];
let dragHandler;
let dirty = true;
const cx = Object.freeze({ notify() { dirty = true; } });

export function init(props, context) {
  begin(JSON.parse(context), undefined);
  view = new Mod();
  view.init?.(JSON.parse(props), cx);
  return typeof view.onDrag === "function";
}

export function render(context) {
  begin(JSON.parse(context), undefined);
  callbacks = [];
  dragCallbacks = [];
  dirty = false;
  let nodes = 0;

  function describe(element, depth) {
    if (++nodes > 512 || depth > 24) throw new Error("UI tree is too large");
    if (typeof element === "string" || typeof element === "number") {
      return String(element).slice(0, 4096);
    }

    const { column, children, key, spacing, padding, pointer, click, drag } = element;
    if (!Array.isArray(children) || children.length > 512) {
      throw new Error("Expected a GPUI element");
    }
    if (click !== undefined && (typeof click !== "function" || typeof key !== "string" || !key)) {
      throw new Error("Clickable elements need an id and a handler");
    }

    const callback = click === undefined ? undefined : callbacks.push(click) - 1;
    if (drag !== undefined && (typeof drag !== "function" || typeof key !== "string" || !key)) {
      throw new Error("Draggable elements need an id and a handler");
    }
    const dragCallback = drag === undefined ? undefined : dragCallbacks.push(drag) - 1;
    return {
      column, key, spacing, padding, pointer, callback, dragCallback,
      children: children.map(child => describe(child, depth + 1)),
    };
  }

  return encode(describe(view.render(cx), 0));
}

export function click(index, context) {
  const requests = [];
  begin(JSON.parse(context), requests);
  dirty = false;
  try {
    callbacks[index](Object.freeze({ type: "click" }), cx);
    return encode({ dirty, requests });
  } finally {
    begin(undefined, undefined);
  }
}

export function startDrag(index) {
  dragHandler = index == null ? view.onDrag.bind(view) : dragCallbacks[index];
}

export function drag(x, y, deltaX, deltaY, context) {
  begin(JSON.parse(context), undefined);
  dirty = false;
  try {
    const event = Object.freeze({ type: "drag", x, y, deltaX, deltaY });
    const accepted = dragHandler(event, cx) !== false;
    return encode({ dirty, accepted });
  } finally {
    begin(undefined, undefined);
  }
}

function encode(value) {
  const json = JSON.stringify(value);
  if (json.length > 65536) throw new Error("UI output is too large");
  return json;
}
