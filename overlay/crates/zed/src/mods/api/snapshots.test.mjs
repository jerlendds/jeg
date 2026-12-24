import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import test from "node:test";

const modules = {
  "@jeg/host": "./host.js", "@jeg/state": "../state/bridge.js",
  "@jeg/queue": "../keymap/queue.js", "@jeg/scope": "../runtime/scope.js",
};
registerHooks({
  load(url, context, next) {
    const result = next(url, context);
    // Give the storage bridge a private global for its non-configurable property.
    if (!url.includes("/state/bridge.js?")) return result;
    return { ...result, source: "const globalThis = {};\n" + result.source };
  },
  resolve(name, context, next) {
    if (!Object.hasOwn(modules, name)) return next(name, context);
    // Each window has its own module instance, just like separate worker VMs.
    const url = new URL(modules[name], import.meta.url);
    url.search = new URL(context.parentURL).search;
    return { url: url.href, shortCircuit: true };
  },
});
async function copy(id) {
  const { begin, statePending } = await import("./host.js?" + id);
  const api = await import("./jeg.js?" + id);
  return { begin: data => begin(data, [], "render"), api, topics: () => statePending(false).topics };
}

test("one capture per render, independent windows and layout terminal focus", async () => {
  const a = await copy("a"), b = await copy("b");
  const pane = { pane: "p", focused: true, folder: "/pane" };
  const block = { address: "local/t1", view: "42", block: true, focused: true, cwd: "/block" };
  const features = { sessions: { active: "space", tab: "tab", spaces: [] } };
  a.begin({ revision: 1, host: { panes: [{ ...pane, focused: false }], terminals: [block], features } });
  const rev = a.api.revision();
  a.api.terminals()[0].cwd = "mutated";
  b.begin({ revision: 2, host: { panes: [pane], terminals: [] } });
  assert.deepEqual(a.api.focused(), {
    space: "space", tab: "tab", pane: null, shown: null, terminal: "local/t1", cwd: "/block", agent: null, selection: null,
  });
  assert.equal(rev, 1);
  assert.equal(a.api.revision(), rev);
  assert.equal(b.api.revision(), 2);
  assert.equal(b.api.focused().pane, "p");
  assert.equal(b.api.focused().space, null);
  assert.deepEqual(a.topics(), ["terminals", "features"]);
  a.begin({ revision: 3, host: { panes: [pane], terminals: [{ ...block, focused: false }], features } });
  assert.deepEqual(a.api.focused().shown, pane);
  assert.equal(a.api.focused().cwd, "/pane");
  assert.deepEqual(a.topics(), ["terminals", "panes", "features"]);
});

test("floating copies, disconnected machines, grants and topic subscriptions", async () => {
  const { begin, api, topics } = await copy("c");
  begin({ host: {} });
  assert.equal(api.placement(), null);
  for (const read of [api.focused, api.machines, api.spaces, api.terminals, api.theme, api.settings, api.keys, api.layouts])
    assert.throws(read, /unavailable/);
  begin({ placement: { key: null, position: [2, 3] }, host: {
    features: { sessions: { machine: "ssh", name: "dev", status: "unavailable", spaces: [] } },
    theme: { colors: { ansi5: "#ffffff" } }, settings: { dark: true },
    layouts: { names: ["dev"] }, keys: { bindingCount: 3 },
  } });
  api.placement().position[0] = 0;
  assert.deepEqual(api.placement().position, [2, 3]);
  assert.deepEqual(api.machines(), [{ id: "ssh", name: "dev", layout: "unavailable" }]);
  assert.deepEqual(api.spaces(), []);
  assert.equal(api.theme().ansi5, "#ffffff");
  assert.equal(api.settings().dark, true);
  assert.deepEqual(api.layouts(), ["dev"]);
  assert.equal(api.keys().bindingCount, 3);
  assert.deepEqual(topics(), ["placement", "features", "theme", "settings", "layouts", "keys"]);
});

test("space facts use only the active window and granted pane metadata", async () => {
  const { begin, api } = await copy("d");
  const space = { id: "one", machine: "local", title: "work", named: true, tabs: [{ id: "t", title: "tab", named: false }] };
  const features = {
    sessions: { active: "one", tab: "t", spaces: [space, { ...space, id: "two" }] },
    agentStatus: { status: "idle" },
  };
  begin({ host: { features } });
  assert.equal(api.spaces()[0].folder, null);
  assert.deepEqual(api.machines(), [{ id: "local", name: null, layout: "ready" }]);
  begin({ host: { features, panes: [{ terminal: "v", folder: "/src", branch: "main" }] } });
  const [active, inactive] = api.spaces();
  assert.equal(active.machine, null);
  assert.equal(active.name, "work");
  assert.equal(active.tabs[0].active, true);
  assert.equal(active.folder, "/src");
  assert.equal(active.branch, "main");
  assert.equal(active.status, "idle");
  assert.equal(inactive.folder, null);
  assert.equal(inactive.tabs[0].active, false);
});

test("row reads use one command without observing output", async () => {
  const host = await import("./host.js?rows");
  const api = await import("./jeg.js?rows");
  const requests = [];
  host.begin({ host: {} }, requests, "event");
  const rows = [{ line: 7, wrap: true, cells: [[0, 2, "界"]] }];
  for (const value of [rows, null]) {
    const pending = api.terminalRows("local/a", 7, 129);
    const request = requests.shift();
    assert.equal(request.command, "terminal.rows");
    assert.deepEqual(request.args, { terminal: "local/a", from: 7, count: 129 });
    host.complete(request.ticket, JSON.stringify({ ok: true, value }));
    assert.deepEqual(await pending, value);
  }
  const denied = api.terminalRows("local/a", 0, 1);
  host.complete(requests.shift().ticket, JSON.stringify({
    ok: false, error: { code: "permission_denied", message: "Missing terminal.read" },
  }));
  await assert.rejects(denied, /Missing terminal.read/);
  assert.equal(requests.length, 0);
  assert.deepEqual(host.statePending(false).topics, []);
});

test("opened file snapshots stay private to one view across turns", async () => {
  const { begin } = await import("./host.js?viewer");
  const { file } = await import("./jeg.js?viewer");
  const other = await copy("other-view");
  begin({ openedFile: { name: "a.csv", text: "a,b" } }, [], "init");
  begin(undefined, undefined);
  begin({ host: {} }, [], "render");
  file.current().name = "changed";
  assert.deepEqual(file.current(), { name: "a.csv" });
  assert.equal(await file.read(), "a,b");
  assert.equal(other.api.file.current(), null);
  await assert.rejects(other.api.file.read(), /No file/);
});

test("binary viewers receive file metadata without a text snapshot", async () => {
  const { begin, file } = await import("./host.js?binary");
  begin({ openedFile: { path: "docs/report.pdf" } }, [], "init");
  assert.equal(file.current().path, "docs/report.pdf");
  await assert.rejects(file.read(), /Text unavailable/);
});
