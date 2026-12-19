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
const { ScrollHandle, RowHeights, virtual_list, uniform_list, div, asset } = await import("gpui-kit");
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

test("variable rows use logical boundaries and clamp jumps to the viewport", () => {
  const heights = new RowHeights([10, 30.5, 5, 20]);
  const handle = new ScrollHandle("rows");
  const visited = [];
  const list = () => virtual_list(handle, heights, 25, i => {
    visited.push(i);
    return i;
  });
  render(list, { rows: { y: 15.5 } });
  assert.deepEqual(visited.splice(0), [1]);
  handle.scrollToItem(3);
  const tree = render(list);
  assert.deepEqual(tree.bindings.target, { x: 0, y: 40.5 });
  assert.deepEqual(visited.splice(0), [2, 3]);
  assert.equal(render(list, { rows: { y: 10 } }).bindings.target, undefined);
  assert.deepEqual(visited, [1]);
});

test("reject invalid dimensions and excessive visible rows before invoking callbacks", () => {
  assert.throws(() => new RowHeights([1, NaN]), RangeError);
  assert.throws(() => new RowHeights(Array(801).fill(10000)), RangeError);
  const heights = new RowHeights(Array(257).fill(1));
  assert.throws(() => render(() => virtual_list(new ScrollHandle("a"), heights, 257, assert.fail)), RangeError);
  assert.throws(() => render(() => div().id("a").onDrag(String, true)), TypeError);
  assert.throws(() => render(() => div().children(Array.from({length: 257}, (_, i) =>
    div().id(String(i)).onDrag(String, String)))), /Too many callbacks/);
});

test("program tiles preserve Unicode glyphs and names across reloads", async () => {
  const { programIcon } = await import("gpui-kit");
  const program = { icon: "🦊", tint: true, color: "#ffffff", tile: "#334155", name: "工具" };
  const build = () => div().child(programIcon(program)).child(program.name);
  const first = JSON.stringify(render(build));
  for (const part of ["🦊", "工具", "#334155", "#ffffff"]) assert.ok(first.includes(part));
  program.icon = "terminal";
  assert.match(JSON.stringify(render(build)), /"glyph":"terminal"/);
});

test("a click queued during rendering keeps its displayed frame's callback", () => {
  const calls = [];
  const button = name => div().id("button").on_click(() => calls.push(name));
  const first = render(() => button("old"));
  const second = render(() => button("new"));
  driver.click(first.callback, "{}", "{}", true);
  driver.click(second.callback, "{}");
  assert.deepEqual(calls, ["old", "new"]);
});

test("memo rebuilds changed subtrees and evicts absent keys", async () => {
  const { memo } = await import("gpui-kit");
  let builds = 0;
  const section = version => memo("details", version, () => String(++builds));
  assert.equal(render(() => section(1)), "1");
  assert.equal(render(() => section(1)), "1");
  assert.equal(render(() => section(2)), "2");
  assert.throws(() => render(() => div().child(section(2)).child(section(2))), /Duplicate memo/);
  render(() => "hidden");
  assert.equal(render(() => section(2)), "3");
});

test("revisioned virtual lists build only entering and invalidated rows", () => {
  for (const size of [10, new RowHeights([10, 10, 10, 10])]) {
    const handle = new ScrollHandle("items");
    let revision = 1;
    const visited = [];
    const row = i => { visited.push(i); return i; };
    const build = () => typeof size === "number" ?
      uniform_list(handle, 4, size, 20, row, revision) :
      virtual_list(handle, size, 20, row, revision);
    render(build);
    render(build, {items: {y: 10}});
    assert.deepEqual(visited.splice(0), [0, 1, 2]);
    revision++;
    render(build, {items: {y: 10}});
    assert.deepEqual(visited, [1, 2]);
    render(() => "empty");
  }
});
