// Imported by the host before any user module. No store access outside a turn.
const parse = JSON.parse;
const stringify = JSON.stringify;
const freeze = Object.freeze;
const assign = Object.assign;
const create = Object.create;
const keys = Object.keys;
const has = Object.hasOwn;
const text = String;
const stateTopics = new Set(["visibility", "local_storage", "shared"]);
const setHas = Function.call.bind(Set.prototype.has);
const push = Function.call.bind(Array.prototype.push);

let current;
let originalProps = "null";
let writes = [];
let topics = [];

export function setProps(json) { originalProps = json; }

export function props() {
  active();
  return parse(originalProps);
}

export function beginState(snapshot, phase) {
  if (!snapshot) {
    current = undefined;
    return;
  }
  current = {
    snapshot, phase,
    local: assign(create(null), snapshot.localStorage),
    shared: snapshot.shared === undefined ? undefined : assign(create(null), snapshot.shared),
  };
  if (phase === "render") topics = [];
  // The first render can see init writes before the editor commits the copy.
  for (let i = 0; i < writes.length; i++) apply(writes[i]);
}

function active() {
  if (!current) throw new Error("Mod callback context has expired");
  return current;
}

export function subscribe(topic) {
  const { phase, snapshot } = active();
  if (typeof topic !== "string" || (!setHas(stateTopics, topic) && !(snapshot.host && has(snapshot.host, topic))
      && !(topic === "diagnostics" && snapshot.diagnostics))) {
    throw new Error("Snapshot is unavailable to this caller");
  }
  if (phase !== "render") throw new Error("Subscribe to mod snapshots in render");
  if (topic === "shared" && !snapshot.shared) throw new Error("state.shared is not granted");
  observe(topic);
}

export function observe(topic) {
  if (current?.phase !== "render") return;
  for (let i = 0; i < topics.length; i++) if (topics[i] === topic) return;
  push(topics, topic);
}

export function statePending(consume) {
  const result = { writes, topics };
  if (consume) writes = [];
  return result;
}

function apply(write) {
  switch (write.op) {
    case "local_set": current.local[write.key] = write.value; break;
    case "local_remove": delete current.local[write.key]; break;
    case "local_clear": current.local = create(null); break;
    case "shared_set": if (current.shared) current.shared[write.key] = write.value; break;
    case "shared_remove": if (current.shared) delete current.shared[write.key]; break;
  }
}

function write(change) {
  const { phase } = active();
  if (phase === "render") throw new Error("Cannot write mod state from render");
  if (writes.length >= 16) throw new Error("Too many mod state writes in one callback");
  if (change.key?.length > 256 || (change.value !== undefined && stringify(change.value).length > 8192)) {
    throw new Error("Mod state entry is too large");
  }
  apply(change);
  push(writes, change);
}

export const localStorage = freeze({
  get length() {
    const { local } = active();
    observe("local_storage");
    return keys(local).length;
  },
  key(index) {
    const { local } = active();
    observe("local_storage");
    return keys(local)[index] ?? null;
  },
  getItem(key) {
    const { local } = active();
    observe("local_storage");
    const name = text(key);
    return has(local, name) ? local[name] : null;
  },
  setItem(key, value) { write({ op: "local_set", key: text(key), value: text(value), toJSON: undefined }); },
  removeItem(key) { write({ op: "local_remove", key: text(key), toJSON: undefined }); },
  clear() { write({ op: "local_clear", toJSON: undefined }); },
});

Object.defineProperty(globalThis, "localStorage", { value: localStorage });

export function shared(key) {
  const { shared } = active();
  if (!shared) throw new Error("state.shared is not granted");
  observe("shared");
  const name = text(key);
  return has(shared, name) ? parse(stringify(shared[name])) : null;
}

export function setShared(key, value) {
  if (!active().shared) throw new Error("state.shared is not granted");
  const json = stringify(value);
  if (json === undefined) throw new TypeError("Expected a JSON value");
  write({ op: "shared_set", key: text(key), value: parse(json), toJSON: undefined });
}

export function removeShared(key) {
  if (!active().shared) throw new Error("state.shared is not granted");
  write({ op: "shared_remove", key: text(key), toJSON: undefined });
}
