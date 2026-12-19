import { call, diagnosticsSnapshot, listCommands, run, snapshotTopic } from "@jeg/host";

export const diagnostics = Object.freeze({ summary: diagnosticsSnapshot });
export const commands = Object.freeze(Object.assign(listCommands, { run, call }));
export { snapshotTopic as snapshot };
export function layout() { return snapshotTopic("layouts")?.authored ?? null; }
export function layoutOptions() { return snapshotTopic("layouts")?.options ?? {}; }
export function knownAgents() { return snapshotTopic("features")?.programs?.knownAgents ?? []; }
export function agents() { return snapshotTopic("features")?.agents ?? []; }
export function setAgentOrder(addresses) { run("agent.order", { addresses: [...addresses] }); }
export function panes() { return snapshotTopic("panes"); }
export { run };

export { localStorage, props, shared, setShared, removeShared } from "@jeg/host";
export { nextCommand } from "@jeg/queue";

export const files = Object.freeze({
  read: path => call("files.read", { path }),
  remoteRead: path => call("files.remoteRead", { path }),
  asset: path => call("files.asset", { path }),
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
