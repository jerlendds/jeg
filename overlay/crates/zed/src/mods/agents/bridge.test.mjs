// Node is used only by the test harness. Exercise the shipped host command queue.
import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import { test } from "node:test";

registerHooks({
  resolve(name, context, next) {
    if (name === "@jeg/host") {
      return { url: new URL("../api/host.js", import.meta.url).href, shortCircuit: true };
    }
    const stub = {
      "@jeg/state": "export function beginState(){} export function observe(){} export const localStorage={}, props={}, removeShared={}, setProps={}, shared={}, setShared={}, statePending={}, subscribe={};",
      "@jeg/queue": "export function nextCommand(){}",
    }[name];
    if (stub) return { url: "data:text/javascript," + encodeURIComponent(stub), shortCircuit: true };
    return next(name, context);
  }
});
const { begin } = await import("@jeg/host");
const { agents, setAgentOrder } = await import("../api/jeg.js");

test("a mod publishes its own order without mutating host rows", () => {
  const requests = [];
  const rows = [{ address: "native/1" }, { address: "local/t1" }];
  begin({ host: { features: { agents: rows } } }, requests);
  const ids = agents().reverse().map(row => row.address);
  setAgentOrder(ids);
  ids.length = 0;
  assert.equal(rows[0].address, "native/1");
  assert.deepEqual(requests, [{ command: "agent.order", args: { addresses: ["local/t1", "native/1"] } }]);
});

test("ungranted snapshots and commands outside events use host restrictions", () => {
  begin({ host: {} }, null);
  assert.throws(agents, /unavailable/);
  assert.throws(() => setAgentOrder([]), /click or job/);
});
