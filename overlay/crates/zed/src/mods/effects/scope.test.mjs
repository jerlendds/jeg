import { readFile } from "node:fs/promises";
import assert from "node:assert/strict";
import test from "node:test";

const source = await readFile(new URL("../runtime/scope.js", import.meta.url), "utf8");
const queue = "data:text/javascript," + encodeURIComponent(
  await readFile(new URL("../keymap/queue.js", import.meta.url), "utf8")
);
const { enqueue, nextCommand } = await import(queue);
const api = await import("data:text/javascript," + encodeURIComponent(source.replace(
  /^import .* from "@jeg\/host";/,
  "function begin() {} function statePending() { return {}; }"
).replace("@jeg/queue", queue)));

test("effects obey check mode, cancellation and callback scope", () => {
  api.setChecking(true);
  api.scope("{}", "init", cx => {
    assert.throws(() => cx.effect("panel", () => {}), /effect-disabled/);
  });
  api.setChecking(false);
  let expired, received;
  api.scope("{}", "init", cx => {
    expired = cx;
    cx.cancel(cx.effect("cancelled", () => assert.fail().replace("@jeg/queue", queue)));
    cx.effect("panel", (fresh, result) => {
      fresh.notify();
      received = result;
    });
  });
  assert.throws(() => expired.effect("panel", () => {}), /expired/);
  const { jobs } = JSON.parse(api.pending(true));
  assert.deepEqual(jobs.map(job => job.effect), ["panel"]);
  api.fireJob(jobs[0].id, '{"effectResult":{"error":"denied"}}');
  assert.deepEqual(received, { error: "denied" });
  assert.equal(JSON.parse(api.pending(true)).dirty, true);
});

test("spawn parks, shares the FIFO, and cleans up on cancellation and close", async () => {
  const flush = () => new Promise(resolve => setImmediate(resolve));
  const pending = () => JSON.parse(api.pending(true));
  const seen = [];
  let id, task;
  const listen = async t => {
    task = t;
    for (;;) {
      seen.push(await t.nextCommand());
      t.notify();
      await t.sleep(20);
    }
  };
  api.setChecking(true);
  api.scope("{}", "init", cx => { cx.spawn(listen); });
  await flush();
  assert.equal(task, undefined);
  api.setChecking(false);
  api.scope("{}", "init", cx => { id = cx.spawn(listen); });
  await flush();
  assert.deepEqual(pending().jobs, []);
  for (let i = 0; i < 35; i++) enqueue(JSON.stringify(i));
  await flush();
  assert.deepEqual(seen, [0]);
  assert.equal(nextCommand(), 3);
  for (let i = 4; i < 35; i++) {
    const state = pending();
    assert.equal(state.dirty, true);
    assert.equal(state.jobs.length, 1);
    api.fireJob(state.jobs[0].id, "{}");
    await flush();
    assert.equal(seen.at(-1), i);
  }
  assert.equal(nextCommand(), null);
  const timer = pending().jobs[0];
  api.scope("{}", "event", cx => { assert.equal(cx.cancel(id), true); });
  api.fireJob(timer.id, "{}");
  task.notify();
  assert.equal(task.cancelled, true);
  assert.equal(pending().dirty, false);
  api.scope("{}", "event", cx => {
    cx.spawn(listen);
    cx.spawn(async t => { await t.sleep(50); t.notify(); });
  });
  await flush();
  const stale = pending().jobs[0];
  api.close({});
  api.fireJob(stale.id, "{}");
  enqueue("99");
  await flush();
  assert.equal(nextCommand(), 99);
  assert.equal(task.cancelled, true);
  assert.deepEqual(pending().jobs, []);
  assert.equal(pending().dirty, false);
});
