import { div } from "gpui-kit";

let nextId = 0;
let disposed = false;
// Keep only mounted fields alive. A new native entity must not inherit
// the selection or replay a focus request from a previous mount.
const mounted = new Map();
export function finishControls(ids) {
  for (const [id, unmount] of mounted) {
    if (!ids.has(id)) {
      unmount();
      mounted.delete(id);
    }
  }
}

export function disposeControls() {
  disposed = true;
  mounted.clear();
}

function field(kind, source = "", options = {}) {
  if (typeof source !== "string") throw new TypeError("Expected source text");
  const id = ++nextId;
  let closed = false, selection = null, value = source, intent, revision = 0;
  function unmount() {
    selection = null;
    intent = undefined;
    revision = 0;
  }
  function check() {
    if (disposed || closed) throw new Error("Control released");
  }
  function request(action, cx) {
    check();
    cx.notify();
    intent = action;
    revision++;
  }
  return Object.freeze({
    get value() { check(); return value; },
    get selection() { check(); return selection; },
    focus(cx) { request("focus", cx); },
    blur(cx) { request("blur", cx); },
    release(cx) { request("blur", cx); closed = true; },
    render(settings = {}) {
      check();
      const config = { ...options, ...settings };
      const element = div().w("100%").h(kind === "input" ? 32 : 180);
      element.describeControl = callbacks => {
        check();
        mounted.set(id, unmount);
        const callback = callbacks.push((event, cx) => {
          if (disposed || closed) return;
          const changed = value !== event.value;
          const moved = selection?.start !== event.selection?.start ||
            selection?.end !== event.selection?.end;
          value = event.value;
          selection = event.selection && Object.freeze(event.selection);
          if (changed) config.onChange?.(value, cx);
          if (!closed && moved) config.onSelectionChange?.(selection, cx);
        }) - 1;
        const control = { id, kind, source: value, callback, intent, revision,
          language: options.language, parseHtml: options.parseHtml,
          highlights: config.highlights, wrap: config.wrap,
          autoIndent: config.autoIndent, lineNumbers: config.lineNumbers, folded: config.folded };
        return control;
      };
      return element;
    }
  });
}

export const input = (text, options) => field("input", text, options);
export const textarea = (text, options) => field("textarea", text, options);
export const markdown = (text, options) => field("markdown", text, options);
export const code = (text, options) => field("code", text, options);
export const editor = (text, options) => field("editor", text, options);

export function button(id, label, handler) {
  const element = div().id(id).child(label).on_click(handler);
  element.widget = "button";
  return element;
}

function choice(widget, id, checked, handler) {
  const element = div().id(id).on_click((_, cx) => handler(!checked, cx));
  element.widget = widget;
  element.checked = checked;
  return element;
}

export const checkbox = (...args) => choice("checkbox", ...args);
export const toggle = (...args) => choice("toggle", ...args);
