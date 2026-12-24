import { registerHooks } from "node:module";
import { test } from "node:test";
import assert from "node:assert/strict";

const modules = {
  "@jeg/queue": "export const nextCommand = null, waitCommand = null, cancelWait = null",
  "@jeg/host": `
    export function begin() {} export function statePending() { return {}; } export let observe, subscribe;
    export const call = (...args) => globalThis.adapter(...args);
    export let file, revision, placement, optionalTopic, diagnosticsSnapshot, run, snapshotTopic, localStorage, props, shared, setShared, removeShared;
    export function listCommands() {}
  `,
};
registerHooks({
  resolve(name, context, next) {
    if (name === "@jeg/scope") return {url:new URL("../runtime/scope.js", import.meta.url).href, shortCircuit:true};
    if (Object.hasOwn(modules, name)) {
      return { url: "data:text/javascript," + encodeURIComponent(modules[name]), shortCircuit: true };
    }
    return next(name, context);
  }
});
const { files } = await import("../api/jeg.js");

test("watchers coalesce, cancel independently and skip check mode", async () => {
  const tasks = [];
  const cx = { task: f => tasks.push(f), after: (_, f) => tasks.push(f) };
  const tick = () => Promise.all(tasks.splice(0).map(f => f(cx)));
  let value = 0;
  let reads = 0;
  globalThis.adapter = async (name, args) => {
    assert.equal(name, "files.remoteWatch");
    assert.equal(args.path, "雨");
    reads++;
    return { ok: true, value };
  };
  files.watch({ checking: true }, "", assert.fail);
  assert.equal(tasks.length, 0);
  const results = [];
  const cancel = files.watch(cx, "雨", r => results.push(["a", r.value]), true);
  const stop = files.watch(cx, "雨", r => results.push(["b", r.value]), true);
  await tick();
  await tick();
  cancel();
  value++;
  await tick();
  stop();
  await tick();
  assert.deepEqual(results, [["a",0],["b",0],["b",1]]);
  assert.equal(reads, 5);
  assert.equal(tasks.length, 0);
});

test("picker preserves native paths and cancellation", async () => {
  for (const value of [null, "C:\\雪\\a.txt", "\\\\wsl.localhost\\Ubuntu\\home\\雪"]) {
    globalThis.adapter = async (name,args) => {
      assert.equal(name, "files.pick");
      assert.deepEqual(args, {folder:true});
      return {ok:true,value};
    };
    assert.equal((await files.pick(true)).value,value);
  }
});

const lifecycle = await import("@jeg/scope");
const jeg = await import("../api/jeg.js");
const jobs = () => JSON.parse(lifecycle.pending(true)).jobs;
const tick = async (data = {}) => {
  const [job] = jobs();
  lifecycle.fireJob(job.id, JSON.stringify(data), []);
  await new Promise(resolve => setImmediate(resolve));
};

test("only named effects run and timeouts reject", async () => {
  lifecycle.scope("{}", "init", () => {});
  await assert.rejects(jeg.exec("git", ["status"]), /approved/);
  await assert.rejects(jeg.ja(["read", "1"]), /approved/);
  assert.deepEqual(jobs(), []);
  const timeout = assert.rejects(jeg.exec("clock"), /timeout/);
  assert.equal(jobs()[0].effect, "clock");
  await tick({effectResult: {error: "timeout"}});
  await timeout;
});

test("pickers, remote failure, stale writes and notification action", async () => {
  const requests = [];
  globalThis.adapter = async (name, args) => {
    requests.push([name, args]);
    if (name === "files.remoteRead" || name === "files.write")
      return {ok:false, error:{code:name === "files.write" ? "stale_version" : "invalid_target"}};
    return {ok:true, value:null};
  };
  assert.equal(await jeg.pickFiles({multiple:true}), null);
  assert.equal(await jeg.pickFolder(), null);
  await assert.rejects(jeg.readTextFile("a", {on:"remote"}), {code:"invalid_target"});
  await assert.rejects(jeg.writeTextFile("a", "new", "old"), {code:"stale_version"});
  assert.deepEqual(requests[3], ["files.write", {path:"a", expected:"old", text:"new"}]);
  await assert.rejects(jeg.notify({body:"Hi", action:{name:"window.close"}}));
  assert.equal(requests.length, 4);
  await jeg.notify({body:"Hi", action:{name:"diagnostics.open"}});
  assert.deepEqual(requests[4], ["notification.show", {body:"Hi", action:"diagnostics.open"}]);
});

test("creation uses a separate command and reports collisions", async () => {
  globalThis.adapter = async (name, args) => {
    assert.equal(name, "files.create");
    assert.deepEqual(args, {path:"src/a", text:"new"});
    return {ok:true, value:null};
  };
  assert.equal(await jeg.createTextFile("src/a", "new"), null);
  globalThis.adapter = async () => ({ok:false, error:{code:"file_exists"}});
  await assert.rejects(jeg.createTextFile("src/a", "new"), {code:"file_exists"});
});

test("folder subscribers share polls, bound delivery and release jobs on close", async () => {
  let value = {old:[1]};
  globalThis.adapter = async () => ({ok:true, value});
  const a = jeg.watchFolder("src");
  const b = jeg.watchFolder("src");
  assert.equal(jobs().length, 1);
  await tick();
  a.cancel();
  assert.deepEqual(await a, []);
  value = {new:[2]};
  await tick();
  assert.deepEqual(await b, ["src/old", "src/new"]);
  assert.deepEqual(jobs(), []);
  const overflow = jeg.watchFolder("");
  await tick();
  value = Object.fromEntries(Array.from({length:40}, (_,i) => [i,[0]]));
  await tick();
  assert.deepEqual(await overflow, [""]);
  const c = jeg.watchFolder("src");
  const d = jeg.watchFolder("src");
  c.cancel();
  assert.equal(jobs().length, 1);
  lifecycle.close({});
  assert.deepEqual(await Promise.all([c,d]), [[],[]]);
  assert.deepEqual(jobs(), []);
});
