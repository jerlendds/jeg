import { registerHooks } from "node:module";
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const files = {
  "@jeg/elements": "../elements/builders.js",
  "@jeg/controls": "../controls/controls.js",
  "@jeg/main": "./main.js",
  "gpui-kit": "../api/gpui-kit.js",
  jeg: "../api/jeg.js",
};
const stubs = {
  "@jeg/host": `export function setProps(){} export function complete(){}
    export const snapshotTopic = topic => globalThis.fixture[topic];
    export const run = (...args) => globalThis.calls.push(args);
    export const diagnosticsSnapshot = () => ({errors:1,warnings:2});
    export const call=null,listCommands=()=>[],localStorage={getItem:k=>globalThis.storage.get(k),setItem:(k,v)=>globalThis.storage.set(k,v)},props=null,shared=null,setShared=null,removeShared=null;`,
  "@jeg/scope":
    "export function scope(_,phase,fn){return fn({notify(){}})} export function close(){} export function pending(){} export function setChecking(){} export function fireJob(){}",
  "@jeg/queue": "export function enqueue(){} export function nextCommand(){}",
};
registerHooks({
  resolve(name, context, next) {
    if (Object.hasOwn(files, name))
      return { url: new URL(files[name], import.meta.url).href, shortCircuit: true };
    if (Object.hasOwn(stubs, name))
      return { url: "data:text/javascript," + encodeURIComponent(stubs[name]), shortCircuit: true };
    return next(name, context);
  },
});
const driver = await import("../api/driver.js");
const tabs = [
  { id: "a", title: "Work" },
  { id: "b", title: "Build" },
];
globalThis.fixture = {
  features: {
    sessions: {
      active: "s",
      tab: "a",
      recent: ["s", "r"],
      spaces: [
        { id: "s", machine: "local", title: "One", tabs },
        { id: "r", machine: "remote", title: "Two", tabs: [] },
      ],
    },
    agents: [
      { address: "x", app: "Review", kind: "terminal", child: true, status: "idle" },
      { address: "y", app: "Deploy", kind: "terminal", focused: true, status: "working" },
    ],
  },
  panes: [
    { pane: "one", terminal: "t1", title: "One" },
    { pane: "two", terminal: "t2", focused: true },
  ],
};
globalThis.calls = [];
globalThis.storage = new Map();
const render = () => JSON.parse(driver.render("{}"));
function mount(region, props = {}) {
  calls.length = 0;
  driver.init(JSON.stringify({ region, ...props }), "{}", false);
  return render();
}
function find(node, key) {
  if (node.key === key) return node;
  for (const child of node.children ?? []) {
    const result = find(child, key);
    if (result) return result;
  }
}
function click(key) {
  const node = find(render(), key);
  assert.equal(typeof node?.callback, "number", key);
  driver.click(node.callback, "{}");
}
test("machine and helper folds isolate their children and preserve addresses", () => {
  mount("spaces");
  click("first-remote");
  assert.deepEqual(JSON.parse(storage.get("machine-order")), ["remote", "local"]);
  click("machine-local");
  assert.ok(!find(render(), "space-s"));
  click("space-r");
  assert.deepEqual(calls.pop(), ["session.change", { action: "select", id: "r" }]);
  mount("agents");
  click("Helpers");
  assert.ok(!find(render(), "agent-x"));
  click("Helpers");
  click("peek-x");
  click("pin-x");
  assert.deepEqual(calls, [
    ["agent.peek", { address: "x" }],
    ["agent.pin", { address: "x", pinned: true }],
  ]);
});
test("tab activation and rename use the clicked tab even with another focused", () => {
  mount("tabs");
  click("tab-b");
  assert.deepEqual(calls.pop(), ["session.change", { action: "select", id: "b" }]);
  click("edit-b");
  const { props } = calls.pop()[1];
  const prompt = mount(props.region, props);
  const field = prompt.children.find((c) => c.control).control;
  assert.equal(field.intent, "focus");
  driver.click(field.callback, "{}", JSON.stringify({ value: "Release" }));
  click("save");
  assert.deepEqual(calls[0], ["session.change", { action: "rename", id: "b", name: "Release" }]);
});
test("keyboard focus, menu and close are bound to the header pane", () => {
  mount("header", { pane: "one" });
  driver.key("escape", "{}");
  assert.deepEqual(calls.pop(), ["pane.focus", { pane: "one" }]);
  click("menu");
  const { props } = calls.pop()[1];
  mount(props.region, props);
  click("terminal");
  assert.deepEqual(calls[0], ["terminal.menu", { terminal: "t1" }]);
  mount("menu", { pane: "one", terminal: "stale" });
  assert.ok(!find(render(), "terminal"));
  click("close");
  click("yes");
  assert.deepEqual(calls[0], ["pane.close", { pane: "one" }]);
  mount("tabs");
  driver.key("n", "{}");
  assert.equal(calls[0][1].props.region, "launch");
});
test("both layouts mount each region from its props even in reverse order", () => {
  for (const name of ["main", "terminal"]) {
    const path = new URL("../../../../workspace/src/jeg_layout/jeg-" + name + ".json", import.meta.url);
    const layout = JSON.parse(readFileSync(path));
    function validate(node) {
      if (node.size) assert.ok(Number.isFinite(node.size.px ?? node.size.weight));
      for (const child of node.children ?? []) validate(child);
    }
    validate(layout.root);
    const regions = [];
    JSON.stringify(layout, (_, value) => {
      if (value?.mod === "jeg-chrome") regions.push(value.props.region);
      return value;
    });
    assert.deepEqual([...regions].sort(), ["agents", "header", "spaces", "status", "tabs"]);
    for (const region of regions.reverse()) assert.ok(mount(region, { pane: "one" }));
  }
  for (const region of ["welcome", "launch", "picker"]) assert.ok(mount(region));
});
test("recent tab, panel toggles and launcher preserve IDs", () => {
  fixture.features.sessions.recentTabs = ["a", "b"];
  mount("tabs");
  click("recent-tab");
  assert.deepEqual(calls[0], ["session.change", { action: "select", id: "b" }]);
  mount("status");
  click("files");
  click("changes");
  assert.deepEqual(
    calls.map(([, args]) => args),
    [
      { action: "files", id: "s" },
      { action: "changes", id: "s" },
    ],
  );
  mount("launch");
  click("shell-one");
  assert.deepEqual(calls[0], ["pane.split", { pane: "one", direction: "right" }]);
});
