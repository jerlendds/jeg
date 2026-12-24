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
    export const optionalTopic = snapshotTopic, revision = () => 0, placement = () => null;
    export const run = (...args) => globalThis.calls.push(args);
    export const diagnosticsSnapshot = () => ({errors:1,warnings:2});
    export const file=null,call=null,listCommands=()=>[],localStorage={getItem:k=>globalThis.storage.get(k),setItem:(k,v)=>globalThis.storage.set(k,v)},props=null,shared=null,setShared=null,removeShared=null;`,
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
const stock = Object.fromEntries(
  [...readFileSync(new URL("./slots.rs", import.meta.url), "utf8")
    .matchAll(/\("([a-z-]+)", "([a-z-]+)"\)/g)].map(([, name, region]) => [name, region]),
);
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
  click("rename");
  assert.deepEqual(calls.pop(), ["modal.open", { props: { region: "rename", pane: "one", title: "One" } }]);
  click("close");
  const [command, { props: confirmation }] = calls.pop();
  assert.equal(command, "modal.open");
  assert.deepEqual(confirmation, { region: "confirm", pane: "one" });
  mount(confirmation.region, confirmation);
  click("yes");
  assert.deepEqual(calls[0], ["pane.close", { pane: "one" }]);
  mount("tabs");
  driver.key("n", "{}");
  assert.equal(calls[0][1].props.region, "launch");
});
test("both layouts mount independently named slots even in reverse order", () => {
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
      if (value?.mod) regions.push(value.mod);
      return value;
    });
    const main = name === "main";
    assert.deepEqual([...regions].sort(), [
      "agents", main ? "sheet-pane" : "pane", main ? "sheet-tabs" : "tabs", "spaces", "workspace-status",
    ].sort());
    for (const slot of regions.reverse()) assert.ok(mount(stock[slot], { pane: "one" }));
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
  assert.deepEqual(calls.shift(), ["programs.check"]);
  click("shell-one");
  assert.deepEqual(calls[0], ["pane.split", { pane: "one", direction: "right" }]);
});

test("sheet controls follow active space and pane across layout changes", () => {
  const sessions = fixture.features.sessions;
  sessions.spaces.push({ id: "tmp", machine: "guest", title: "Guest", temporary: true, tabs: [] });
  fixture.panes[0].branch = "feature/login";
  try {
    for (const [active, slot] of [["s", "sheet-tabs"], ["r", "workspace-status"], ["s", "sheet-tabs"]]) {
      sessions.active = active;
      sessions.panels = { files: active === "s", changes: active === "r" };
      const bar = mount(stock[slot]);
      for (const key of ["files", "changes"]) {
        assert.equal(JSON.stringify(find(bar, key)).includes("#719be542"), sessions.panels[key]);
        click(key);
        assert.deepEqual(calls.pop(), ["session.change", { action: key, id: active }]);
      }
      const side = mount(stock["sheet-side"]);
      assert.ok(find(side, "machine-local") && find(side, "machine-remote"));
      assert.ok(!find(side, "machine-guest"));
      assert.match(JSON.stringify(side), /Agents · 2/);
      const header = mount(stock[active === "s" ? "sheet-pane" : "pane"], { pane: "one" });
      assert.match(JSON.stringify(find(header, "focus")), /feature\/login/);
    }
  } finally {
    sessions.spaces.pop();
    sessions.active = "s";
    delete sessions.panels;
    delete fixture.panes[0].branch;
  }
});

test("stock navigation, dialogs and preview retain their targets", () => {
  const view = (name, props) => {
    assert.ok(stock[name], name);
    return mount(stock[name], props);
  };
  view("workspace-chrome", { sidebar: "left" });
  click("sidebar");
  assert.deepEqual(calls.pop(), ["layout.toggle", { id: "left" }]);
  assert.ok(find(view("menu", { pane: "one" }), "zoom"));
  assert.ok(find(view("prompt", { id: "a", title: "Work" }), "save"));
  view("confirm", { pane: "two" });
  click("yes");
  assert.deepEqual(calls[0], ["pane.close", { pane: "two" }]);
  assert.ok(find(view("help"), "native"));
  assert.ok(find(view("picker"), "space-r"));
  assert.match(JSON.stringify(view("toast", { message: "Saved" })), /Saved/);
  view("peek", { address: "x" });
  click("peek");
  assert.deepEqual(calls[0], ["agent.peek", { address: "x" }]);
});

test("agent and launcher labels use the catalog name and keep their action IDs", () => {
  const agent = fixture.features.agents[0];
  const program = { name: "Review override" };
  agent.program = program;
  fixture.features.programs = {
    knownAgents: [{ id: "review-cli", program, run: ["review"], installed: true }],
  };
  try {
    const agents = mount("agents");
    assert.match(JSON.stringify(find(agents, "agent-" + agent.address)), /Review override/);
    const menu = mount("launch");
    assert.match(JSON.stringify(find(menu, "review-cli-one")), /Review override/);
    click("review-cli-one");
    assert.deepEqual(calls.find(([name]) => name === "pane.split"),
      ["pane.split", { pane: "one", launcher: "review-cli" }]);
  } finally {
    delete agent.program;
    delete fixture.features.programs;
  }
});
