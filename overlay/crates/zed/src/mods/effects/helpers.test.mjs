import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import test from "node:test";

const modules = {
  "@jeg/host": "../api/host.js",
  "@jeg/state": "../state/bridge.js",
  "@jeg/queue": "../keymap/queue.js",
  "@jeg/scope": "../runtime/scope.js",
};
registerHooks({
  resolve(name, context, next) {
    if (!Object.hasOwn(modules, name)) return next(name, context);
    return { url: new URL(modules[name], import.meta.url).href, shortCircuit: true };
  },
});
const { complete } = await import("@jeg/host");
const { close, fireJob, pending, scope, setChecking } = await import("@jeg/scope");
const { exec, ja, notify, pickFiles, setWindowTitle, watchFolder } = await import("../api/jeg.js");
const jobs = () => JSON.parse(pending(true)).jobs;
const flush = () => new Promise(resolve => setImmediate(resolve));

test("checks and render cannot launch profiles or folder polls", async () => {
  setChecking(true);
  let attempt;
  scope("{}", "init", () => { attempt = exec("clock"); });
  await assert.rejects(attempt, /disabled/);
  setChecking(false);
  scope("{}", "render", () => { attempt = watchFolder("src"); });
  await assert.rejects(attempt, /disabled/);
  assert.deepEqual(jobs(), []);
  const denied = assert.rejects(ja(), /denied/);
  assert.equal(jobs()[0].effect, "ja");
  fireJob(jobs()[0].id, '{"effectResult":{"error":"denied"}}', []);
  await denied;
  assert.deepEqual(jobs(), []);
});

test("host tickets preserve picker options, title reset and action denial", async () => {
  const requests = [];
  let selection, title, toast;
  scope("{}", "event", () => {
    selection = pickFiles({prompt:"Choose", multiple:true});
    title = setWindowTitle(null);
    toast = notify({title:"Build", timeout:2000, action:{name:"diagnostics.open"}});
  }, requests);
  assert.deepEqual(requests.map(({command,args}) => [command,args]), [
    ["files.pick", {folder:false, multiple:true, prompt:"Choose"}],
    ["window.set_title", {title:"Jeg"}],
    ["notification.show", {title:"Build", timeoutMs:2000, action:"diagnostics.open"}],
  ]);
  complete(requests[0].ticket, '{"ok":true,"value":["a","b"]}');
  complete(requests[1].ticket, '{"ok":true,"value":{"accepted":true}}');
  complete(requests[2].ticket, '{"ok":false,"error":{"code":"denied","message":"Missing grant"}}');
  assert.deepEqual(await selection, ["a", "b"]);
  assert.deepEqual(await title, {accepted:true});
  await assert.rejects(toast, {code:"denied"});
});

test("late responses cannot restart a cancelled or closed folder poll", async () => {
  const requests = [];
  const first = watchFolder("src");
  fireJob(jobs()[0].id, "{}", requests);
  first.cancel();
  assert.deepEqual(await first, []);
  const second = watchFolder("src");
  fireJob(jobs()[0].id, "{}", requests);
  complete(requests[0].ticket, '{"ok":true,"value":{}}');
  await flush();
  assert.deepEqual(jobs(), []);
  close({});
  assert.deepEqual(await second, []);
  complete(requests[1].ticket, '{"ok":true,"value":{}}');
  await flush();
  assert.deepEqual(jobs(), []);
});
