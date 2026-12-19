import { beginState, observe } from "@jeg/state";
export { localStorage, observe, props, removeShared, setProps, shared, setShared, statePending, subscribe } from "@jeg/state";

// Only the driver and the public jeg module may import this module.
let snapshot;
let requests;

export function begin(data, eventRequests, phase) {
  beginState(data, phase);
  snapshot = data;
  requests = eventRequests;
}

const parse = JSON.parse;
const stringify = JSON.stringify;
const has = Object.hasOwn;
const NativePromise = Promise;
const push = Function.call.bind(Array.prototype.push);
const get = Function.call.bind(Map.prototype.get);
const set = Function.call.bind(Map.prototype.set);
const remove = Function.call.bind(Map.prototype.delete);
const waiting = new Map();
let ticket = 0;

export function snapshotTopic(topic) {
  if (typeof topic !== "string" || !snapshot?.host || !has(snapshot.host, topic)) {
    throw new Error("Snapshot is unavailable to this caller");
  }
  observe(topic);
  return parse(stringify(snapshot.host[topic]));
}

export function diagnosticsSnapshot() {
  // Keep the diagnostic helper's original grant-specific error.
  if (!snapshot?.host?.diagnostics && !snapshot?.diagnostics) {
    throw new Error("diagnostics.read is not granted");
  }
  if (snapshot.host) return snapshotTopic("diagnostics");
  observe("diagnostics");
  return { ...snapshot.diagnostics };
}

export function listCommands() {
  if (!snapshot) throw new Error("Mod callback context has expired");
  return parse(stringify(snapshot.commands ?? []));
}

function enqueue(request) {
  if (!requests) throw new Error("Commands must be called from a click or job");
  if (requests.length >= 4) throw new Error("Too many commands in this event");
  push(requests, request);
}

export function run(command, args) {
  enqueue({ command, args });
}

export function call(command, args, target) {
  if (typeof command !== "string" || (target !== undefined && typeof target !== "string")) {
    return new NativePromise(resolve => resolve({
      ok: false, error: { code: "invalid_arguments", message: "Expected a command and optional window ID" },
    }));
  }
  if (!requests || requests.length >= 4 || waiting.size >= 32 || ticket >= 0xffff_ffff) {
    return new NativePromise(resolve => resolve({
      ok: false, error: { code: "queue_unavailable", message: "The command queue is unavailable or full" },
    }));
  }
  const id = ++ticket;
  // Capture JSON at submission, not when the caller returns from the event.
  try {
    const json = stringify({ command, args, windowId: target, ticket: id });
    if (json.length > 12_000) throw new TypeError("Argument limit");
    enqueue(parse(json));
  } catch {
    return new NativePromise(resolve => resolve({
      ok: false, error: { code: "invalid_arguments", message: "Expected bounded JSON arguments" },
    }));
  }
  return new NativePromise(resolve => set(waiting, id, resolve));
}

export function complete(id, response) {
  const resolve = get(waiting, id);
  if (!resolve) return;
  remove(waiting, id);
  resolve(parse(response));
}
