import * as lifecycle from "@jeg/scope";
import { call, diagnosticsSnapshot, listCommands, optionalTopic, run, snapshotTopic } from "@jeg/host";

export const diagnostics = Object.freeze({ summary: diagnosticsSnapshot });
export const commands = Object.freeze(Object.assign(listCommands, { run, call }));
export { snapshotTopic as snapshot };
export function layout() { return snapshotTopic("layouts")?.authored ?? null; }
export function layoutOptions() { return snapshotTopic("layouts")?.options ?? {}; }
export function knownAgents({ on } = {}) {
  const { sessions, programs } = snapshotTopic("features") ?? {};
  const machine = sessions?.machine ?? sessions?.spaces?.[0]?.machine ?? "local";
  if (on != null && on !== machine) throw new Error("Agent inventory unavailable for this machine");
  return programs?.knownAgents ?? [];
}
export function agents() { return snapshotTopic("features")?.agents ?? []; }
export function setAgentOrder(addresses) { run("agent.order", { addresses: [...addresses] }); }
export function panes() { return snapshotTopic("panes"); }
export { run };

export { file, localStorage, props, shared, setShared, removeShared } from "@jeg/host";
export { nextCommand } from "@jeg/queue";

export const files = Object.freeze({
  read: path => call("files.read", { path }),
  remoteRead: path => call("files.remoteRead", { path }),
  asset: path => call("files.asset", { path }),
  create: (path, text) => call("files.create", { path, text }),
  write: (path, expected, text) => call("files.write", { path, expected, text }),
  pick: (folder = false) => call("files.pick", { folder }),
  watch(cx, path, changed, remote = false) {
    if (cx.checking) return () => {};
    if (typeof changed !== "function") throw new TypeError("Expected a folder callback");
    let stopped = false;
    let pending = false;
    let previous;
    function poll(job) {
      if (stopped) return;
      job.after(1000, poll);
      if (pending) return;
      pending = true;
      return call(remote ? "files.remoteWatch" : "files.watch", { path }).then(result => {
        pending = false;
        if (stopped) return;
        if (!result.ok) stopped = true;
        const next = JSON.stringify(result);
        if (next === previous) return;
        previous = next;
        return changed(result);
      });
    }
    cx.task(poll);
    return () => { stopped = true; };
  },
});

export { revision, placement } from "@jeg/host";
export function spaces() {
  const { sessions, agentStatus } = snapshotTopic("features");
  if (!sessions) return [];
  const first = optionalTopic("panes")?.find(pane => pane.terminal);
  return sessions.spaces.map(space => {
    const active = sessions.active === space.id;
    return {
      ...space, name: space.title, active,
      machine: space.machine === "local" ? null : space.machine,
      folder: active ? first?.folder ?? null : null,
      branch: active ? first?.branch ?? null : null,
      status: active ? agentStatus?.status ?? null : null,
      tabs: space.tabs.map(tab => ({ ...tab, name: tab.title, active: active && sessions.tab === tab.id })),
    };
  });
}
export function machines() {
  const session = snapshotTopic("features").sessions;
  if (!session) return [];
  if (!session.status) return [{ id: "local", name: null, layout: "ready" }];
  return [{ id: session.machine ?? null, name: session.name ?? session.machine ?? null, layout: session.status }];
}
export async function terminalRows(terminal, from, count) {
  const result = await call("terminal.rows", { terminal, from, count });
  if (!result.ok) throw new Error(result.error.message);
  return result.value;
}
export function terminals() { return snapshotTopic("terminals"); }
export function theme() { return snapshotTopic("theme").colors; }
export function settings() { return snapshotTopic("settings"); }
export function keys() { return snapshotTopic("keys"); }
export function layouts() { return snapshotTopic("layouts")?.names ?? []; }

export function focused() {
  const terminal = terminals().find(item => item.focused);
  const pane = terminal?.block ? null : panes().find(item => item.focused);
  const features = optionalTopic("features");
  const session = features?.sessions;
  return {
    space: session?.active ?? null, tab: session?.tab ?? null,
    pane: pane?.pane ?? null, shown: pane ?? null,
    terminal: terminal?.address ?? null, selection: terminal?.selection ?? null,
    cwd: terminal ? terminal.cwd : pane?.folder ?? null,
    agent: features?.agents?.find(item => item.focused)?.address ?? null,
  };
}

export function exec(...args) { return lifecycle.execute(...args); }
export function ja(...args) { return exec("ja", ...args); }
export function watchFolder(path) { return lifecycle.watchFolder(path); }

async function valueOf(request) {
  const result = await request;
  if (!result.ok) throw Object.assign(new Error(result.error.message), result.error);
  return result.value;
}

export async function openOverlay({ mod, props, at, ...options } = {}) {
  if (at !== undefined) options.at = Array.isArray(at) ? at : [at.x, at.y];
  const result = await valueOf(call("overlay.open", { mod, props, options }));
  return result.id;
}

export async function closeOverlay(id) {
  if (id instanceof Promise) id = await id;
  await valueOf(call("overlay.close", { id }));
}

export function pickFolder({ prompt } = {}) {
  return valueOf(call("files.pick", { folder: true, prompt }));
}
export async function pickFiles({ prompt, multiple = false } = {}) {
  const paths = await valueOf(call("files.pick", { folder: false, prompt, multiple }));
  return paths === null || multiple ? paths : [paths];
}
export function readTextFile(path, { on } = {}) {
  if (on === undefined || on === "local") return valueOf(files.read(path));
  if (on === "remote") return valueOf(files.remoteRead(path));
  throw new TypeError("Expected local or remote");
}
export function createTextFile(path, text) {
  return valueOf(files.create(path, text));
}
export function writeTextFile(path, text, expected) {
  return valueOf(files.write(path, expected, text));
}
export function setWindowTitle(title) {
  return valueOf(call("window.set_title", { title: title === null ? "Jeg" : title }));
}
export async function notify({ action, timeout, ...options }) {
  if (typeof action === "object" && action !== null) {
    if (action.name !== "diagnostics.open" || Object.keys(action.args ?? {}).length)
      throw new TypeError("Expected diagnostics.open without arguments");
    action = action.name;
  }
  if (timeout !== undefined) options.timeoutMs = timeout;
  return valueOf(call("notification.show", { ...options, action }));
}
