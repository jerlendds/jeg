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
  "@jeg/host": "export function setProps(){} export function complete(){} export const call = (...args) => globalThis.loadAsset(...args); export function begin(){} export function observe(){} export function subscribe(){} export function statePending(){return {}}",
  "@jeg/scope": "export function scope(_,phase,fn){return fn({})} export function close(){} export function pending(){} export function setChecking(){} export function fireJob(){}",
  "@jeg/queue": "export function enqueue(){} export function waitCommand(){} export function cancelWait(){}",
  "@jeg/main": "export default class Mod { render() { return globalThis.build(); } }",
};
registerHooks({
  load(url, context, next) {
    const module = next(url, context);
    if (url !== new URL("../api/driver.js", import.meta.url).href) return module;
    // Inspect the actual tables without adding a public runtime API.
    return { ...module, source: module.source + `
      export function retained() {
        return callbacks.length + (previousCallbacks?.length ?? 0);
      }
    ` };
  },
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

test("a dispatch can replace the clickable cursor on the next render", () => {
  let held = false;
  const build = () => div().id("handle").cursor(held ? "grabbing" : "grab")
    .on_click(() => { held = !held; });
  const first = render(build);
  assert.equal(first.cursor, "grab");
  driver.click(first.callback, "{}");
  assert.equal(render(build).cursor, "grabbing");
  assert.equal(render(() => div().cursor_pointer()).cursor, "pointer");
  assert.equal(render(() => div().cursor_pointer().cursor("default")).cursor, "default");
  assert.equal(render(() => div()).cursor, undefined);
  assert.throws(() => div().cursor("unknown"), TypeError);
});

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
  const wheel = {
    type: "wheel", x: 20.25, y: 10, deltaX: 0, deltaY: -2.5,
    control: true, shift: true, alt: false, platform: false, function: true,
  };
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

test("synthetic Agent Usage history stays bounded across scroll and resize", t => {
  for (const axis of ["x", "y"]) {
    let baseline;
    for (const count of [1000, 100000]) {
      render(() => "empty");
      const handle = new ScrollHandle("history");
      const history = Array.from({ length: count }, (_, id) => ({ id, tokens: 42 }));
      const builds = [], clicks = [];
      let viewport = 120;
      const build = () => uniform_list(handle, count, 24, viewport, i => {
        const { id, tokens } = history[i];
        builds.push(id);
        return div().id("usage-" + id).child("Agent · " + tokens).on_click(() => clicks.push([id, tokens]));
      }, undefined, {
        axis, overscan: 2, key: i => String(history[i].id), itemRevision: i => history[i].tokens,
      });
      const frame = offset => render(build, { history: { [axis]: offset } });
      const first = frame(240);
      const stats = { builds: builds.length, bytes: Buffer.byteLength(JSON.stringify(first)), retained: driver.retained() };
      t.diagnostic(JSON.stringify({ axis, count, ...stats }));
      baseline ??= stats;
      // The full scroll extent grows from 24000 to 2400000.
      assert.equal(stats.bytes - baseline.bytes, count === 1000 ? 0 : 2);
      assert.equal(stats.retained, 9);
      assert.deepEqual(builds.splice(0), [8,9,10,11,12,13,14,15,16]);
      history[11].tokens++;
      [history[10], history[11]] = [history[11], history[10]];
      const changed = frame(240);
      assert.deepEqual(builds.splice(0), [11]);
      driver.click(changed.children[0].children[2].children[0].callback, "{}");
      assert.deepEqual(clicks.pop(), [11, 43]);
      for (let n = 0; n < 64; n++) {
        viewport = n % 2 ? 72 : 120;
        const index = (n * 137) % (count - 10);
        const tree = frame(index * 24 + 0.5);
        const cells = tree.children[0].children;
        assert.ok(cells.length <= viewport / 24 + 5);
        assert.ok(builds.splice(0).length <= cells.length);
        assert.ok(driver.retained() <= 20);
        driver.click(cells[0].children[0].callback, "{}");
        assert.deepEqual(clicks.pop(), [history[Math.max(0, index - 2)].id, 42]);
      }
    }
  }
});

test("horizontal variable widths clamp jumps and failed frames keep their callbacks", () => {
  const handle = new ScrollHandle("columns");
  const widths = new RowHeights([20, 30, 40]);
  const calls = [];
  handle.scrollToItem(2);
  const tree = render(() => virtual_list(handle, widths, 50,
    i => div().id(String(i)).on_click(() => calls.push(i)), 0, { axis: "x" }));
  assert.deepEqual(tree.bindings.target, { x: 40, y: 0 });
  assert.equal(tree.children[0].bindings.horizontalExtent, 90);
  assert.deepEqual(tree.children[0].children.map(cell => cell.bindings.rowLeft), [20, 50]);
  assert.throws(() => render(() => uniform_list(handle, 3, 20, 50, String, 1, { key: () => "same" })), /duplicate/);
  assert.throws(() => render(() => uniform_list(handle, 1000, 20, 50, assert.fail, 1, { overscan: 256 })), /overscan/);
  driver.click(0, "{}");
  assert.deepEqual(calls, [1]);
});

test("nested gesture listeners keep independent buttons and propagation", () => {
  const received = [];
  const tree = render(() => div().id("outer").on_mouse_down("right", () => received.push("outer"))
    .child(div().id("inner").on_mouse_down("right", () => received.push("inner")).stop_propagation()));
  const inner = tree.children[0].bindings;
  assert.equal(inner.down, "right");
  assert.equal(inner.stop, true);
  assert.equal(tree.bindings.down, "right");
  assert.equal(tree.bindings.stop, undefined);
  driver.click(inner.listeners.mouse_down, "{}", '{"type":"mouse_down"}');
  assert.deepEqual(received, ["inner"]);
});

test("window gesture observers keep a separate release filter", () => {
  const moves = [];
  const tree = render(() => div().id("bar")
    .on_mouse_up("back", () => {})
    .on_window_mouse_up("forward", () => {})
    .on_window_mouse_move(event => moves.push(event)));
  assert.equal(tree.bindings.up, "back");
  assert.equal(tree.bindings.windowUp, "forward");
  const event = { type: "window_mouse_move", x: 3, y: 8, local_position: { x: -7, y: 1 }, pressed_button: "left" };
  driver.click(tree.bindings.listeners.window_mouse_move, "{}", JSON.stringify(event));
  assert.deepEqual(moves, [event]);
});

test("focus requests retain identity without advancing on redraw", async () => {
  const { scope, pending } = await import("../runtime/scope.js");
  let handle;
  scope("{}", "init", cx => { handle = cx.focus_handle(); });
  const build = () => div().track_focus(handle).on_key_down(() => {});
  const original = render(build).bindings.focusHandle;
  handle.focus();
  assert.equal(JSON.parse(pending(true)).dirty, true);
  const focused = render(build).bindings.focusHandle;
  assert.deepEqual(focused, { id: original.id, revision: 1 });
  assert.deepEqual(render(build).bindings.focusHandle, focused);
  assert.throws(() => render(() => div().children([build(), build()])), /focus handle/);
});

test("scroll positions survive updates and failed frames do not consume a jump", () => {
  const handle = ScrollHandle.new();
  const build = () => div().track_scroll(handle);
  const metrics = { [handle.id]: { x: 2, y: 30, width: 20, height: 50, maxX: 3, maxY: 150 } };
  handle.scroll_to_item(5);
  assert.throws(() => render(() => div().children([build(), build()])));
  assert.deepEqual(render(build).bindings.target, { item: 5 });
  render(() => "hidden", metrics);
  assert.equal(render(build, metrics).bindings.target, undefined);
  assert.deepEqual(handle.offset(), { x: 2, y: 30 });
  assert.deepEqual(handle.content_size(), { width: 23, height: 200 });
  assert.deepEqual(handle.viewport_size(), { width: 20, height: 50 });
});

test("input and editor selections slice emoji and combining marks", async () => {
  const { input, editor } = await import("gpui-kit");
  const value = "a🦀e\u0301z";
  for (const create of [input, editor]) {
    const field = create(value);
    const { callback } = render(() => field.render()).control;
    driver.click(callback, "{}", JSON.stringify({ value, selection: { start: 1, end: 5 } }));
    assert.equal(field.value.slice(field.selection.start, field.selection.end), "🦀e\u0301");
    render(() => field.render());
    assert.deepEqual(field.selection, { start: 1, end: 5 });
  }
});

test("asset errors stay local and path drags retain origin", async () => {
  const { image, svg } = await import("gpui-kit");
  globalThis.loadAsset = (command, args) => {
    assert.equal(command, "files.asset");
    assert.equal(args.image, true);
    return args.path === "ok.svg" ? { ok: true, value: { key: "ok.svg" } }
      : { ok: false, error: { message: "invalid asset" } };
  };
  const good = await svg("ok.svg"), bad = await image("../bad.png");
  const tree = render(() => div().children([good, bad, "still here"]));
  assert.equal(tree.children[0].imageKey, "ok.svg");
  assert.equal(tree.children[0].drawing, undefined);
  assert.match(tree.children[1].children[0], /invalid asset/);
  assert.equal(tree.children[2], "still here");
  const source = render(() => div().id("file").drag_paths(["/a b"], { on: "remote-17" }).on_click(() => {}));
  assert.equal(source.bindings.machine, "remote-17");
  assert.deepEqual(source.bindings.paths, ["/a b"]);
  assert.throws(() => div().drag_paths(["/a\n"]));
  assert.throws(() => div().drag_paths(["relative"]));
});

test("reload retires both callback tables before indices are reused", async () => {
  const old = await import("../api/driver.js?old");
  const fresh = await import("../api/driver.js?fresh");
  const calls = [];
  const build = (vm, name) => {
    globalThis.build = () => div().id("same").on_click(() => calls.push(name));
    return JSON.parse(vm.render("{}")).callback;
  };
  old.init("{}", "{}", true);
  const first = build(old, "first");
  const second = build(old, "second");
  old.close();
  fresh.init("{}", "{}", true);
  const current = build(fresh, "current");
  old.click(first, "{}", "{}", true);
  old.click(second, "{}");
  fresh.click(current, "{}");
  assert.deepEqual(calls, ["current"]);
});
