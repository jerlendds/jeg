// Run with node --test. Only the test harness uses Node APIs.
import { registerHooks } from "node:module";
import { test } from "node:test";
import assert from "node:assert/strict";

const files = {
  "@jeg/elements": "./builders.js",
  "@jeg/controls": "../controls/controls.js",
  "gpui-kit": "../api/gpui-kit.js",
};
const stubs = {
  "@jeg/host": "export function setProps(){} export function complete(){}",
  "@jeg/scope": "export function scope(_,phase,fn){return fn({})} export function close(){} export function pending(){} export function setChecking(){} export function fireJob(){}",
  "@jeg/queue": "export function enqueue(){}",
  "@jeg/main": "export default class Mod { render() { return globalThis.build(); } }",
};
registerHooks({
  resolve(name, context, next) {
    if (Object.hasOwn(files, name)) return { url: new URL(files[name], import.meta.url).href, shortCircuit: true };
    if (Object.hasOwn(stubs, name)) return { url: "data:text/javascript," + encodeURIComponent(stubs[name]), shortCircuit: true };
    return next(name, context);
  }
});
const driver = await import("../api/driver.js");
const { ScrollHandle, uniform_list, div, asset } = await import("gpui-kit");
driver.init("{}", "{}", true);
function render(build, metrics = {}) {
  globalThis.build = build;
  return JSON.parse(driver.render("{}", JSON.stringify(metrics)));
}

test("only intersecting rows run at fractional offsets and after a jump", () => {
  const handle = new ScrollHandle("rows");
  const visited = [];
  const list = () => uniform_list(handle, 100000, 20, 40, i => {
    visited.push(i);
    return String(i);
  });
  render(list, { rows: { y: 40.5 } });
  assert.deepEqual(visited.splice(0), [2, 3, 4]);
  handle.scrollToItem(99999);
  render(list);
  assert.deepEqual(visited.splice(0), [99998, 99999]);
  render(list, { rows: { y: 100 } });
  assert.deepEqual(visited, [5, 6]);
});

test("event positions and drag completion survive a rerender", () => {
  const received = [];
  const record = e => { received.push(e); };
  const tree = render(() => div().id("a").focusable().on("wheel", record).onDrag(record, record));
  const wheel = { type: "wheel", x: 20.25, y: 10, deltaX: 0, deltaY: -2.5 };
  driver.click(tree.bindings.listeners.wheel, "{}", JSON.stringify(wheel));
  driver.startDrag(tree.dragCallback);
  render(() => div().children(["b"]).when(false, () => assert.fail()));
  driver.drag(50, 100, 30, 90, "{}");
  driver.click(null, "{}", '{"type":"drag_cancel"}');
  driver.click(null, "{}", '{"type":"drag_end"}');
  assert.deepEqual(received, [wheel, { type: "drag", x: 50, y: 100, deltaX: 30, deltaY: 90 }, { type: "drag_cancel" }]);
});

test("invalid assets, excessive callbacks and unbounded lists fail locally", () => {
  assert.throws(() => render(() => asset(1, 1, ["invalid"])));
  assert.throws(() => render(() => asset(65, 1, [])));
  assert.throws(() => render(() => div().children(Array.from({length: 513}, (_, i) => div().id(String(i)).on_click(() => {})))));
  assert.throws(() => render(() => uniform_list(new ScrollHandle("x"), 5, 0, 40, String)));
  assert.equal(render(() => asset(1, 1, ["#aabbcc"])).drawing.ops.length, 1);
});
