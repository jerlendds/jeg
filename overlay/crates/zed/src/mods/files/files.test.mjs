import { registerHooks } from "node:module";
import { test } from "node:test";
import assert from "node:assert/strict";

const modules = {
  "@jeg/queue": "export const nextCommand = null",
  "@jeg/host": `
    export const call = (...args) => globalThis.adapter(...args);
    export let diagnosticsSnapshot, run, snapshotTopic, localStorage, props, shared, setShared, removeShared;
    export function listCommands() {}
  `,
};
registerHooks({
  resolve(name, context, next) {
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
