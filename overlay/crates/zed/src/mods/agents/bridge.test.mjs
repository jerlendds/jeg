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
      "@jeg/scope": "export {}",
      "@jeg/state": "export function beginState(){} export function observe(){} export const localStorage={}, props={}, removeShared={}, setProps={}, shared={}, setShared={}, statePending={}, subscribe={};",
      "@jeg/queue": "export function nextCommand(){}",
    }[name];
    if (stub) return { url: "data:text/javascript," + encodeURIComponent(stub), shortCircuit: true };
    return next(name, context);
  }
});
const { begin } = await import("@jeg/host");
const { agents, setAgentOrder, knownAgents } = await import("../api/jeg.js");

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

test("overlay helpers route the returned id and preserve window options", async () => {
  const { complete } = await import("@jeg/host");
  const { openOverlay, closeOverlay } = await import("../api/jeg.js");
  const requests = [];
  begin({ host: {} }, requests);
  const layout = { type: "column", children: [
    { type: "block", size: { px: 28 }, content: { mod: "my-titlebar" } },
    { type: "block", content: { terminal: "t7" } }
  ] };
  const options = { kind: "window", width: 600, height: 400, layout, key: "tools", keep: true, frame: "none" };
  const opening = openOverlay({ ...options, at: { x: 30, y: 50 } });
  assert.equal(requests[0].command, "overlay.open");
  assert.deepEqual(requests[0].args, { options: { ...options, at: [30, 50] } });
  complete(requests[0].ticket, JSON.stringify({ ok: true, value: { id: "42" } }));
  const id = await opening;
  assert.equal(id, "42");
  const closing = closeOverlay(id);
  await Promise.resolve();
  assert.equal(requests[1].command, "overlay.close");
  assert.deepEqual(requests[1].args, { id });
  complete(requests[1].ticket, JSON.stringify({ ok: true, value: { accepted: true } }));
  await closing;
});

test("a request for another machine never leaks the active inventory", () => {
  begin({ host: { features: {
    sessions: { machine: "guest" },
    programs: { knownAgents: [{ id: "review", installed: true }] }
  } } }, []);
  assert.equal(knownAgents({ on: "guest" })[0].id, "review");
  assert.throws(() => knownAgents({ on: "local" }), /unavailable/);
});
