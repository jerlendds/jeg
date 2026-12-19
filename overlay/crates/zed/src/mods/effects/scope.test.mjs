import { readFile } from "node:fs/promises";
import assert from "node:assert/strict";
import test from "node:test";

const source = await readFile(new URL("../runtime/scope.js", import.meta.url), "utf8");
const api = await import("data:text/javascript," + encodeURIComponent(source.replace(
  /^import .* from "@jeg\/host";/,
  "function begin() {} function statePending() { return {}; }"
)));

test("effects obey check mode, cancellation and callback scope", () => {
  api.setChecking(true);
  api.scope("{}", "init", cx => {
    assert.throws(() => cx.effect("panel", () => {}), /effect-disabled/);
  });
  api.setChecking(false);
  let expired, received;
  api.scope("{}", "init", cx => {
    expired = cx;
    cx.cancel(cx.effect("cancelled", () => assert.fail()));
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
