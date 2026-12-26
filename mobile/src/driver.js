import "jeg";
import View from "view.js";

const instance = new View();
let dirty = true;
const cx = { notify() { dirty = true; } };
let handlers = [];
globalThis.updateView = function (id, appearance, scriptResult) {
  if (scriptResult != null && typeof instance.onScript === "function") {
    instance.onScript(JSON.parse(scriptResult));
    dirty = true;
  }
  if (appearance != null) { globalThis.applyTheme(appearance); dirty = true; }
  if (id != null) handlers[id]({}, cx);
  if (!dirty) return "";
  dirty = false;
  const nextHandlers = [];
  let remaining = 512;
  function visit(element, depth) {
    if (--remaining < 0 || depth > 24) throw Error("View too large");
    if (typeof element === "string") return { text: element };
    const { items, click, key, ...props } = element;
    if (!Array.isArray(items)) throw Error("Expected a gpui-kit element or text");
    if (click !== undefined) {
      if (typeof click !== "function") throw Error("Expected a click handler");
      props.action = nextHandlers.push(click) - 1;
    }
    props.items = items.map(child => visit(child, depth + 1));
    return props;
  }
  const tree = JSON.stringify(visit(instance.render(cx), 0));
  handlers = nextHandlers;
  return tree;
};
