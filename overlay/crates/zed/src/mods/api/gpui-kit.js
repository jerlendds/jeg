export { memo } from "@jeg/elements";
import { list, RowHeights, ScrollHandle } from "@jeg/elements";
export { RowHeights, ScrollHandle };
export function uniform_list(...args) { return list(div, ...args); }
export function virtual_list(handle, count, ...args) {
  if (count instanceof RowHeights) return list(div, handle, count.length, count, ...args);
  return uniform_list(handle, count, ...args);
}

export class View {}

const isFinite = Number.isFinite;
const HEX = "0123456789abcdefABCDEF";

function number(value, name) {
  if (typeof value !== "number" || !isFinite(value)) throw new TypeError(`${name} expects a finite number`);
  return value;
}

function size(value, name) {
  if (typeof value === "string" && value.endsWith("%")) {
    return { fraction: number(Number(value.slice(0, -1)), name) / 100 };
  }
  return number(value, name);
}

function color(value, name) {
  const valid = typeof value === "string" && value[0] === "#" && (value.length === 7 || value.length === 9);
  for (let i = 1; valid && i < value.length; i++) {
    if (!HEX.includes(value[i])) return color(undefined, name);
  }
  if (!valid) throw new TypeError(`${name} expects a color such as "#5b8def" or "#5b8def80"`);
  return value;
}

function points(value, name) {
  if (!Array.isArray(value) || value.length % 2) throw new TypeError(`${name} expects [x, y, x, y, …]`);
  return value.map(item => number(item, name));
}

// The embedded QuickJS runtime has no RegExp support.
function validDragPath(path) {
  if (typeof path !== "string" || !path || path.length > 4096) return false;
  const drive = path.charCodeAt(0) | 32;
  if (!path.startsWith("/") && !(drive >= 97 && drive <= 122 && path[1] === ":" &&
      (path[2] === "/" || path[2] === "\\"))) return false;
  for (const ch of path) {
    const code = ch.codePointAt(0);
    if (code < 32 || (code >= 127 && code <= 159)) return false;
  }
  return true;
}

const cursors = [
  "default", "pointer", "text", "vertical-text", "crosshair",
  "grab", "grabbing", "not-allowed", "alias", "copy",
  "context-menu", "w-resize", "e-resize", "n-resize", "s-resize",
  "ew-resize", "ns-resize", "nwse-resize", "nesw-resize", "col-resize",
  "row-resize",
];

class Element {
  constructor(column = false) {
    this.column = column;
    this.items = [];
  }

  id(id) { this.key = id; return this; }
  gap(pixels) { this.spacing = pixels; return this; }
  p(pixels) { this.padding = pixels; return this; }
  cursor(style) {
    if (!cursors.includes(style)) throw new TypeError("Unsupported cursor style");
    this.cursorStyle = style;
    return this;
  }
  cursor_pointer() { return this.cursor("pointer"); }
  child(value) { this.items.push(value); return this; }
  children(values) { for (const value of values) this.child(value); return this; }
  when(condition, build) { return condition ? build(this) ?? this : this; }
  track_focus(handle) {
    if (!Number.isSafeInteger(handle?.id) || !Number.isSafeInteger(handle.revision))
      throw new TypeError("Expected a focus handle");
    this.focusHandle = handle;
    this.key ??= "focus-" + handle.id;
    return this.focusable();
  }
  stop_propagation() { this.stop = true; return this; }
  drag_paths(paths, { on = null } = {}) {
    if (on != null && on !== "local" && (typeof on !== "string" ||
        !on.startsWith("remote-") || on.length <= 7 || on.length > 27 ||
        [...on.slice(7)].some(c => c < "0" || c > "9")))
      throw new Error("Expected a project machine id");
    this.machine = on === "local" ? null : on;
    if (!Array.isArray(paths) || !paths.length || paths.length > 16 || !paths.every(validDragPath))
      throw new TypeError("Expected absolute paths without control characters");
    this.paths = [...paths];
    return this;
  }
  on_window_mouse_move(handler) { return this.on("window_mouse_move", handler); }
  on_window_mouse_up(button, handler) { this.windowUp = button; return this.on("window_mouse_up", handler); }
  on_mouse_down(button, handler) { this.down = button; return this.on("mouse_down", handler); }
  on_mouse_up(button, handler) { this.up = button; return this.on("mouse_up", handler); }
  on_hover(handler) { return this.on("hover", (e, cx) => handler(e.inside, cx)); }
  focusable() { this.focusTarget = true; return this; }
  track_scroll(handle) {
    if (!(handle instanceof ScrollHandle)) throw new TypeError("Expected a ScrollHandle");
    this.scroll = handle;
    return this.id(handle.id);
  }
  on(type, handler) { (this.events ??= {})[type] = handler; return this; }
  on_click(handler) { this.click = handler; return this; }
  onDrag(handler, end) { this.drag = handler; this.dragEnd = end; return this; }

  set(name, value) { (this.style ??= {})[name] = value; return this; }

  px(value) { return this.pl(value).pr(value); }
  py(value) { return this.pt(value).pb(value); }
  border(value) { return this.border_t(value).border_r(value).border_b(value).border_l(value); }
  flex_1() { return this.set("grow", true); }
  flex_none() { return this.set("fixed", true); }
  absolute() { return this.set("absolute", true); }
  items_start() { return this.set("align", "start"); }
  items_center() { return this.set("align", "center"); }
  items_end() { return this.set("align", "end"); }
  items_baseline() { return this.set("align", "baseline"); }
  justify_start() { return this.set("justify", "start"); }
  justify_center() { return this.set("justify", "center"); }
  justify_end() { return this.set("justify", "end"); }
  justify_between() { return this.set("justify", "between"); }
  font_mono() { return this.set("mono", true); }
  truncate() { return this.set("truncate", true); }
  whitespace_nowrap() { return this.set("nowrap", true); }
  overflow_hidden() { return this.set("clip", true); }

  textFrames(frames, ms) {
    if (!Array.isArray(frames) || frames.length < 2 || frames.length > 128)
      throw new TypeError("Expected 2–128 text frames");
    const snapshot = [];
    for (const frame of frames) {
      if (typeof frame !== "string") throw new TypeError("Expected a text frame");
      // QuickJS has no TextEncoder. Match Rust's UTF-8 byte limit.
      let bytes = 0;
      for (const character of frame) {
        const code = character.codePointAt(0);
        if (code >= 0xd800 && code <= 0xdfff) throw new TypeError("Invalid Unicode in text frame");
        bytes += code < 0x80 ? 1 : code < 0x800 ? 2 : code < 0x10000 ? 3 : 4;
        if (bytes > 4096) throw new RangeError("Text frame exceeds 4096 UTF-8 bytes");
      }
      snapshot.push(frame);
    }
    return this.animate({ kind: "frames", frames: snapshot, ms });
  }
  spin(seconds = 1) {
    if (!this.glyph || !Number.isInteger(seconds) || seconds < 1 || seconds > 60)
      throw new TypeError("spin expects an icon and 1–60 whole seconds");
    return this.animate({ kind: "spin", seconds });
  }
  loop(property, from, to, ms) { return this.animate({ kind: "loop", property, from, to, ms }); }
  transition(property, from, to, ms) { return this.animate({ kind: "transition", property, from, to, ms }); }
  animate(spec) {
    if (this.motion) throw new TypeError("Use one animation per element");
    if (spec.kind !== "spin" && (!Number.isInteger(spec.ms) || spec.ms < 16 || spec.ms > 60000))
      throw new TypeError("Expected 16–60000 whole milliseconds");
    if (spec.kind === "loop" || spec.kind === "transition") {
      const { property, from, to } = spec;
      if (!["opacity", "w", "h", "left", "right", "top", "bottom"].includes(property))
        throw new TypeError("Unknown motion property");
      const min = ["opacity", "w", "h"].includes(property) ? 0 : -10000;
      const max = property === "opacity" ? 1 : 10000;
      for (const value of [from, to]) {
        if (number(value, property) < min || value > max) throw new RangeError("Invalid motion range");
      }
    }
    this.motion = spec;
    return this;
  }

  tooltip(text) {
    if (typeof text !== "string" || !text) throw new TypeError("tooltip expects text");
    this.hint = text.slice(0, 512);
    return this;
  }
}

for (const name of ["w", "h", "min_w", "min_h", "max_w", "max_h", "left", "right", "top", "bottom"]) {
  Element.prototype[name] = function (value) { return this.set(name, size(value, name)); };
}
for (const name of ["pt", "pr", "pb", "pl", "mt", "ml", "border_t", "border_r", "border_b", "border_l",
  "rounded", "text_size", "line_height", "opacity"]) {
  Element.prototype[name] = function (value) { return this.set(name, number(value, name)); };
}
Element.prototype.font_weight = function (value) { return this.set("weight", number(value, "font_weight")); };
for (const name of ["bg", "hover_bg", "active_bg", "focus_bg", "hatch", "text_color", "border_color"]) {
  Element.prototype[name] = function (value) { return this.set(name, color(value, name)); };
}

class Canvas extends Element {
  constructor(width, height) {
    super();
    this.drawing = { view: [number(width, "canvas"), number(height, "canvas")], ops: [] };
  }

  draw(op) { this.drawing.ops.push(op); return this; }

  gradient(x, y, w, h, angle, from, to) {
    return this.draw({
      op: "gradient", at: points([x, y, w, h], "gradient"), angle: number(angle, "gradient"),
      from: color(from, "gradient"), to: color(to, "gradient"),
    });
  }
  rect(x, y, w, h, fill, { radius = 0, hatch = false } = {}) {
    return this.draw({
      op: "rect", at: points([x, y, w, h], "rect"), color: color(fill, "rect"),
      radius: number(radius, "rect"), hatch: hatch === true,
    });
  }
  line(path, stroke, { width = 1, dash } = {}) {
    if (dash !== undefined && points(dash, "dash").length !== 2) throw new TypeError("dash expects [on, off]");
    return this.draw({
      op: "line", points: points(path, "line"), color: color(stroke, "line"), width: number(width, "line"), dash,
    });
  }
  area(path, fill) {
    return this.draw({ op: "area", points: points(path, "area"), color: color(fill, "area") });
  }
  dot(x, y, radius, fill) {
    return this.draw({ op: "dot", at: points([x, y], "dot"), color: color(fill, "dot"), radius: number(radius, "dot") });
  }
}

for (const type of ["mouse_move", "key_down", "key_up", "drop", "pinch", "scroll_wheel", "size_change"]) {
  Element.prototype["on_" + type] = function(handler) {
    return this.on(({ scroll_wheel: "wheel", size_change: "size" })[type] ?? type, handler);
  };
}

export function div() { return new Element(); }
export function h_flex() { return new Element().items_center(); }
export function v_flex() { return new Element(true); }
export function canvas(width, height) { return new Canvas(width, height); }

export function icon(name) {
  if (typeof name !== "string" || !name) throw new TypeError("icon expects a name");
  const element = new Element();
  element.glyph = name;
  return element;
}

import * as host from "@jeg/host";

// Load from a command-capable callback and retain the resulting element.
export async function image(path) {
  try {
    const result = await host.call("files.asset", { path, image: true });
    if (!result.ok) throw new Error(result.error.message);
    const element = div();
    element.imageKey = result.value.key;
    return element;
  } catch (error) {
    return div().child("Image unavailable: " + String(error.message).slice(0, 160));
  }
}
export const svg = image;

export function asset(width, height, pixels) {
  if (![width, height].every(n => Number.isInteger(n) && n > 0 && n <= 64) ||
      !Array.isArray(pixels) || pixels.length !== width * height) throw new RangeError("Invalid pixel asset");
  const image = canvas(width, height).w(width).h(height);
  for (let i = 0; i < pixels.length; i++) {
    image.rect(i % width, Math.floor(i / width), 1, 1, pixels[i]);
  }
  return image;
}

export { button, checkbox, toggle, input, textarea, markdown, code, editor } from "@jeg/controls";

export function programIcon(program) {
  // The embedded QuickJS runtime has no RegExp intrinsic.
  if (program.image) {
    const { width, height, pixels } = program.image;
    const colors = program.tint
      ? pixels.map(pixel => program.color.slice(0, 7) + pixel.slice(7))
      : pixels;
    return div().bg(program.tile).child(asset(width, height, colors));
  }
  const name = program.icon;
  const named = typeof name === "string" && name.length > 0 &&
    [...name].every((ch, i) => (ch >= "a" && ch <= "z") ||
      (i > 0 && (ch === "_" || (ch >= "0" && ch <= "9"))));
  const glyph = named
    ? icon(program.icon) : div().child(program.icon);
  if (program.tint) glyph.text_color(program.color);
  return div().bg(program.tile).child(glyph);
}
